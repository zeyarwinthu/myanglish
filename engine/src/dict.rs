use std::collections::{HashMap, HashSet};
use std::path::Path;

use crate::binary::MappedDict;
use crate::error::{EngineError, read_file};

pub const COMPLETION_TABLE_PREFIX: usize = 3;
pub const COMPLETION_TABLE_TOP: usize = 3;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Entry<'a> {
    pub word: &'a str,
    pub freq: u64,
    pub id: u32,
}

#[derive(Debug)]
pub struct Dictionary {
    store: Store,
    total: u64,
}

#[derive(Debug)]
enum Store {
    Tsv(TsvStore),
    Mapped(MappedDict),
}

#[derive(Debug, Default)]
pub(crate) struct TsvStore {
    entries: HashMap<String, Vec<(u32, u64)>>,
    sorted_keys: Vec<String>,
    prefixes: HashSet<String>,
    ids: HashMap<String, u32>,
    words: Vec<String>,
    word_freq: Vec<u64>,
    short: HashMap<String, Vec<(u32, u64)>>,
}

impl Default for Dictionary {
    fn default() -> Dictionary {
        Dictionary {
            store: Store::Tsv(TsvStore::default()),
            total: 0,
        }
    }
}

impl Dictionary {
    pub fn load(path: &Path) -> Result<Dictionary, EngineError> {
        let text = read_file(path)?;
        Dictionary::parse(&text).map_err(|(line, message)| EngineError::Dictionary {
            path: path.to_path_buf(),
            line,
            message,
        })
    }

    pub fn parse(text: &str) -> Result<Dictionary, (usize, String)> {
        let mut store = TsvStore::default();
        for (index, line) in text.lines().enumerate() {
            let line_no = index + 1;
            if line.trim().is_empty() || line.starts_with('#') {
                continue;
            }
            let fields: Vec<&str> = line.split('\t').collect();
            let [key, word, freq] = fields.as_slice() else {
                return Err((line_no, "expected key<TAB>word<TAB>frequency".to_string()));
            };
            if key.is_empty() || !key.chars().all(|c| c.is_ascii_lowercase()) {
                return Err((line_no, format!("key {key:?} must be lowercase a-z")));
            }
            if word.trim().is_empty() {
                return Err((line_no, "word is empty".to_string()));
            }
            let freq: u64 = freq
                .trim()
                .parse()
                .map_err(|_| (line_no, format!("frequency {freq:?} is not a whole number")))?;
            if freq == 0 {
                return Err((line_no, "frequency must be above 0".to_string()));
            }
            store
                .insert(key, word, freq)
                .map_err(|message| (line_no, message))?;
        }
        let total = store
            .word_freq
            .iter()
            .fold(0, |sum: u64, &freq| sum.saturating_add(freq));
        store.sorted_keys = store.entries.keys().cloned().collect();
        store.sorted_keys.sort_unstable();
        store.short = store.short_table();
        Ok(Dictionary {
            store: Store::Tsv(store),
            total,
        })
    }

    pub(crate) fn from_mapped(mapped: MappedDict) -> Dictionary {
        Dictionary {
            total: mapped.total(),
            store: Store::Mapped(mapped),
        }
    }

    pub(crate) fn tsv(&self) -> Option<&TsvStore> {
        match &self.store {
            Store::Tsv(store) => Some(store),
            Store::Mapped(_) => None,
        }
    }

