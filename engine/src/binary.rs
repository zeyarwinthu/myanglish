use std::cmp::Ordering;
use std::collections::HashMap;
use std::fmt;
use std::fs::{self, File};
use std::io::Write;
use std::ops::Range;
use std::path::{Path, PathBuf};

use fst::{IntoStreamer, Map, MapBuilder, Streamer};
use memmap2::Mmap;

use crate::crc32::crc32;
use crate::dict::{COMPLETION_TABLE_PREFIX, COMPLETION_TABLE_TOP, Dictionary, Entry};
use crate::error::{EngineError, read_file};
use crate::pairs::{PAIRS_FILE, Pairs};
use crate::rules::{VARIANT_RULES_FILE, Variants};
use crate::spec::{
    Aliases, CANONICAL_KEYS_FILE, ENGLISH_KEYS_FILE, EnglishKeys, KEEP_LATIN_FILE,
    KEY_OVERRIDES_FILE, KeepLatin, SPOKEN_KEYS_FILE, Spec, SpokenKeys,
};
use crate::syllables::{SYLLABLES_FILE, Syllables};

pub const KEYS_FILE: &str = "keys.fst";
pub const WORDS_FILE: &str = "words.bin";
pub const PAIRS_BIN_FILE: &str = "pairs.bin";
pub const FORMAT_VERSION: u32 = 1;

const HEADER_LEN: usize = 40;
const HEADER_CRC_AT: usize = 36;
const KEYS_MAGIC: [u8; 8] = *b"MYGLKEYS";
const WORDS_MAGIC: [u8; 8] = *b"MYGLWORD";
const PAIRS_MAGIC: [u8; 8] = *b"MYGLPAIR";

const META: u32 = 1;
const WORD_OFFSETS: u32 = 2;
const WORD_TEXT: u32 = 3;
const WORD_FREQ: u32 = 4;
const WORD_ORDER: u32 = 5;
const POSTINGS: u32 = 6;
const SYLLABLE_TEXT: u32 = 7;
const SPEC_TEXT: u32 = 8;
const RULES_TEXT: u32 = 9;
const SHORT_INDEX: u32 = 10;
const SHORT_POSTINGS: u32 = 11;
const OVERRIDES_TEXT: u32 = 12;
const SPOKEN_TEXT: u32 = 13;
const ENGLISH_TEXT: u32 = 14;
const KEEP_LATIN_TEXT: u32 = 15;
const PAIR_INDEX: u32 = 1;
const PAIR_SECONDS: u32 = 2;
const PAIR_VALUES: u32 = 3;
const PAIR_ENDS: u32 = 4;

const SECTION_ENTRY_LEN: usize = 20;
const MAX_SECTIONS: usize = 64;
const POSTING_LEN: usize = 8;
const SHORT_PREFIX_BYTES: usize = 4;
const SHORT_RECORD_LEN: usize = 12;
const COUNT_BITS: u32 = 16;
const MAX_POSTINGS_PER_KEY: usize = 0xFFFF;
const PAIR_ID_LEN: usize = 3;
const MAX_PAIR_ID: u32 = (1 << 24) - 1;
const PAIR_SCALE: f64 = 16.0;
const VERSION_DIGITS: usize = 12;

enum Bytes {
    Mapped(Mmap),
    #[cfg(test)]
    Owned(Vec<u8>),
}

impl AsRef<[u8]> for Bytes {
    fn as_ref(&self) -> &[u8] {
        match self {
            Bytes::Mapped(map) => map.as_ref(),
            #[cfg(test)]
            Bytes::Owned(bytes) => bytes.as_slice(),
        }
    }
}

struct Payload(Bytes);

impl AsRef<[u8]> for Payload {
    fn as_ref(&self) -> &[u8] {
        self.0.as_ref().get(HEADER_LEN..).unwrap_or_default()
    }
}

pub(crate) struct MappedDict {
    keys: Map<Payload>,
    words: Payload,
    offsets: Range<usize>,
    text: Range<usize>,
    freqs: Range<usize>,
    order: Range<usize>,
    postings: Range<usize>,
    short_index: Range<usize>,
    short_postings: Range<usize>,
    short_prefix: usize,
    short_top: usize,
    count: usize,
    total: u64,
}

impl fmt::Debug for MappedDict {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("MappedDict")
            .field("words", &self.count)
            .field("keys", &self.keys.len())
            .finish()
    }
}

impl MappedDict {
    pub(crate) fn total(&self) -> u64 {
        self.total
    }

    pub(crate) fn len(&self) -> usize {
        self.count
    }

    fn word_bytes(&self, id: u32) -> Option<&[u8]> {
        let index = usize::try_from(id).ok().filter(|&i| i < self.count)?;
        let bytes = self.words.as_ref();
        let start = to_usize(read_u32(bytes, at(self.offsets.start, index, 4)?)?)?;
        let end = to_usize(read_u32(bytes, at(self.offsets.start, index + 1, 4)?)?)?;
        bytes.get(self.text.clone())?.get(start..end)
    }

    pub(crate) fn word(&self, id: u32) -> Option<&str> {
        std::str::from_utf8(self.word_bytes(id)?).ok()
    }

    pub(crate) fn word_freq(&self, id: u32) -> u64 {
        usize::try_from(id)
            .ok()
            .filter(|&i| i < self.count)
            .and_then(|i| at(self.freqs.start, i, 4))
            .and_then(|pos| read_u32(self.words.as_ref(), pos))
            .map_or(0, u64::from)
    }

