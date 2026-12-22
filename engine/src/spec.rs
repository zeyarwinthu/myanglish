use std::collections::{HashMap, HashSet};
use std::path::Path;

use crate::error::{EngineError, read_file};
use crate::myanmar::{is_consonant, is_medial, sort_medials};

pub const CANONICAL_KEYS_FILE: &str = "canonical-keys.md";
pub const KEY_OVERRIDES_FILE: &str = "key-overrides.tsv";
pub const SPOKEN_KEYS_FILE: &str = "spoken-keys.tsv";
pub const ENGLISH_KEYS_FILE: &str = "english-keys.tsv";
pub const KEEP_LATIN_FILE: &str = "keep-latin.txt";

const CONSONANTS: &str = "Consonants";
const MEDIALS: &str = "Medials";
const RIMES: &str = "Rimes";
const TALL_AA: &str = "Tall AA consonants";
const SYLLABLES: &str = "Syllables";

const WA_HSWE: char = '\u{103D}';
const AA: char = '\u{102C}';
const TALL_AA_SIGN: char = '\u{102B}';

#[derive(Debug, Default)]
pub struct Spec {
    onsets: HashMap<String, Vec<String>>,
    rimes: HashMap<String, Vec<String>>,
    syllables: HashMap<String, Vec<String>>,
    tall_aa: HashSet<char>,
    syllable_prefixes: HashMap<String, SyllablePrefix>,
}

#[derive(Clone, Copy, Debug, Default)]
struct SyllablePrefix {
    next: u32,
    complete: bool,
}

struct Row {
    line: usize,
    cells: Vec<String>,
}

/// The alias keys of `key-overrides.tsv`: every key after a word's first (spelling) key.
#[derive(Debug, Default)]
pub struct Aliases {
    words: HashMap<String, Vec<String>>,
}

impl Aliases {
    pub fn load(spec_dir: &Path) -> Result<Aliases, EngineError> {
        load_keys(spec_dir, KEY_OVERRIDES_FILE, Aliases::parse)
    }

    pub fn parse(text: &str) -> Result<Aliases, (usize, String)> {
        parse_keys(text, 1).map(|words| Aliases { words })
    }

    /// The words that list `key` as an alias.
    pub fn words(&self, key: &str) -> &[String] {
        self.words.get(key).map_or(&[], Vec::as_slice)
    }

    pub fn is_empty(&self) -> bool {
        self.words.is_empty()
    }
}

/// The keys of `spoken-keys.tsv`: how formal written words are said, e.g. သည် typed `tal`.
/// A word typed this way costs `scoring.spoken_key_penalty` and is never listed first when the
/// whole input is the key.
#[derive(Debug, Default)]
pub struct SpokenKeys {
    words: HashMap<String, Vec<String>>,
}

impl SpokenKeys {
    pub fn load(spec_dir: &Path) -> Result<SpokenKeys, EngineError> {
        load_keys(spec_dir, SPOKEN_KEYS_FILE, SpokenKeys::parse)
    }

    pub fn parse(text: &str) -> Result<SpokenKeys, (usize, String)> {
        parse_keys(text, 0).map(|words| SpokenKeys { words })
    }

    /// The words that `key` is a spoken form of.
    pub fn words(&self, key: &str) -> &[String] {
        self.words.get(key).map_or(&[], Vec::as_slice)
    }

    pub fn is_empty(&self) -> bool {
        self.words.is_empty()
    }
}

/// The keys of `english-keys.tsv`: loanwords typed in English spelling. Typed as the whole
/// input, an English key puts its words first (as an alias does) and also offers the Latin.
#[derive(Debug, Default)]
pub struct EnglishKeys {
    words: HashMap<String, Vec<String>>,
}

impl EnglishKeys {
    pub fn load(spec_dir: &Path) -> Result<EnglishKeys, EngineError> {
        load_keys(spec_dir, ENGLISH_KEYS_FILE, EnglishKeys::parse)
    }

    pub fn parse(text: &str) -> Result<EnglishKeys, (usize, String)> {
        parse_keys(text, 0).map(|words| EnglishKeys { words })
    }

