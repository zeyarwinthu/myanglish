use std::collections::HashMap;
use std::path::Path;

use crate::error::{EngineError, read_file};

pub const SYLLABLES_FILE: &str = "syllables.tsv";

#[derive(Debug, Default)]
pub struct Syllables {
    counts: HashMap<String, [u64; 2]>,
    max: [u64; 2],
}

impl Syllables {
    pub fn load(path: &Path) -> Result<Syllables, EngineError> {
        let text = read_file(path)?;
        Syllables::parse(&text).map_err(|(line, message)| EngineError::Dictionary {
            path: path.to_path_buf(),
            line,
            message,
        })
    }

    pub fn parse(text: &str) -> Result<Syllables, (usize, String)> {
        let mut syllables = Syllables::default();
        for (index, line) in text.lines().enumerate() {
            let line_no = index + 1;
            if line.trim().is_empty() || line.starts_with('#') {
                continue;
            }
            let fields: Vec<&str> = line.split('\t').collect();
            let [key, initial, later] = fields.as_slice() else {
                return Err((line_no, "expected key<TAB>initial<TAB>later".to_string()));
            };
            if key.is_empty() || !key.chars().all(|c| c.is_ascii_lowercase()) {
                return Err((line_no, format!("key {key:?} must be lowercase a-z")));
            }
            let mut add = [0u64; 2];
            for (slot, count) in add.iter_mut().zip([initial, later]) {
                *slot = count
                    .trim()
                    .parse()
                    .map_err(|_| (line_no, format!("count {count:?} is not a whole number")))?;
            }
            let counts = syllables.counts.entry(key.to_string()).or_insert([0, 0]);
            for ((count, max), add) in counts.iter_mut().zip(syllables.max.iter_mut()).zip(add) {
                *count = count.saturating_add(add);
                *max = (*max).max(*count);
            }
        }
        Ok(syllables)
    }

    pub fn count(&self, key: &str, initial: bool) -> u64 {
        let column = usize::from(!initial);
        self.counts
            .get(key)
            .and_then(|counts| counts.get(column))
            .copied()
            .unwrap_or(0)
    }

    pub fn log_share(&self, key: &str, initial: bool) -> f64 {
        let max = self.max.get(usize::from(!initial)).copied().unwrap_or(0);
        ((self.count(key, initial) as f64 + 1.0) / (max as f64 + 1.0)).ln()
    }

    pub fn len(&self) -> usize {
        self.counts.len()
    }

    pub fn is_empty(&self) -> bool {
        self.counts.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_counts_and_scores_shares() {
        let s = Syllables::parse("# comment\nmin\t9\t1\nga\t0\t4\nmin\t2\t0\na\t50\t0\n").unwrap();
        assert_eq!(s.count("min", true), 11);
        assert_eq!(s.count("min", false), 1);
        assert_eq!(s.count("nga", true), 0);
        assert!((s.log_share("a", true) - 0.0).abs() < 1e-9);
        assert!((s.log_share("ga", false) - 0.0).abs() < 1e-9);
        assert!(s.log_share("a", false) < s.log_share("min", false));
        assert!(s.log_share("nga", false) < s.log_share("min", false));
        assert_eq!(Syllables::default().log_share("min", true), 0.0);
    }

    #[test]
    fn reports_bad_lines() {
        assert_eq!(Syllables::parse("min\t1\n").unwrap_err().0, 1);
        assert_eq!(Syllables::parse("min\t1\t1\nMin\t2\t0\n").unwrap_err().0, 2);
        assert_eq!(Syllables::parse("min\tmany\t1\n").unwrap_err().0, 1);
    }
}