    pub(crate) fn id(&self, word: &str) -> Option<u32> {
        let target = word.as_bytes();
        let bytes = self.words.as_ref();
        let (mut lo, mut hi) = (0, self.count);
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            let id = read_u32(bytes, at(self.order.start, mid, 4)?)?;
            match self.word_bytes(id)?.cmp(target) {
                Ordering::Less => lo = mid + 1,
                Ordering::Greater => hi = mid,
                Ordering::Equal => return Some(id),
            }
        }
        None
    }

    pub(crate) fn lookup(&self, key: &str) -> Vec<Entry<'_>> {
        self.keys
            .get(key)
            .map(|value| self.entries(value))
            .unwrap_or_default()
    }

    fn entries(&self, value: u64) -> Vec<Entry<'_>> {
        let first = to_usize_u64(value >> COUNT_BITS);
        let count = to_usize_u64(value & 0xFFFF).unwrap_or(0);
        self.postings(&self.postings, first, count)
    }

    fn postings(&self, range: &Range<usize>, first: Option<usize>, count: usize) -> Vec<Entry<'_>> {
        let bytes = self.words.as_ref();
        let mut out = Vec::with_capacity(count);
        for i in 0..count {
            let Some(pos) = first
                .and_then(|f| f.checked_add(i))
                .and_then(|p| at(range.start, p, POSTING_LEN))
                .filter(|p| p.saturating_add(POSTING_LEN) <= range.end)
            else {
                break;
            };
            let (Some(id), Some(freq)) = (read_u32(bytes, pos), read_u32(bytes, pos + 4)) else {
                break;
            };
            if let Some(word) = self.word(id) {
                out.push(Entry {
                    word,
                    freq: u64::from(freq),
                    id,
                });
            }
        }
        out
    }

    pub(crate) fn short_completions(&self, prefix: &str, limit: usize) -> Option<Vec<Entry<'_>>> {
        if limit > self.short_top || !(1..=self.short_prefix).contains(&prefix.len()) {
            return None;
        }
        let target = padded(prefix)?;
        let bytes = self.words.as_ref();
        let (mut lo, mut hi) = (0, self.short_index.len() / SHORT_RECORD_LEN);
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            let pos = at(self.short_index.start, mid, SHORT_RECORD_LEN)?;
            let record = bytes.get(pos..pos.checked_add(SHORT_PREFIX_BYTES)?)?;
            match record.cmp(target.as_slice()) {
                Ordering::Less => lo = mid + 1,
                Ordering::Greater => hi = mid,
                Ordering::Equal => {
                    let first = to_usize(read_u32(bytes, pos + SHORT_PREFIX_BYTES)?);
                    let count = to_usize(read_u32(bytes, pos + SHORT_PREFIX_BYTES + 4)?)?;
                    return Some(self.postings(&self.short_postings, first, count.min(limit)));
                }
            }
        }
        Some(Vec::new())
    }

    pub(crate) fn has_prefix(&self, prefix: &str) -> bool {
        let fst = self.keys.as_fst();
        let mut node = fst.root();
        for byte in prefix.bytes() {
            match node.find_input(byte) {
                Some(i) => node = fst.node(node.transition(i).addr),
                None => return false,
            }
        }
        true
    }

    pub(crate) fn for_each_completion<'a>(&'a self, prefix: &str, mut f: impl FnMut(Entry<'a>)) {
        let upper = format!("{prefix}{{");
        let mut stream = self.keys.range().ge(prefix).lt(&upper).into_stream();
        while let Some((key, value)) = stream.next() {
            if key != prefix.as_bytes() {
                for entry in self.entries(value) {
                    f(entry);
                }
            }
        }
    }
}

pub(crate) struct MappedPairs {
    data: Payload,
    index: Range<usize>,
    seconds: Range<usize>,
    values: Range<usize>,
    ends: Option<Range<usize>>,
    words: usize,
    pairs: usize,
}

impl fmt::Debug for MappedPairs {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("MappedPairs")
            .field("pairs", &self.pairs)
            .finish()
    }
}

impl MappedPairs {
    pub(crate) fn len(&self) -> usize {
        self.pairs
    }

    pub(crate) fn ends(&self, word: u32) -> u64 {
        let read = || {
            let index = usize::try_from(word).ok().filter(|&w| w < self.words)?;
            read_u32(self.data.as_ref(), at(self.ends.as_ref()?.start, index, 4)?)
        };
        read().map_or(0, u64::from)
    }

    pub(crate) fn ends_total(&self) -> u64 {
        (0..self.words)
            .filter_map(|word| u32::try_from(word).ok())
            .map(|word| self.ends(word))
            .sum()
    }

    pub(crate) fn log_prob(&self, first: u32, second: u32) -> Option<f64> {
        let bytes = self.data.as_ref();
        let first = usize::try_from(first).ok().filter(|&f| f < self.words)?;
        let mut lo = to_usize(read_u32(bytes, at(self.index.start, first, 4)?)?)?;
        let mut hi = to_usize(read_u32(bytes, at(self.index.start, first + 1, 4)?)?)?;
        if lo > hi || hi > self.pairs {
            return None;
        }
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            let id = read_u24(bytes, at(self.seconds.start, mid, PAIR_ID_LEN)?)?;
            match id.cmp(&second) {
                Ordering::Less => lo = mid + 1,
                Ordering::Greater => hi = mid,
                Ordering::Equal => {
                    let q = bytes.get(self.values.start.checked_add(mid)?)?;
                    return Some(-f64::from(*q) / PAIR_SCALE);
                }
            }
        }
        None
    }
}

pub(crate) struct Loaded {
    pub(crate) dict: Dictionary,
    pub(crate) pairs: Pairs,
    pub(crate) syllables: Syllables,
    pub(crate) spec: Spec,
    pub(crate) variants: Variants,
    pub(crate) aliases: Aliases,
    pub(crate) spoken: SpokenKeys,
    pub(crate) english: EnglishKeys,
    pub(crate) keep_latin: KeepLatin,
}

pub(crate) fn open(dir: &Path) -> Result<Loaded, EngineError> {
    let [keys, words, pairs] = [KEYS_FILE, WORDS_FILE, PAIRS_BIN_FILE].map(|name| dir.join(name));
    for path in [&keys, &words, &pairs] {
        if !path.is_file() {
            return Err(data_error(
                path,
                &format!(
                    "missing: a dictionary folder needs {KEYS_FILE}, {WORDS_FILE} and {PAIRS_BIN_FILE}"
                ),
            ));
        }
    }
    let keys_bytes = map_file(&keys)?;
    let words_bytes = map_file(&words)?;
    let pairs_bytes = map_file(&pairs)?;
    load(
        (keys, keys_bytes),
        (words, words_bytes),
        (pairs, pairs_bytes),
    )
}