    /// The words that list `key` as an English key.
    pub fn words(&self, key: &str) -> &[String] {
        self.words.get(key).map_or(&[], Vec::as_slice)
    }

    pub fn is_empty(&self) -> bool {
        self.words.is_empty()
    }
}

/// The English keys of `keep-latin.txt`, one per line: typed as the whole input, their Latin
/// comes before the Myanmar word.
#[derive(Debug, Default)]
pub struct KeepLatin {
    keys: HashSet<String>,
}

impl KeepLatin {
    /// Never fails: a missing Latin candidate must never stop the engine from loading, so a file
    /// that cannot be read gives no keys and a line that is not an English key is skipped.
    pub fn load(spec_dir: &Path, english: &EnglishKeys) -> KeepLatin {
        read_file(&spec_dir.join(KEEP_LATIN_FILE))
            .map(|text| KeepLatin::parse(&text, english))
            .unwrap_or_default()
    }

    /// Skips the lines that are not a key in `english`.
    pub fn parse(text: &str, english: &EnglishKeys) -> KeepLatin {
        let keys = keep_latin_lines(text)
            .filter(|(_, key)| !english.words(key).is_empty())
            .map(|(_, key)| key.to_string())
            .collect();
        KeepLatin { keys }
    }

    /// For building a dictionary folder: every line must be a key in `english`.
    pub fn check(text: &str, english: &EnglishKeys) -> Result<(), (usize, String)> {
        match keep_latin_lines(text).find(|(_, key)| english.words(key).is_empty()) {
            Some((line, key)) => {
                Err((line, format!("{key:?} is not a key in {ENGLISH_KEYS_FILE}")))
            }
            None => Ok(()),
        }
    }

    pub fn contains(&self, key: &str) -> bool {
        self.keys.contains(key)
    }

    pub fn is_empty(&self) -> bool {
        self.keys.is_empty()
    }
}

fn keep_latin_lines(text: &str) -> impl Iterator<Item = (usize, &str)> {
    text.lines()
        .enumerate()
        .map(|(index, line)| (index + 1, line.trim()))
        .filter(|(_, line)| !line.is_empty() && !line.starts_with('#'))
}

fn load_keys<T: Default>(
    spec_dir: &Path,
    name: &str,
    parse: fn(&str) -> Result<T, (usize, String)>,
) -> Result<T, EngineError> {
    let path = spec_dir.join(name);
    if !path.is_file() {
        return Ok(T::default());
    }
    let text = read_file(&path)?;
    parse(&text).map_err(|(line, message)| EngineError::Spec {
        path,
        line,
        message,
    })
}

/// Reads word<TAB>keys lines into key -> words, leaving out the first `skip` keys of each line.
fn parse_keys(text: &str, skip: usize) -> Result<HashMap<String, Vec<String>>, (usize, String)> {
    let mut words: HashMap<String, Vec<String>> = HashMap::new();
    for (index, line) in text.lines().enumerate() {
        if line.trim().is_empty() || line.starts_with('#') {
            continue;
        }
        let mut parts = line.split('\t');
        let (Some(word), Some(keys), None) = (parts.next(), parts.next(), parts.next()) else {
            return Err((index + 1, "expected word<TAB>keys".to_string()));
        };
        let word = word.trim();
        let keys: Vec<&str> = keys.split_whitespace().collect();
        if word.is_empty() || keys.is_empty() {
            return Err((
                index + 1,
                "expected a word and at least one key".to_string(),
            ));
        }
        if let Some(bad) = keys
            .iter()
            .find(|key| !key.bytes().all(|b| b.is_ascii_lowercase()))
        {
            return Err((index + 1, format!("key {bad:?} must be lowercase a-z")));
        }
        for key in keys.iter().skip(skip) {
            let list = words.entry((*key).to_string()).or_default();
            if !list.iter().any(|w| w == word) {
                list.push(word.to_string());
            }
        }
    }
    Ok(words)
}

impl Spec {
    pub fn load(spec_dir: &Path) -> Result<Spec, EngineError> {
        let path = spec_dir.join(CANONICAL_KEYS_FILE);
        let text = read_file(&path)?;
        Spec::parse(&text).map_err(|(line, message)| EngineError::Spec {
            path,
            line,
            message,
        })
    }