    pub fn lookup(&self, key: &str) -> Vec<Entry<'_>> {
        match &self.store {
            Store::Tsv(store) => store.lookup(key),
            Store::Mapped(mapped) => mapped.lookup(key),
        }
    }

    pub fn complete(&self, prefix: &str, limit: usize) -> Vec<Entry<'_>> {
        let mut top: Vec<Entry<'_>> = Vec::with_capacity(limit + 1);
        match &self.store {
            Store::Tsv(store) => {
                if let Some(short) = store.short_completions(prefix, limit) {
                    return short;
                }
                let first = store.sorted_keys.partition_point(|k| k.as_str() < prefix);
                let keys = store.sorted_keys.get(first..).unwrap_or_default();
                for key in keys.iter().take_while(|k| k.starts_with(prefix)) {
                    if key != prefix {
                        for entry in store.lookup(key) {
                            add_top(&mut top, entry, limit);
                        }
                    }
                }
            }
            Store::Mapped(mapped) => {
                if let Some(short) = mapped.short_completions(prefix, limit) {
                    return short;
                }
                mapped.for_each_completion(prefix, |entry| add_top(&mut top, entry, limit));
            }
        }
        top
    }

    pub fn has_prefix(&self, prefix: &str) -> bool {
        match &self.store {
            Store::Tsv(store) => store.prefixes.contains(prefix),
            Store::Mapped(mapped) => mapped.has_prefix(prefix),
        }
    }

    pub fn id(&self, word: &str) -> Option<u32> {
        match &self.store {
            Store::Tsv(store) => store.ids.get(word).copied(),
            Store::Mapped(mapped) => mapped.id(word),
        }
    }

    pub fn word(&self, id: u32) -> Option<&str> {
        match &self.store {
            Store::Tsv(store) => store.word(id),
            Store::Mapped(mapped) => mapped.word(id),
        }
    }

    pub fn word_freq(&self, id: u32) -> u64 {
        match &self.store {
            Store::Tsv(store) => usize::try_from(id)
                .ok()
                .and_then(|index| store.word_freq.get(index))
                .copied()
                .unwrap_or(0),
            Store::Mapped(mapped) => mapped.word_freq(id),
        }
    }

    pub fn total(&self) -> u64 {
        self.total
    }

    pub fn log_prob(&self, freq: u64) -> f64 {
        (freq.max(1) as f64 / self.total.max(1) as f64).ln()
    }

    pub fn min_log_prob(&self) -> f64 {
        self.log_prob(1)
    }

    pub fn len(&self) -> usize {
        match &self.store {
            Store::Tsv(store) => store.words.len(),
            Store::Mapped(mapped) => mapped.len(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

impl TsvStore {
    fn insert(&mut self, key: &str, word: &str, freq: u64) -> Result<(), String> {
        let id = match self.ids.get(word) {
            Some(&id) => id,
            None => {
                let id =
                    u32::try_from(self.words.len()).map_err(|_| "too many words".to_string())?;
                self.ids.insert(word.to_string(), id);
                self.words.push(word.to_string());
                self.word_freq.push(0);
                id
            }
        };
        for end in 1..=key.len() {
            if let Some(prefix) = key.get(..end) {
                self.prefixes.insert(prefix.to_string());
            }
        }
        let entries = self.entries.entry(key.to_string()).or_default();
        let key_freq = if let Some(entry) = entries.iter_mut().find(|(e, _)| *e == id) {
            entry.1 = entry.1.saturating_add(freq);
            entry.1
        } else {
            entries.push((id, freq));
            freq
        };
        if let Some(word_freq) = usize::try_from(id)
            .ok()
            .and_then(|index| self.word_freq.get_mut(index))
        {
            *word_freq = (*word_freq).max(key_freq);
        }
        Ok(())
    }

    fn lookup(&self, key: &str) -> Vec<Entry<'_>> {
        self.entries
            .get(key)
            .into_iter()
            .flatten()
            .filter_map(|&(id, freq)| self.word(id).map(|word| Entry { word, freq, id }))
            .collect()
    }

    fn word(&self, id: u32) -> Option<&str> {
        usize::try_from(id)
            .ok()
            .and_then(|index| self.words.get(index))
            .map(String::as_str)
    }

    fn short_table(&self) -> HashMap<String, Vec<(u32, u64)>> {
        let mut table: HashMap<String, Vec<Entry<'_>>> = HashMap::new();
        for key in &self.sorted_keys {
            let entries = self.lookup(key);
            for len in 1..=COMPLETION_TABLE_PREFIX.min(key.len().saturating_sub(1)) {
                if let Some(prefix) = key.get(..len) {
                    let top = table.entry(prefix.to_string()).or_default();
                    for &entry in &entries {
                        add_top(top, entry, COMPLETION_TABLE_TOP);
                    }
                }
            }
        }
        table
            .into_iter()
            .map(|(prefix, top)| (prefix, top.iter().map(|e| (e.id, e.freq)).collect()))
            .collect()
    }

    fn short_completions(&self, prefix: &str, limit: usize) -> Option<Vec<Entry<'_>>> {
        if limit > COMPLETION_TABLE_TOP || !(1..=COMPLETION_TABLE_PREFIX).contains(&prefix.len()) {
            return None;
        }
        let top = self.short.get(prefix).map(Vec::as_slice).unwrap_or(&[]);
        Some(
            top.iter()
                .take(limit)
                .filter_map(|&(id, freq)| self.word(id).map(|word| Entry { word, freq, id }))
                .collect(),
        )
    }

    pub(crate) fn short(&self) -> Vec<(&str, &[(u32, u64)])> {
        let mut out: Vec<(&str, &[(u32, u64)])> = self
            .short
            .iter()
            .map(|(prefix, top)| (prefix.as_str(), top.as_slice()))
            .collect();
        out.sort_unstable_by_key(|&(prefix, _)| prefix);
        out
    }

    pub(crate) fn words(&self) -> impl Iterator<Item = (&str, u64)> {
        self.words
            .iter()
            .zip(&self.word_freq)
            .map(|(word, &freq)| (word.as_str(), freq))
    }

    pub(crate) fn keys(&self) -> impl Iterator<Item = (&str, &[(u32, u64)])> {
        self.sorted_keys.iter().map(|key| {
            let entries = self.entries.get(key).map(Vec::as_slice).unwrap_or(&[]);
            (key.as_str(), entries)
        })
    }
}

fn add_top<'a>(top: &mut Vec<Entry<'a>>, entry: Entry<'a>, limit: usize) {
    let better = |a: &Entry, b: &Entry| (b.freq, a.word) < (a.freq, b.word);
    if let Some(index) = top.iter().position(|e| e.id == entry.id) {
        if top.get(index).is_some_and(|old| better(&entry, old)) {
            top.remove(index);
        } else {
            return;
        }
    }
    let at = top.partition_point(|e| better(e, &entry));
    if at < limit {
        top.insert(at, entry);
        top.truncate(limit);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_entries_and_prefixes() {
        let dict =
            Dictionary::parse("# comment\nsar\tစား\t30\nsar\tစာ\t20\n\nlar\tလာ\t5\r\n").unwrap();
        assert_eq!(dict.len(), 3);
        assert_eq!(dict.lookup("sar").len(), 2);
        assert!(dict.has_prefix("s"));
        assert!(dict.has_prefix("sa"));
        assert!(dict.has_prefix("sar"));
        assert!(!dict.has_prefix("sarr"));
        assert!(dict.lookup("xyz").is_empty());
        assert!((dict.log_prob(55) - 0.0).abs() < 1e-9);
    }

    #[test]
    fn merges_duplicate_words() {
        let dict = Dictionary::parse("sar\tစား\t3\nsar\tစား\t4\n").unwrap();
        assert_eq!(
            dict.lookup("sar"),
            [Entry {
                word: "စား",
                freq: 7,
                id: 0
            }]
        );
    }

    #[test]
    fn alias_keys_count_the_word_once() {
        let dict =
            Dictionary::parse("kyuntaw\tကျွန်တော်\t10\nkyanaw\tကျွန်တော်\t10\npar\tပါ\t30\n").unwrap();
        assert_eq!(dict.len(), 2);
        assert_eq!(dict.lookup("kyuntaw"), dict.lookup("kyanaw"));
        assert!(dict.has_prefix("kyan"));
        assert!((dict.log_prob(40) - 0.0).abs() < 1e-9);
    }

    #[test]
    fn completes_a_key_prefix_by_frequency() {
        let dict = Dictionary::parse(
            "mingalarpar\tမင်္ဂလာပါ\t50\nmin\tမင်း\t90\nmyanmar\tမြန်မာ\t70\n\
             kyuntaw\tကျွန်တော်\t40\nkyanaw\tကျွန်တော်\t40\nkyay\tကျေး\t30\nka\tက\t9\n",
        )
        .unwrap();
        let words = |prefix: &str, limit: usize| -> Vec<&str> {
            dict.complete(prefix, limit)
                .into_iter()
                .map(|e| e.word)
                .collect()
        };
        assert_eq!(words("mingalarp", 3), ["မင်္ဂလာပါ"]);
        assert_eq!(words("m", 3), ["မင်း", "မြန်မာ", "မင်္ဂလာပါ"]);
        assert_eq!(words("m", 1), ["မင်း"]);
        assert_eq!(words("min", 3), ["မင်္ဂလာပါ"]);
        assert_eq!(words("ky", 3), ["ကျွန်တော်", "ကျေး"]);
        assert!(words("x", 3).is_empty());
        assert!(words("mingalarpar", 3).is_empty());
    }

    #[test]
    fn short_prefixes_match_a_full_scan() {
        let path =
            std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/data/sample_dict.tsv");
        let dict = Dictionary::load(&path).unwrap();
        let mut prefixes: Vec<String> = Vec::new();
        for a in 'a'..='z' {
            prefixes.push(a.to_string());
            for b in 'a'..='z' {
                prefixes.push(format!("{a}{b}"));
                for c in "aeiouwyhgnrt".chars() {
                    prefixes.push(format!("{a}{b}{c}"));
                }
            }
        }
        let mut found = 0;
        for prefix in &prefixes {
            let scan = dict.complete(prefix, COMPLETION_TABLE_TOP + 1);
            found += usize::from(!scan.is_empty());
            for limit in 1..=COMPLETION_TABLE_TOP {
                let expected: Vec<Entry> = scan.iter().take(limit).copied().collect();
                assert_eq!(dict.complete(prefix, limit), expected, "{prefix} {limit}");
            }
        }
        assert!(found > 20, "{found}");
    }

    #[test]
    fn words_have_ids_and_frequencies() {
        let dict = Dictionary::parse("sar\tစား\t30\nsar\tစာ\t20\nsa\tစာ\t20\n").unwrap();
        let id = dict.id("စာ").unwrap();
        assert_eq!(dict.word_freq(id), 20);
        assert_eq!(dict.word(id), Some("စာ"));
        assert_eq!(dict.lookup("sa").first().map(|e| e.id), Some(id));
        assert_eq!(dict.id("ဆာ"), None);
        assert_eq!(dict.word_freq(99), 0);
        assert_eq!(dict.word(99), None);
    }

    #[test]
    fn reports_bad_lines() {
        assert_eq!(Dictionary::parse("sar\tစား\n").unwrap_err().0, 1);
        assert_eq!(
            Dictionary::parse("ok\tက\t1\nSar\tစား\t1\n").unwrap_err().0,
            2
        );
        assert_eq!(Dictionary::parse("sar\tစား\tmany\n").unwrap_err().0, 1);
        assert_eq!(Dictionary::parse("sar\tစား\t0\n").unwrap_err().0, 1);
    }
}