#[cfg(test)]
fn open_bytes(keys: Vec<u8>, words: Vec<u8>, pairs: Vec<u8>) -> Result<Loaded, EngineError> {
    load(
        (PathBuf::from(KEYS_FILE), Bytes::Owned(keys)),
        (PathBuf::from(WORDS_FILE), Bytes::Owned(words)),
        (PathBuf::from(PAIRS_BIN_FILE), Bytes::Owned(pairs)),
    )
}

#[allow(unsafe_code)]
fn map_file(path: &Path) -> Result<Bytes, EngineError> {
    let file = File::open(path).map_err(|source| EngineError::Io {
        path: path.to_path_buf(),
        source,
    })?;
    // SAFETY: Mmap::map is unsafe because the bytes behind the map can change if another
    // process writes to or truncates the file while it is mapped. The file is opened
    // read-only, and dictionary files are never modified in place: `write` builds a new
    // data/dict-<version>/ folder (in a temporary folder that is renamed when complete) and
    // refuses to write into an existing one, and a new dictionary is used by switching
    // dict_path to the new folder. All mapped bytes are treated as untrusted: the header,
    // version and CRC32 checksums are checked before anything else is read, and every
    // offset is bounds-checked with `get`, so damaged data gives wrong results or an
    // error, never an out-of-bounds read.
    let map = unsafe { Mmap::map(&file) }.map_err(|source| EngineError::Io {
        path: path.to_path_buf(),
        source,
    })?;
    Ok(Bytes::Mapped(map))
}

fn load(
    keys: (PathBuf, Bytes),
    words: (PathBuf, Bytes),
    pairs: (PathBuf, Bytes),
) -> Result<Loaded, EngineError> {
    let keys_id = check(keys.1.as_ref(), KEYS_MAGIC, &keys.0)?;
    let words_id = check(words.1.as_ref(), WORDS_MAGIC, &words.0)?;
    let pairs_id = check(pairs.1.as_ref(), PAIRS_MAGIC, &pairs.0)?;
    if keys_id != words_id || pairs_id != words_id {
        return Err(data_error(
            &words.0,
            &format!("{KEYS_FILE}, {WORDS_FILE} and {PAIRS_BIN_FILE} come from different builds"),
        ));
    }

    let words_path = words.0;
    let words_payload = Payload(words.1);
    let wp = words_payload.as_ref();
    let sections = Sections::parse(wp, &words_path)?;
    let meta = parse_meta(sections.text(wp, META, "meta", &words_path)?);
    let number = |name: &str| -> Result<u64, EngineError> {
        meta.get(name)
            .and_then(|v| v.parse().ok())
            .ok_or_else(|| data_error(&words_path, &format!("meta has no valid {name}")))
    };
    let count =
        to_usize_u64(number("words")?).ok_or_else(|| data_error(&words_path, "too many words"))?;
    let total = number("total")?;
    let offsets = sections.sized(WORD_OFFSETS, "word offsets", count + 1, 4, &words_path)?;
    let text = sections.require(WORD_TEXT, "word text", &words_path)?;
    let freqs = sections.sized(WORD_FREQ, "word frequencies", count, 4, &words_path)?;
    let order = sections.sized(WORD_ORDER, "word order", count, 4, &words_path)?;
    let postings = sections.require(POSTINGS, "postings", &words_path)?;
    let short_index = sections.require(SHORT_INDEX, "completion index", &words_path)?;
    let short_postings = sections.require(SHORT_POSTINGS, "completions", &words_path)?;
    let short_prefix = to_usize_u64(number("completion_prefix")?)
        .filter(|&n| n <= SHORT_PREFIX_BYTES)
        .ok_or_else(|| data_error(&words_path, "completion_prefix is too large"))?;
    let short_top = to_usize_u64(number("completion_top")?)
        .ok_or_else(|| data_error(&words_path, "completion_top is too large"))?;
    if short_index.len() % SHORT_RECORD_LEN != 0 || short_postings.len() % POSTING_LEN != 0 {
        return Err(data_error(
            &words_path,
            "completion sections have the wrong size",
        ));
    }
    let syllables = Syllables::parse(sections.text(wp, SYLLABLE_TEXT, "syllables", &words_path)?)
        .map_err(|(line, message)| {
        bundled_error(&words_path, SYLLABLES_FILE, line, &message)
    })?;
    let spec = Spec::parse(sections.text(wp, SPEC_TEXT, "spec", &words_path)?).map_err(
        |(line, message)| bundled_error(&words_path, CANONICAL_KEYS_FILE, line, &message),
    )?;
    let variants = Variants::parse(sections.text(wp, RULES_TEXT, "rules", &words_path)?, &spec)
        .map_err(|message| bundled_error(&words_path, VARIANT_RULES_FILE, 0, &message))?;
    let aliases =
        Aliases::parse(sections.optional_text(wp, OVERRIDES_TEXT, "key overrides", &words_path)?)
            .map_err(|(line, message)| {
            bundled_error(&words_path, KEY_OVERRIDES_FILE, line, &message)
        })?;
    let spoken =
        SpokenKeys::parse(sections.optional_text(wp, SPOKEN_TEXT, "spoken keys", &words_path)?)
            .map_err(|(line, message)| {
                bundled_error(&words_path, SPOKEN_KEYS_FILE, line, &message)
            })?;
    let english = EnglishKeys::parse(sections.optional_text(
        wp,
        ENGLISH_TEXT,
        "English keys",
        &words_path,
    )?)
    .map_err(|(line, message)| bundled_error(&words_path, ENGLISH_KEYS_FILE, line, &message))?;
    let keep_latin = sections
        .optional_text(wp, KEEP_LATIN_TEXT, "keep-Latin keys", &words_path)
        .map(|text| KeepLatin::parse(text, &english))
        .unwrap_or_default();

    let keys_map = Map::new(Payload(keys.1))
        .map_err(|e| data_error(&keys.0, &format!("not a valid key index: {e}")))?;
    let dict = MappedDict {
        keys: keys_map,
        words: words_payload,
        offsets,
        text,
        freqs,
        order,
        postings,
        short_index,
        short_postings,
        short_prefix,
        short_top,
        count,
        total,
    };

    let pairs_path = pairs.0;
    let pairs_payload = Payload(pairs.1);
    let pp = pairs_payload.as_ref();
    let pair_sections = Sections::parse(pp, &pairs_path)?;
    let index = pair_sections.sized(PAIR_INDEX, "pair index", count + 1, 4, &pairs_path)?;
    let values = pair_sections.require(PAIR_VALUES, "pair values", &pairs_path)?;
    let pair_count = values.len();
    let seconds = pair_sections.sized(
        PAIR_SECONDS,
        "pair words",
        pair_count,
        PAIR_ID_LEN,
        &pairs_path,
    )?;
    let ends = if pair_sections.0.iter().any(|(tag, _)| *tag == PAIR_ENDS) {
        Some(pair_sections.sized(PAIR_ENDS, "sentence ends", count, 4, &pairs_path)?)
    } else {
        None
    };
    let mapped_pairs = MappedPairs {
        data: pairs_payload,
        index,
        seconds,
        values,
        ends,
        words: count,
        pairs: pair_count,
    };

    Ok(Loaded {
        dict: Dictionary::from_mapped(dict),
        pairs: Pairs::from_mapped(mapped_pairs),
        syllables,
        spec,
        variants,
        aliases,
        spoken,
        english,
        keep_latin,
    })
}