    pub fn parse(text: &str) -> Result<Spec, (usize, String)> {
        let tables = parse_tables(text);
        let mut spec = Spec::default();
        for name in [CONSONANTS, MEDIALS, RIMES] {
            if !tables.contains_key(name) {
                return Err((0, format!("missing table \"## {name}\"")));
            }
        }
        for name in [CONSONANTS, MEDIALS] {
            for row in tables.get(name).into_iter().flatten() {
                let (myanmar, key) = myanmar_and_key(row, true)?;
                if myanmar.is_empty() {
                    return Err((row.line, "onset spelling is empty".to_string()));
                }
                push_unique(&mut spec.onsets, key, myanmar);
            }
        }
        let base_onsets: Vec<(String, String)> = spec
            .onsets
            .iter()
            .filter(|(key, _)| !key.is_empty() && !key.ends_with('w'))
            .filter_map(|(key, spellings)| {
                spellings
                    .first()
                    .map(|first| (format!("{key}w"), format!("{first}{WA_HSWE}")))
            })
            .collect();
        for (key, myanmar) in base_onsets {
            if !spec.onsets.contains_key(&key) {
                push_unique(&mut spec.onsets, key, sort_medials(&myanmar));
            }
        }
        for row in tables.get(RIMES).into_iter().flatten() {
            let (myanmar, key) = myanmar_and_key(row, false)?;
            push_unique(&mut spec.rimes, key, myanmar);
        }
        for row in tables.get(SYLLABLES).into_iter().flatten() {
            let (myanmar, key) = myanmar_and_key(row, false)?;
            if myanmar.is_empty() {
                return Err((row.line, "syllable spelling is empty".to_string()));
            }
            push_unique(&mut spec.syllables, key, myanmar);
        }
        for row in tables.get(TALL_AA).into_iter().flatten() {
            let cell = row.cells.first().map(String::as_str).unwrap_or("");
            let mut chars = cell.chars();
            match (chars.next(), chars.next()) {
                (Some(c), None) if is_consonant(c) => {
                    spec.tall_aa.insert(c);
                }
                _ => return Err((row.line, format!("{cell:?} is not one consonant"))),
            }
        }
        spec.syllable_prefixes = syllable_prefixes(&spec.onsets, &spec.rimes);
        Ok(spec)
    }

    pub fn is_onset(&self, key: &str) -> bool {
        self.onsets.contains_key(key)
    }

    pub fn is_rime(&self, key: &str) -> bool {
        self.rimes.contains_key(key)
    }

    pub fn onset_keys(&self) -> impl Iterator<Item = &str> {
        self.onsets.keys().map(String::as_str)
    }

    pub fn rime_keys(&self) -> impl Iterator<Item = &str> {
        self.rimes.keys().map(String::as_str)
    }

    pub fn split_syllable(&self, key: &str) -> Vec<(String, String)> {
        let mut splits = Vec::new();
        for i in 0..key.len() {
            if let (Some(onset), Some(rime)) = (key.get(..i), key.get(i..))
                && self.is_onset(onset)
                && self.is_rime(rime)
            {
                splits.push((onset.to_string(), rime.to_string()));
            }
        }
        splits
    }

    pub(crate) fn is_syllable(&self, key: &str) -> bool {
        self.syllable_prefixes
            .get(key)
            .is_some_and(|prefix| prefix.complete)
    }

    pub(crate) fn is_syllable_prefix(&self, key: &str) -> bool {
        self.syllable_prefixes.contains_key(key)
    }

    pub(crate) fn next_letters(&self, key: &str) -> impl Iterator<Item = char> {
        let next = self
            .syllable_prefixes
            .get(key)
            .map_or(0, |prefix| prefix.next);
        ('a'..='z')
            .zip(0u32..)
            .filter(move |&(_, bit)| next & (1 << bit) != 0)
            .map(|(letter, _)| letter)
    }

