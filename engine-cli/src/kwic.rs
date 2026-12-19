use std::path::{Path, PathBuf};

pub struct Corpus {
    text: String,
}

impl Corpus {
    pub fn load(files: &[PathBuf]) -> Result<Corpus, String> {
        if files.is_empty() {
            return Err(
                "no corpus files: download myWord's bigram-phrase parts (see tools/README.md) \
                 or pass --corpus FILE"
                    .to_string(),
            );
        }
        let mut bytes = Vec::new();
        for file in files {
            let mut part = std::fs::read(file).map_err(|e| format!("{}: {e}", file.display()))?;
            bytes.append(&mut part);
        }
        let text = match String::from_utf8(bytes) {
            Ok(text) => text,
            Err(e) => String::from_utf8_lossy(e.as_bytes()).into_owned(),
        };
        Ok(Corpus::from_text(&text))
    }

    pub fn from_text(text: &str) -> Corpus {
        Corpus {
            text: normalize(text),
        }
    }

    pub fn search(&self, word: &str, limit: usize) -> Vec<String> {
        let word = normalize(word.trim());
        if word.is_empty() {
            return Vec::new();
        }
        let mut hits: Vec<(u64, String)> = Vec::new();
        for line in self.text.lines() {
            if !line.contains(word.as_str()) {
                continue;
            }
            let Some((phrases, count)) = parse_line(line) else {
                continue;
            };
            if phrases.iter().any(|p| p.split('_').any(|w| w == word)) {
                hits.push((count, render(&phrases, &word)));
            }
        }
        hits.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
        hits.into_iter()
            .take(limit)
            .map(|(count, text)| format!("{count:>7}  {text}"))
            .collect()
    }
}

pub fn default_files(dir: &Path) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.starts_with("bigram-phrase.txt"))
        })
        .collect();
    files.sort();
    files
}

fn normalize(text: &str) -> String {
    text.replace('\u{200B}', "")
        .replace("\u{103A}\u{1037}", "\u{1037}\u{103A}")
}

fn parse_line(line: &str) -> Option<(Vec<&str>, u64)> {
    let (body, count) = line.rsplit_once('\t')?;
    let count = count.trim().parse().ok()?;
    let phrases = match body.strip_prefix("('").and_then(|b| b.strip_suffix("')")) {
        Some(pair) => pair.split("', '").collect(),
        None => vec![body],
    };
    Some((phrases, count))
}

fn render(phrases: &[&str], word: &str) -> String {
    phrases
        .iter()
        .map(|phrase| {
            phrase
                .split('_')
                .map(|w| {
                    if w == word {
                        format!("[{w}]")
                    } else {
                        w.to_string()
                    }
                })
                .collect::<Vec<_>>()
                .join(" ")
        })
        .collect::<Vec<_>>()
        .join(" | ")
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "\
('ဂါရက်သ်_ဘေလ်', 'က')\t30
('ဘေလ်', 'ဂိုး')\t50
('ဘေလ်ဂျီယံ', 'အသင်း')\t90
ဘေလ်_ပြော\t10
('ဘေလ်', 'x')\tmany
('ကြည\u{103A}\u{1037}', 'ပါ')\t5
";

    #[test]
    fn finds_whole_words_most_frequent_first() {
        let corpus = Corpus::from_text(SAMPLE);
        assert_eq!(
            corpus.search("ဘေလ်", 5),
            [
                "     50  [ဘေလ်] | ဂိုး",
                "     30  ဂါရက်သ် [ဘေလ်] | က",
                "     10  [ဘေလ်] ပြော",
            ]
        );
        assert_eq!(corpus.search("ဘေလ်", 1).len(), 1);
        assert!(corpus.search("မရှိ", 5).is_empty());
        assert!(corpus.search(" ", 5).is_empty());
    }

    #[test]
    fn matches_asat_and_dot_below_in_either_order() {
        let corpus = Corpus::from_text(SAMPLE);
        assert_eq!(corpus.search("ကြည့်", 5), ["      5  [ကြည့်] | ပါ"]);
    }

    #[test]
    fn missing_files_are_reported() {
        assert!(Corpus::load(&[]).is_err());
        assert!(Corpus::load(&[PathBuf::from("no-such-file.txt")]).is_err());
    }
}