fn check(bytes: &[u8], magic: [u8; 8], path: &Path) -> Result<u64, EngineError> {
    let header = bytes
        .get(..HEADER_LEN)
        .ok_or_else(|| data_error(path, "too short to be a dictionary file"))?;
    if header.get(..8) != Some(magic.as_slice()) {
        return Err(data_error(
            path,
            "not the expected dictionary file (wrong magic bytes)",
        ));
    }
    let version = read_u32(header, 8).unwrap_or(0);
    if version != FORMAT_VERSION {
        return Err(data_error(
            path,
            &format!(
                "dictionary format version {version}, but this engine reads version {FORMAT_VERSION}"
            ),
        ));
    }
    let head = header.get(..HEADER_CRC_AT).unwrap_or_default();
    if read_u32(header, HEADER_CRC_AT) != Some(crc32(head)) {
        return Err(data_error(
            path,
            "header checksum does not match: the file is damaged",
        ));
    }
    let build_id = read_u64(header, 16).unwrap_or(0);
    let payload = bytes.get(HEADER_LEN..).unwrap_or_default();
    if read_u64(header, 24) != u64::try_from(payload.len()).ok() {
        return Err(data_error(
            path,
            "wrong length: the file is truncated or damaged",
        ));
    }
    if read_u32(header, 32) != Some(crc32(payload)) {
        return Err(data_error(
            path,
            "checksum does not match: the file is damaged",
        ));
    }
    Ok(build_id)
}

struct Sections(Vec<(u32, Range<usize>)>);

impl Sections {
    fn parse(payload: &[u8], path: &Path) -> Result<Sections, EngineError> {
        let bad = |message: &str| data_error(path, message);
        let count = read_u32(payload, 0)
            .and_then(to_usize)
            .filter(|&c| c <= MAX_SECTIONS)
            .ok_or_else(|| bad("bad section table"))?;
        let mut out = Vec::with_capacity(count);
        for i in 0..count {
            let pos = at(4, i, SECTION_ENTRY_LEN).ok_or_else(|| bad("bad section table"))?;
            let (Some(tag), Some(offset), Some(len)) = (
                read_u32(payload, pos),
                read_u64(payload, pos + 4),
                read_u64(payload, pos + 12),
            ) else {
                return Err(bad("bad section table"));
            };
            let range = to_usize_u64(offset)
                .zip(to_usize_u64(len))
                .and_then(|(start, len)| Some(start..start.checked_add(len)?))
                .filter(|r| r.end <= payload.len())
                .ok_or_else(|| bad(&format!("section {tag} is out of bounds")))?;
            out.push((tag, range));
        }
        Ok(Sections(out))
    }

    fn require(&self, tag: u32, name: &str, path: &Path) -> Result<Range<usize>, EngineError> {
        self.0
            .iter()
            .find(|(t, _)| *t == tag)
            .map(|(_, range)| range.clone())
            .ok_or_else(|| data_error(path, &format!("has no {name} section")))
    }

    fn sized(
        &self,
        tag: u32,
        name: &str,
        items: usize,
        width: usize,
        path: &Path,
    ) -> Result<Range<usize>, EngineError> {
        let range = self.require(tag, name, path)?;
        if Some(range.len()) != items.checked_mul(width) {
            return Err(data_error(
                path,
                &format!("{name} section has the wrong size"),
            ));
        }
        Ok(range)
    }

    fn optional_text<'a>(
        &self,
        payload: &'a [u8],
        tag: u32,
        name: &str,
        path: &Path,
    ) -> Result<&'a str, EngineError> {
        if self.0.iter().any(|(t, _)| *t == tag) {
            self.text(payload, tag, name, path)
        } else {
            Ok("")
        }
    }

    fn text<'a>(
        &self,
        payload: &'a [u8],
        tag: u32,
        name: &str,
        path: &Path,
    ) -> Result<&'a str, EngineError> {
        let range = self.require(tag, name, path)?;
        payload
            .get(range)
            .and_then(|bytes| std::str::from_utf8(bytes).ok())
            .ok_or_else(|| data_error(path, &format!("{name} section is not UTF-8 text")))
    }
}

fn parse_meta(text: &str) -> HashMap<&str, &str> {
    text.lines()
        .filter_map(|line| line.split_once('='))
        .collect()
}

pub struct Built {
    pub version: String,
    pub words: usize,
    pub keys: usize,
    pub pairs: usize,
    files: Vec<(&'static str, Vec<u8>)>,
}

impl Built {
    pub fn sizes(&self) -> Vec<(&'static str, usize)> {
        self.files
            .iter()
            .map(|(name, bytes)| (*name, bytes.len()))
            .collect()
    }