    pub fn compose(&self, onset: &str, rime: &str) -> Option<String> {
        let onset_spelling = self.onsets.get(onset)?.first()?;
        let rime_spelling = self.rimes.get(rime)?.first()?;
        let mut onset_chars = onset_spelling.chars();
        let base = onset_chars.next()?;
        let has_medial = onset_chars.any(is_medial) || rime_spelling.starts_with(WA_HSWE);
        let rime_spelling = if self.tall_aa.contains(&base) && !has_medial {
            rime_spelling.replace(AA, &TALL_AA_SIGN.to_string())
        } else {
            rime_spelling.clone()
        };
        Some(sort_medials(&format!("{onset_spelling}{rime_spelling}")))
    }

    pub fn spellings(&self, onset: &str, rime: &str) -> Vec<String> {
        let key = format!("{onset}{rime}");
        let mut out: Vec<String> = self.syllables.get(&key).cloned().unwrap_or_default();
        if let Some(composed) = self.compose(onset, rime)
            && !out.contains(&composed)
        {
            out.push(composed);
        }
        out
    }

    pub fn all_spellings(&self) -> impl Iterator<Item = &str> {
        self.onsets
            .values()
            .chain(self.syllables.values())
            .flatten()
            .map(String::as_str)
    }
}

fn syllable_prefixes(
    onsets: &HashMap<String, Vec<String>>,
    rimes: &HashMap<String, Vec<String>>,
) -> HashMap<String, SyllablePrefix> {
    let mut out: HashMap<String, SyllablePrefix> = HashMap::new();
    for onset in onsets.keys() {
        for rime in rimes.keys() {
            let key = format!("{onset}{rime}");
            let bytes = key.as_bytes();
            for end in 1..=key.len() {
                let Some(prefix) = key.get(..end) else {
                    continue;
                };
                let slot = out.entry(prefix.to_string()).or_default();
                match bytes.get(end) {
                    Some(&b) if b.is_ascii_lowercase() => slot.next |= 1 << (b - b'a'),
                    Some(_) => {}
                    None => slot.complete = true,
                }
            }
        }
    }
    out
}

fn push_unique(map: &mut HashMap<String, Vec<String>>, key: String, myanmar: String) {
    let list = map.entry(key).or_default();
    if !list.contains(&myanmar) {
        list.push(myanmar);
    }
}

fn myanmar_and_key(row: &Row, allow_empty_key: bool) -> Result<(String, String), (usize, String)> {
    let (Some(myanmar), Some(key)) = (row.cells.first(), row.cells.get(1)) else {
        return Err((row.line, "expected at least two columns".to_string()));
    };
    let key = if allow_empty_key && key == "-" {
        String::new()
    } else if !key.is_empty() && key.chars().all(|c| c.is_ascii_lowercase()) {
        key.clone()
    } else {
        return Err((row.line, format!("key {key:?} must be lowercase a-z")));
    };
    Ok((myanmar.clone(), key))
}

fn is_separator(cells: &[&str]) -> bool {
    cells
        .iter()
        .all(|c| !c.is_empty() && c.chars().all(|ch| ch == '-' || ch == ':'))
}

