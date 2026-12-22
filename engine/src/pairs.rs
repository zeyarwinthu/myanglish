use std::collections::HashMap;
use std::path::Path;

use crate::binary::MappedPairs;
use crate::dict::Dictionary;
use crate::error::{EngineError, read_file};

pub const PAIRS_FILE: &str = "pairs.tsv";
pub const ENDS_FILE: &str = "ends.tsv";
const END_PRIOR: f64 = 20.0;

#[derive(Debug)]
pub struct Pairs {
    store: Store,
    ends: HashMap<u32, u64>,
    ends_total: u64,
}

#[derive(Debug)]
enum Store {
    Tsv(HashMap<(u32, u32), f32>),
    Mapped(MappedPairs),
}

impl Default for Pairs {
    fn default() -> Pairs {
        Pairs {
            store: Store::Tsv(HashMap::new()),
            ends: HashMap::new(),
            ends_total: 0,
        }
    }
}

impl Pairs {
    pub fn load(path: &Path, dict: &Dictionary) -> Result<Pairs, EngineError> {
        let text = read_file(path)?;
        let error = |path: &Path, (line, message): (usize, String)| EngineError::Dictionary {
            path: path.to_path_buf(),
            line,
            message,
        };
        let pairs = Pairs::parse(&text, dict).map_err(|e| error(path, e))?;
        let ends_path = path.with_file_name(ENDS_FILE);
        if !ends_path.is_file() {
            return Ok(pairs);
        }
        let text = read_file(&ends_path)?;
        pairs
            .with_ends(&text, dict)
            .map_err(|e| error(&ends_path, e))
    }

    /// Adds how often each word ends a sentence or clause: word<TAB>count lines.
    pub(crate) fn with_ends(
        mut self,
        text: &str,
        dict: &Dictionary,
    ) -> Result<Pairs, (usize, String)> {
        for (index, line) in text.lines().enumerate() {
            let line_no = index + 1;
            if line.trim().is_empty() || line.starts_with('#') {
                continue;
            }
            let Some((word, count)) = line.split_once('\t') else {
                return Err((line_no, "expected word<TAB>count".to_string()));
            };
            let count: u64 = count
                .trim()
                .parse()
                .map_err(|_| (line_no, format!("count {count:?} is not a whole number")))?;
            if let Some(id) = dict.id(word) {
                let slot = self.ends.entry(id).or_insert(0);
                *slot = slot.saturating_add(count);
                self.ends_total = self.ends_total.saturating_add(count);
            }
        }
        Ok(self)
    }

    pub fn parse(text: &str, dict: &Dictionary) -> Result<Pairs, (usize, String)> {
        let mut counts: HashMap<(u32, u32), u64> = HashMap::new();
        for (index, line) in text.lines().enumerate() {
            let line_no = index + 1;
            if line.trim().is_empty() || line.starts_with('#') {
                continue;
            }
            let fields: Vec<&str> = line.split('\t').collect();
            let [first, second, count] = fields.as_slice() else {
                return Err((line_no, "expected word1<TAB>word2<TAB>count".to_string()));
            };
            let count: u64 = count
                .trim()
                .parse()
                .map_err(|_| (line_no, format!("count {count:?} is not a whole number")))?;
            if count == 0 {
                return Err((line_no, "count must be above 0".to_string()));
            }
            if let (Some(first), Some(second)) = (dict.id(first), dict.id(second)) {
                let slot = counts.entry((first, second)).or_insert(0);
                *slot = slot.saturating_add(count);
            }
        }
        let log_probs = counts
            .into_iter()
            .map(|((first, second), count)| {
                let p = count as f64 / dict.word_freq(first).max(1) as f64;
                ((first, second), p.min(1.0).ln() as f32)
            })
            .collect();
        Ok(Pairs {
            store: Store::Tsv(log_probs),
            ends: HashMap::new(),
            ends_total: 0,
        })
    }

    pub(crate) fn from_mapped(mapped: MappedPairs) -> Pairs {
        let ends_total = mapped.ends_total();
        Pairs {
            store: Store::Mapped(mapped),
            ends: HashMap::new(),
            ends_total,
        }
    }

    pub(crate) fn ends(&self, word: u32) -> u64 {
        match &self.store {
            Store::Tsv(_) => self.ends.get(&word).copied().unwrap_or(0),
            Store::Mapped(mapped) => mapped.ends(word),
        }
    }