    pub fn write(&self, dir: &Path) -> Result<(), EngineError> {
        if dir.exists() {
            return Err(data_error(
                dir,
                "already exists: a dictionary folder is never changed in place, build into a new one",
            ));
        }
        let name = dir
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or_else(|| data_error(dir, "needs a folder name"))?;
        let tmp = dir.with_file_name(format!("{name}.tmp-{}", std::process::id()));
        let io = |path: &Path| {
            let path = path.to_path_buf();
            move |source| EngineError::Io { path, source }
        };
        if let Some(parent) = dir.parent().filter(|p| !p.as_os_str().is_empty()) {
            fs::create_dir_all(parent).map_err(io(parent))?;
        }
        fs::create_dir(&tmp).map_err(io(&tmp))?;
        let written = self.files.iter().try_for_each(|(file, bytes)| {
            let path = tmp.join(file);
            let mut out = File::create(&path).map_err(io(&path))?;
            out.write_all(bytes).map_err(io(&path))?;
            out.sync_all().map_err(io(&path))
        });
        let result = written.and_then(|()| fs::rename(&tmp, dir).map_err(io(dir)));
        if result.is_err() {
            let _ = fs::remove_dir_all(&tmp);
        }
        result
    }
}

pub fn build(dict_path: &Path, spec_dir: &Path) -> Result<Built, EngineError> {
    let dict = Dictionary::load(dict_path)?;
    let store = dict
        .tsv()
        .ok_or_else(|| data_error(dict_path, "is not a TSV dictionary"))?;
    let beside = |name: &str| {
        let path = dict_path
            .parent()
            .map_or_else(|| PathBuf::from(name), |dir| dir.join(name));
        path.is_file().then_some(path)
    };
    let pairs = match beside(PAIRS_FILE) {
        Some(path) => Pairs::load(&path, &dict)?,
        None => Pairs::default(),
    };
    let syllable_text = match beside(SYLLABLES_FILE) {
        Some(path) => {
            let text = read_file(&path)?;
            Syllables::parse(&text).map_err(|(line, message)| EngineError::Dictionary {
                path,
                line,
                message,
            })?;
            text
        }
        None => String::new(),
    };
    let spec_text = read_file(&spec_dir.join(CANONICAL_KEYS_FILE))?;
    let spec = Spec::load(spec_dir)?;
    let rules_text = read_file(&spec_dir.join(VARIANT_RULES_FILE))?;
    Variants::load(spec_dir, &spec)?;
    let overrides_path = spec_dir.join(KEY_OVERRIDES_FILE);
    let (overrides_text, overrides_crc) = if overrides_path.is_file() {
        let text = read_file(&overrides_path)?;
        let crc = format!("{:08x}", crc32(text.as_bytes()));
        (text, crc)
    } else {
        (String::new(), "none".to_string())
    };
    Aliases::load(spec_dir)?;
    let spoken_path = spec_dir.join(SPOKEN_KEYS_FILE);
    let spoken_text = if spoken_path.is_file() {
        read_file(&spoken_path)?
    } else {
        String::new()
    };
    SpokenKeys::load(spec_dir)?;
    let english_path = spec_dir.join(ENGLISH_KEYS_FILE);
    let english_text = if english_path.is_file() {
        read_file(&english_path)?
    } else {
        String::new()
    };
    let english = EnglishKeys::load(spec_dir)?;
    let keep_path = spec_dir.join(KEEP_LATIN_FILE);
    let keep_text = if keep_path.is_file() {
        read_file(&keep_path)?
    } else {
        String::new()
    };
    KeepLatin::check(&keep_text, &english).map_err(|(line, message)| EngineError::Spec {
        path: keep_path,
        line,
        message,
    })?;

    let too_big = |what: &str| {
        data_error(
            dict_path,
            &format!("too large for format {FORMAT_VERSION}: {what}"),
        )
    };
    let mut offsets: Vec<u8> = Vec::new();
    let mut text: Vec<u8> = Vec::new();
    let mut freqs: Vec<u8> = Vec::new();
    let mut words: Vec<&str> = Vec::new();
    for (word, freq) in store.words() {
        let offset = u32::try_from(text.len()).map_err(|_| too_big("word text"))?;
        offsets.extend_from_slice(&offset.to_le_bytes());
        text.extend_from_slice(word.as_bytes());
        let freq = u32::try_from(freq).map_err(|_| too_big("word frequency"))?;
        freqs.extend_from_slice(&freq.to_le_bytes());
        words.push(word);
    }
    let end = u32::try_from(text.len()).map_err(|_| too_big("word text"))?;
    offsets.extend_from_slice(&end.to_le_bytes());
    let word_count = u32::try_from(words.len()).map_err(|_| too_big("word count"))?;
    let mut order: Vec<u32> = (0..word_count).collect();
    order.sort_by(|&a, &b| {
        let word = |id: u32| words.get(id as usize).map_or(&[][..], |w| w.as_bytes());
        word(a).cmp(word(b))
    });
    let order_bytes: Vec<u8> = order.iter().flat_map(|id| id.to_le_bytes()).collect();

    let mut builder = MapBuilder::memory();
    let mut postings: Vec<u8> = Vec::new();
    let mut posting_count: u64 = 0;
    let mut keys = 0;
    for (key, entries) in store.keys() {
        if entries.len() > MAX_POSTINGS_PER_KEY {
            return Err(too_big(&format!("key {key} has too many words")));
        }
        let value = (posting_count << COUNT_BITS) | entries.len() as u64;
        for &(id, freq) in entries {
            postings.extend_from_slice(&id.to_le_bytes());
            let freq = u32::try_from(freq).map_err(|_| too_big("word frequency"))?;
            postings.extend_from_slice(&freq.to_le_bytes());
        }
        posting_count += entries.len() as u64;
        builder
            .insert(key, value)
            .map_err(|e| data_error(dict_path, &format!("key index: {e}")))?;
        keys += 1;
    }
    let keys_bytes = builder
        .into_inner()
        .map_err(|e| data_error(dict_path, &format!("key index: {e}")))?;

    let mut short_index: Vec<u8> = Vec::new();
    let mut short_postings: Vec<u8> = Vec::new();
    let mut short_count: u32 = 0;
    for (prefix, top) in store.short() {
        let padded = padded(prefix).ok_or_else(|| too_big("completion prefix"))?;
        short_index.extend_from_slice(&padded);
        short_index.extend_from_slice(&short_count.to_le_bytes());
        let count = u32::try_from(top.len()).map_err(|_| too_big("completions"))?;
        short_index.extend_from_slice(&count.to_le_bytes());
        for &(id, freq) in top {
            short_postings.extend_from_slice(&id.to_le_bytes());
            let freq = u32::try_from(freq).map_err(|_| too_big("word frequency"))?;
            short_postings.extend_from_slice(&freq.to_le_bytes());
        }
        short_count = short_count
            .checked_add(count)
            .ok_or_else(|| too_big("completions"))?;
    }

    let sorted_pairs = pairs.sorted();
    let mut index: Vec<u8> = Vec::new();
    let mut seconds: Vec<u8> = Vec::new();
    let mut values: Vec<u8> = Vec::new();
    let mut pending = sorted_pairs.iter().peekable();
    let mut written: u32 = 0;
    for first in 0..word_count {
        index.extend_from_slice(&written.to_le_bytes());
        while let Some(&((_, second), log_prob)) = pending.next_if(|((f, _), _)| *f == first) {
            if second > MAX_PAIR_ID {
                return Err(too_big("word ids in pairs need 24 bits"));
            }
            seconds.extend_from_slice(second.to_le_bytes().get(..PAIR_ID_LEN).unwrap_or_default());
            let q = (-f64::from(log_prob) * PAIR_SCALE)
                .round()
                .clamp(0.0, 255.0) as u8;
            values.push(q);
            written = written.checked_add(1).ok_or_else(|| too_big("pairs"))?;
        }
    }
    index.extend_from_slice(&written.to_le_bytes());

    let words_sections = vec![
        (WORD_OFFSETS, offsets),
        (WORD_TEXT, text),
        (WORD_FREQ, freqs),
        (WORD_ORDER, order_bytes),
        (POSTINGS, postings),
        (SYLLABLE_TEXT, syllable_text.into_bytes()),
        (SPEC_TEXT, spec_text.into_bytes()),
        (RULES_TEXT, rules_text.into_bytes()),
        (SHORT_INDEX, short_index),
        (SHORT_POSTINGS, short_postings),
        (OVERRIDES_TEXT, overrides_text.into_bytes()),
        (SPOKEN_TEXT, spoken_text.into_bytes()),
        (ENGLISH_TEXT, english_text.into_bytes()),
        (KEEP_LATIN_TEXT, keep_text.into_bytes()),
    ];
    let mut pairs_sections = vec![
        (PAIR_INDEX, index),
        (PAIR_SECONDS, seconds),
        (PAIR_VALUES, values),
    ];
    if pairs.has_ends() {
        let mut ends: Vec<u8> = Vec::new();
        for word in 0..word_count {
            let count = u32::try_from(pairs.ends(word)).map_err(|_| too_big("sentence ends"))?;
            ends.extend_from_slice(&count.to_le_bytes());
        }
        pairs_sections.push((PAIR_ENDS, ends));
    }
    let mut hash = Fnv::new();
    hash.add(&keys_bytes);
    for (_, bytes) in words_sections.iter().chain(&pairs_sections) {
        hash.add(bytes);
    }
    let build_id = hash.finish();
    let version: String = format!("{build_id:016x}")
        .chars()
        .take(VERSION_DIGITS)
        .collect();
    let meta = format!(
        "format={FORMAT_VERSION}\nversion={version}\nwords={word_count}\nkeys={keys}\n\
         pairs={written}\ntotal={}\nsource={}\noverrides_crc32={overrides_crc}\n\
         completion_prefix={COMPLETION_TABLE_PREFIX}\ncompletion_top={COMPLETION_TABLE_TOP}\n",
        dict.total(),
        dict_path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("?"),
    );
    let mut all_words = vec![(META, meta.into_bytes())];
    all_words.extend(words_sections);

    Ok(Built {
        version,
        words: words.len(),
        keys,
        pairs: written as usize,
        files: vec![
            (KEYS_FILE, with_header(KEYS_MAGIC, build_id, &keys_bytes)),
            (
                WORDS_FILE,
                with_header(WORDS_MAGIC, build_id, &join_sections(&all_words)),
            ),
            (
                PAIRS_BIN_FILE,
                with_header(PAIRS_MAGIC, build_id, &join_sections(&pairs_sections)),
            ),
        ],
    })
}

fn with_header(magic: [u8; 8], build_id: u64, payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(HEADER_LEN + payload.len());
    out.extend_from_slice(&magic);
    out.extend_from_slice(&FORMAT_VERSION.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&build_id.to_le_bytes());
    out.extend_from_slice(&(payload.len() as u64).to_le_bytes());
    out.extend_from_slice(&crc32(payload).to_le_bytes());
    let header_crc = crc32(&out);
    out.extend_from_slice(&header_crc.to_le_bytes());
    out.extend_from_slice(payload);
    out
}

fn join_sections(sections: &[(u32, Vec<u8>)]) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(&(sections.len() as u32).to_le_bytes());
    let mut offset = 4 + sections.len() * SECTION_ENTRY_LEN;
    for (tag, bytes) in sections {
        out.extend_from_slice(&tag.to_le_bytes());
        out.extend_from_slice(&(offset as u64).to_le_bytes());
        out.extend_from_slice(&(bytes.len() as u64).to_le_bytes());
        offset += bytes.len();
    }
    for (_, bytes) in sections {
        out.extend_from_slice(bytes);
    }
    out
}