fn parse_tables(text: &str) -> HashMap<String, Vec<Row>> {
    let mut tables: HashMap<String, Vec<Row>> = HashMap::new();
    let mut section: Option<String> = None;
    let mut header_seen = false;
    for (index, raw) in text.lines().enumerate() {
        let line = raw.trim();
        if let Some(heading) = line.strip_prefix("## ") {
            section = Some(heading.trim().to_string());
            header_seen = false;
            continue;
        }
        let Some(name) = &section else {
            continue;
        };
        let Some(inner) = line.strip_prefix('|') else {
            continue;
        };
        let inner = inner.strip_suffix('|').unwrap_or(inner);
        let raw_cells: Vec<&str> = inner.split('|').map(str::trim).collect();
        if is_separator(&raw_cells) {
            continue;
        }
        if !header_seen {
            header_seen = true;
            continue;
        }
        let cells = raw_cells
            .iter()
            .map(|c| c.replace(['\u{25CC}', '`'], ""))
            .collect();
        tables.entry(name.clone()).or_default().push(Row {
            line: index + 1,
            cells,
        });
    }
    tables
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "\
# Title

## Consonants

| Myanmar | Key |
| --- | --- |
| ပ | p |
| က | k |
| အ | - |
| ရ | y |

## Medials

| Myanmar | Key |
| --- | --- |
| ကျ | ky |
| ရှ | sh |

## Rimes

| Myanmar | Key |
| --- | --- |
| ◌ | a |
| ◌ာ | ar |
| ◌ော | aw |
| ◌ေ | ay |
| ◌ွန် | un |

## Tall AA consonants

| Consonant | Status |
| --- | --- |
| ပ | NEEDS REVIEW |

## Syllables

| Myanmar | Key |
| --- | --- |
| ကား | kar |
";

    #[test]
    fn composes_syllables() {
        let spec = Spec::parse(SAMPLE).unwrap();
        assert_eq!(spec.compose("p", "ar").as_deref(), Some("ပါ"));
        assert_eq!(spec.compose("p", "aw").as_deref(), Some("ပေါ"));
        assert_eq!(spec.compose("k", "ar").as_deref(), Some("ကာ"));
        assert_eq!(spec.compose("", "ar").as_deref(), Some("အာ"));
        assert_eq!(spec.compose("ky", "un").as_deref(), Some("ကျွန်"));
        assert_eq!(spec.compose("shw", "ay").as_deref(), Some("ရွှေ"));
        assert_eq!(spec.compose("x", "ar"), None);
    }

    #[test]
    fn syllable_rows_come_first() {
        let spec = Spec::parse(SAMPLE).unwrap();
        assert_eq!(spec.spellings("k", "ar"), vec!["ကား", "ကာ"]);
    }

    #[test]
    fn generates_wa_hswe_onsets() {
        let spec = Spec::parse(SAMPLE).unwrap();
        assert!(spec.is_onset("kw"));
        assert!(spec.is_onset("kyw"));
        assert!(!spec.is_onset("w"));
    }

    #[test]
    fn splits_canonical_syllables() {
        let spec = Spec::parse(SAMPLE).unwrap();
        assert_eq!(spec.split_syllable("par"), vec![("p".into(), "ar".into())]);
        assert!(spec.split_syllable("pe").is_empty());
    }

    #[test]
    fn knows_syllables_and_their_beginnings() {
        let spec = Spec::parse(SAMPLE).unwrap();
        assert!(spec.is_syllable("par"));
        assert!(spec.is_syllable("ar"));
        assert!(spec.is_syllable("kyun"));
        assert!(!spec.is_syllable("pe"));
        assert!(!spec.is_syllable("parpar"));
        for prefix in ["p", "pa", "par", "k", "ky", "kyu", "a", "s"] {
            assert!(spec.is_syllable_prefix(prefix), "{prefix}");
        }
        for other in ["pe", "parp", "x", "kyaun"] {
            assert!(!spec.is_syllable_prefix(other), "{other}");
        }
    }

    #[test]
    fn keep_latin_lines_must_be_english_keys() {
        let english = EnglishKeys::parse("# c\nတီဗွီ\ttv\nကီလိုမီတာ\tkilometer km\n").unwrap();
        assert_eq!(english.words("km"), ["ကီလိုမီတာ"]);
        let text = "# comment\ntv\n\nTV\nradio\n km \n";
        let keep = KeepLatin::parse(text, &english);
        assert!(keep.contains("tv") && keep.contains("km"));
        assert!(!keep.contains("radio") && !keep.contains("TV"));
        assert_eq!(KeepLatin::check(text, &english).err().map(|e| e.0), Some(4));
        assert_eq!(KeepLatin::check("tv\nkm\n", &english), Ok(()));
        assert!(KeepLatin::parse("", &english).is_empty());
        assert!(KeepLatin::load(Path::new("no-such-spec-folder"), &english).is_empty());
    }

    #[test]
    fn rejects_bad_rows() {
        let missing = "## Consonants\n\n| A | B |\n| - | - |\n| က | k |\n";
        assert!(Spec::parse(missing).is_err());
        let bad_key = SAMPLE.replace("| ပ | p |", "| ပ | P |");
        assert_eq!(Spec::parse(&bad_key).unwrap_err().0, 7);
    }
}