    pub(crate) fn has_ends(&self) -> bool {
        self.ends_total > 0
    }

    /// How much more often than the average word this one ends a sentence or clause, as a
    /// natural log: 0 for an average word, or without that data.
    pub(crate) fn end_log_ratio(&self, word: u32, dict: &Dictionary) -> f64 {
        if !self.has_ends() || dict.total() == 0 {
            return 0.0;
        }
        let average = self.ends_total as f64 / dict.total() as f64;
        let share = (self.ends(word) as f64 + END_PRIOR * average)
            / (dict.word_freq(word) as f64 + END_PRIOR);
        (share / average).ln()
    }

    pub fn log_prob(&self, first: u32, second: u32) -> Option<f64> {
        match &self.store {
            Store::Tsv(log_probs) => log_probs.get(&(first, second)).map(|&p| f64::from(p)),
            Store::Mapped(mapped) => mapped.log_prob(first, second),
        }
    }

    pub(crate) fn sorted(&self) -> Vec<((u32, u32), f32)> {
        let mut out: Vec<((u32, u32), f32)> = match &self.store {
            Store::Tsv(log_probs) => log_probs.iter().map(|(&k, &v)| (k, v)).collect(),
            Store::Mapped(_) => Vec::new(),
        };
        out.sort_by_key(|&(key, _)| key);
        out
    }

    pub fn len(&self) -> usize {
        match &self.store {
            Store::Tsv(log_probs) => log_probs.len(),
            Store::Mapped(mapped) => mapped.len(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dict() -> Dictionary {
        Dictionary::parse("bal\tဘယ်\t20\nhmar\tမှာ\t30\nmar\tမာ\t5\n").unwrap()
    }

    #[test]
    fn parses_pairs_of_known_words() {
        let dict = dict();
        let pairs = Pairs::parse(
            "# comment\nဘယ်\tမှာ\t7\nဘယ်\tမှာ\t1\r\nဘယ်\tကို\t4\nမာ\tမှာ\t9\n\n",
            &dict,
        )
        .unwrap();
        let bal = dict.id("ဘယ်").unwrap();
        let hmar = dict.id("မှာ").unwrap();
        let mar = dict.id("မာ").unwrap();
        let p = pairs.log_prob(bal, hmar).unwrap();
        assert!((p - (8.0f64 / 20.0).ln()).abs() < 1e-6);
        assert_eq!(pairs.log_prob(mar, hmar), Some(0.0));
        assert_eq!(pairs.log_prob(hmar, bal), None);
        assert_eq!(pairs.len(), 2);
    }

    #[test]
    fn ends_compare_a_word_with_the_average() {
        let dict = dict();
        let id = |word| dict.id(word).unwrap();
        let none = Pairs::parse("", &dict).unwrap();
        assert!(!none.has_ends());
        assert_eq!(none.end_log_ratio(id("မှာ"), &dict), 0.0);
        let pairs = none
            .with_ends("# comment\nမှာ\t20\nကို\t9\nဘယ်\t1\n", &dict)
            .unwrap();
        assert_eq!(pairs.ends(id("မှာ")), 20);
        assert_eq!(pairs.ends(id("မာ")), 0);
        assert!(pairs.end_log_ratio(id("မှာ"), &dict) > 0.0);
        assert!(pairs.end_log_ratio(id("ဘယ်"), &dict) < 0.0);
        let bad = |text| Pairs::parse("", &dict).unwrap().with_ends(text, &dict);
        assert_eq!(bad("မှာ\n").unwrap_err().0, 1);
        assert_eq!(bad("မှာ\t1\nမှာ\tx\n").unwrap_err().0, 2);
    }

    #[test]
    fn reports_bad_lines() {
        let dict = dict();
        assert_eq!(Pairs::parse("ဘယ်\tမှာ\n", &dict).unwrap_err().0, 1);
        assert_eq!(
            Pairs::parse("ဘယ်\tမှာ\t1\nဘယ်\tမှာ\tx\n", &dict).unwrap_err().0,
            2
        );
        assert_eq!(Pairs::parse("ဘယ်\tမှာ\t0\n", &dict).unwrap_err().0, 1);
    }
}