struct Fnv(u64);

impl Fnv {
    fn new() -> Fnv {
        Fnv(0xcbf2_9ce4_8422_2325)
    }

    fn add(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            self.0 = (self.0 ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3);
        }
    }

    fn finish(&self) -> u64 {
        self.0
    }
}

fn data_error(path: &Path, message: &str) -> EngineError {
    EngineError::DataFile {
        path: path.to_path_buf(),
        message: message.to_string(),
    }
}

fn bundled_error(path: &Path, file: &str, line: usize, message: &str) -> EngineError {
    data_error(path, &format!("bundled {file}, line {line}: {message}"))
}

fn at(base: usize, index: usize, width: usize) -> Option<usize> {
    index.checked_mul(width)?.checked_add(base)
}

fn to_usize(value: u32) -> Option<usize> {
    usize::try_from(value).ok()
}

fn to_usize_u64(value: u64) -> Option<usize> {
    usize::try_from(value).ok()
}

fn read_u32(bytes: &[u8], pos: usize) -> Option<u32> {
    let chunk = bytes.get(pos..pos.checked_add(4)?)?;
    chunk.try_into().ok().map(u32::from_le_bytes)
}

fn read_u64(bytes: &[u8], pos: usize) -> Option<u64> {
    let chunk = bytes.get(pos..pos.checked_add(8)?)?;
    chunk.try_into().ok().map(u64::from_le_bytes)
}

fn padded(prefix: &str) -> Option<[u8; SHORT_PREFIX_BYTES]> {
    let mut out = [0u8; SHORT_PREFIX_BYTES];
    if prefix.len() > SHORT_PREFIX_BYTES {
        return None;
    }
    for (slot, byte) in out.iter_mut().zip(prefix.bytes()) {
        *slot = byte;
    }
    Some(out)
}

fn read_u24(bytes: &[u8], pos: usize) -> Option<u32> {
    let chunk = bytes.get(pos..pos.checked_add(PAIR_ID_LEN)?)?;
    let [a, b, c]: [u8; 3] = chunk.try_into().ok()?;
    Some(u32::from(a) | (u32::from(b) << 8) | (u32::from(c) << 16))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pairs::ENDS_FILE;

    fn sample() -> (PathBuf, PathBuf) {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        (
            root.join("tests/data/sample_dict.tsv"),
            root.join("../spec"),
        )
    }

    fn built_files() -> Vec<Vec<u8>> {
        let (dict, spec) = sample();
        let built = build(&dict, &spec).unwrap();
        built.files.into_iter().map(|(_, bytes)| bytes).collect()
    }

    fn open_files(files: Vec<Vec<u8>>) -> Result<Loaded, EngineError> {
        let [keys, words, pairs]: [Vec<u8>; 3] = files.try_into().unwrap();
        open_bytes(keys, words, pairs)
    }

    #[test]
    fn round_trip_matches_the_tsv_dictionary() {
        let (dict_path, _) = sample();
        let tsv = Dictionary::load(&dict_path).unwrap();
        let tsv_pairs = Pairs::load(&dict_path.with_file_name(PAIRS_FILE), &tsv).unwrap();
        let loaded = open_files(built_files()).unwrap();
        let dict = &loaded.dict;
        assert_eq!(dict.len(), tsv.len());
        assert_eq!(dict.total(), tsv.total());
        for id in 0..u32::try_from(tsv.len()).unwrap() {
            let word = tsv.word(id).unwrap();
            assert_eq!(dict.word(id), Some(word));
            assert_eq!(dict.id(word), Some(id));
            assert_eq!(dict.word_freq(id), tsv.word_freq(id));
        }
        for key in ["sar", "kyuntaw", "kyanaw", "mingalarpar", "nay", "xyz"] {
            assert_eq!(dict.lookup(key), tsv.lookup(key), "{key}");
        }
        let mut prefixes: Vec<String> =
            ["kyan", "mingalarp", "naykaung"].map(String::from).to_vec();
        for a in 'a'..='z' {
            prefixes.push(a.to_string());
            for b in 'a'..='z' {
                prefixes.push(format!("{a}{b}"));
                prefixes.push(format!("{a}{b}a"));
                prefixes.push(format!("{a}{b}y"));
            }
        }
        for prefix in &prefixes {
            assert_eq!(dict.has_prefix(prefix), tsv.has_prefix(prefix), "{prefix}");
            for limit in 1..=COMPLETION_TABLE_TOP + 1 {
                assert_eq!(
                    dict.complete(prefix, limit),
                    tsv.complete(prefix, limit),
                    "{prefix} {limit}"
                );
            }
        }
        assert_eq!(dict.id("မရှိ"), None);
        assert_eq!(dict.word(9999), None);
        assert_eq!(loaded.pairs.len(), tsv_pairs.len());
        let di = tsv.id("ဒီ").unwrap();
        let nay = tsv.id("နေ့").unwrap();
        let exact = tsv_pairs.log_prob(di, nay).unwrap();
        let stored = loaded.pairs.log_prob(di, nay).unwrap();
        assert!(
            (exact - stored).abs() <= 0.5 / PAIR_SCALE,
            "{exact} {stored}"
        );
        assert_eq!(loaded.pairs.log_prob(nay, di), None);
        assert_eq!(loaded.pairs.log_prob(9999, di), None);
        assert!(loaded.spec.is_onset("ky"));
        let (_, spec_dir) = sample();
        let aliases = Aliases::load(&spec_dir).unwrap();
        for key in ["p", "br", "ll", "kyanaw", "newyork"] {
            assert!(!aliases.words(key).is_empty(), "{key}");
            assert_eq!(loaded.aliases.words(key), aliases.words(key), "{key}");
        }
        let english = EnglishKeys::load(&spec_dir).unwrap();
        for key in ["liverpool", "company", "tv"] {
            assert!(!english.words(key).is_empty(), "{key}");
            assert_eq!(loaded.english.words(key), english.words(key), "{key}");
        }
        assert!(loaded.keep_latin.contains("tv"));
        assert!(!loaded.keep_latin.contains("company"));
        let spoken = SpokenKeys::load(&spec_dir).unwrap();
        for key in ["tal", "e"] {
            assert!(!spoken.words(key).is_empty(), "{key}");
            assert_eq!(loaded.spoken.words(key), spoken.words(key), "{key}");
        }
    }

    fn change_word_sections(files: &mut [Vec<u8>], change: impl FnOnce(&mut Vec<(u32, Vec<u8>)>)) {
        let words = files.get_mut(1).unwrap();
        let build_id = read_u64(words, 16).unwrap();
        let payload = words.get(HEADER_LEN..).unwrap().to_vec();
        let table = Sections::parse(&payload, Path::new(WORDS_FILE)).unwrap();
        let mut sections: Vec<(u32, Vec<u8>)> = table
            .0
            .iter()
            .map(|(tag, range)| (*tag, payload.get(range.clone()).unwrap().to_vec()))
            .collect();
        change(&mut sections);
        *words = with_header(WORDS_MAGIC, build_id, &join_sections(&sections));
    }

    #[test]
    fn sentence_ends_are_kept_in_a_folder() {
        assert!(!open_files(built_files()).unwrap().pairs.has_ends());
        let (sample_dict, spec) = sample();
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../target/test-binary-ends");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let dict_path = dir.join("dict.tsv");
        fs::copy(&sample_dict, &dict_path).unwrap();
        fs::copy(sample_dict.with_file_name(PAIRS_FILE), dir.join(PAIRS_FILE)).unwrap();
        fs::write(dir.join(ENDS_FILE), "တယ်\t40\nနေ့\t2\n").unwrap();
        let tsv = Dictionary::load(&dict_path).unwrap();
        let tsv_pairs = Pairs::load(&dir.join(PAIRS_FILE), &tsv).unwrap();
        let built = build(&dict_path, &spec).unwrap();
        let loaded = open_files(built.files.into_iter().map(|(_, b)| b).collect()).unwrap();
        for word in ["တယ်", "နေ့", "နေ"] {
            let id = tsv.id(word).unwrap();
            assert_eq!(loaded.pairs.ends(id), tsv_pairs.ends(id), "{word}");
            assert_eq!(
                loaded.pairs.end_log_ratio(id, &loaded.dict),
                tsv_pairs.end_log_ratio(id, &tsv),
                "{word}"
            );
        }
        assert_eq!(loaded.pairs.ends(tsv.id("တယ်").unwrap()), 40);
        assert_eq!(loaded.pairs.ends(9999), 0);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn sections_this_engine_does_not_know_are_skipped() {
        let mut files = built_files();
        change_word_sections(&mut files, |sections| {
            sections.push((16, b"a section from a newer engine".to_vec()));
            sections.push((99, vec![0xff; 8]));
        });
        let loaded = open_files(files).unwrap();
        assert!(loaded.keep_latin.contains("tv"));
        assert!(!loaded.english.words("company").is_empty());
    }

    #[test]
    fn a_folder_without_english_keys_loads_with_none() {
        let mut files = built_files();
        change_word_sections(&mut files, |sections| {
            sections.retain(|(tag, _)| *tag != ENGLISH_TEXT && *tag != KEEP_LATIN_TEXT);
        });
        let loaded = open_files(files).unwrap();
        assert!(loaded.english.is_empty() && loaded.keep_latin.is_empty());
        assert!(!loaded.aliases.words("kyanaw").is_empty());
    }

    #[test]
    fn a_keep_latin_key_that_is_not_an_english_key_fails_the_build() {
        let (dict, spec) = sample();
        let dir =
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../target/test-binary-keep-latin");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        for name in [CANONICAL_KEYS_FILE, VARIANT_RULES_FILE, ENGLISH_KEYS_FILE] {
            fs::copy(spec.join(name), dir.join(name)).unwrap();
        }
        fs::write(dir.join(KEEP_LATIN_FILE), "tv\nnotakey\n").unwrap();
        let err = build(&dict, &dir).err().unwrap().to_string();
        assert!(
            err.contains(KEEP_LATIN_FILE) && err.contains(":2:") && err.contains("notakey"),
            "{err}"
        );
        fs::write(dir.join(KEEP_LATIN_FILE), "tv\n").unwrap();
        assert!(build(&dict, &dir).is_ok());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn damaged_files_are_rejected() {
        let files = built_files();
        for (file, name) in [(0, KEYS_FILE), (1, WORDS_FILE), (2, PAIRS_BIN_FILE)] {
            let mut flipped = files.clone();
            let byte = flipped.get_mut(file).unwrap().last_mut().unwrap();
            *byte ^= 0x40;
            let err = open_files(flipped).err().unwrap().to_string();
            assert!(err.contains("checksum") && err.contains(name), "{err}");

            let mut short = files.clone();
            short.get_mut(file).unwrap().pop();
            let err = open_files(short).err().unwrap().to_string();
            assert!(err.contains("length"), "{err}");

            let mut magic = files.clone();
            *magic.get_mut(file).unwrap().first_mut().unwrap() = b'X';
            let err = open_files(magic).err().unwrap().to_string();
            assert!(err.contains("magic"), "{err}");

            let mut tiny = files.clone();
            tiny.get_mut(file).unwrap().truncate(10);
            assert!(open_files(tiny).is_err());
        }
    }

    #[test]
    fn other_format_versions_are_rejected() {
        let mut files = built_files();
        let words = files.get_mut(1).unwrap();
        words.splice(8..12, 2u32.to_le_bytes());
        let err = open_files(files).err().unwrap().to_string();
        assert!(err.contains("format version 2"), "{err}");
    }

    #[test]
    fn files_from_different_builds_are_rejected() {
        let files = built_files();
        let (dict, spec) = sample();
        let other = Dictionary::parse("sar\tစား\t5\n").unwrap();
        assert_eq!(other.len(), 1);
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../target/test-binary-other");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let other_dict = dir.join("dict.tsv");
        fs::write(&other_dict, "sar\tစား\t5\n").unwrap();
        let other_files: Vec<Vec<u8>> = build(&other_dict, &spec)
            .unwrap()
            .files
            .into_iter()
            .map(|(_, bytes)| bytes)
            .collect();
        let mixed = vec![
            files.first().unwrap().clone(),
            other_files.get(1).unwrap().clone(),
            files.get(2).unwrap().clone(),
        ];
        let err = open_files(mixed).err().unwrap().to_string();
        assert!(err.contains("different builds"), "{err}");
        assert!(dict.is_file());
        let _ = fs::remove_dir_all(&dir);
    }
}
