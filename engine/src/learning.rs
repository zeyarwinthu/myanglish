use std::collections::{BTreeMap, HashMap};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::ops::Bound;
use std::path::{Path, PathBuf};

use crate::error::EngineError;

pub const USER_HEADER: &str = "# myanglish user 2";
const USER_HEADER_V1: &str = "# myanglish user 1";
const USER_HEADER_PREFIX: &str = "# myanglish user ";
const MAX_LEARNED: usize = 10_000;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    Pick {
        word: String,
        count: u32,
    },
    Pair {
        first: String,
        second: String,
        count: u32,
    },
    Forget {
        word: String,
    },
    Word {
        key: String,
        text: String,
        count: u32,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct NewWord {
    pub(crate) key: String,
    pub(crate) text: String,
}

#[derive(Clone, Copy, Debug)]
struct Learned {
    count: u32,
    used: u64,
}

type LearnedId = (String, String);

impl Event {
    fn line(&self) -> String {
        match self {
            Event::Pick { word, count } => format!("pick\t{word}\t{count}\n"),
            Event::Pair {
                first,
                second,
                count,
            } => format!("pair\t{first}\t{second}\t{count}\n"),
            Event::Forget { word } => format!("forget\t{word}\n"),
            Event::Word { key, text, count } => format!("word\t{key}\t{text}\t{count}\n"),
        }
    }

    fn parse(line: &str) -> Option<Event> {
        let fields: Vec<&str> = line.split('\t').collect();
        let word = |s: &str| is_storable(s).then(|| s.to_string());
        let letters = |s: &str| is_letters(s).then(|| s.to_string());
        let count = |s: &str| s.parse::<u32>().ok().filter(|&c| c > 0);
        match fields.as_slice() {
            ["word", k, w, c] => Some(Event::Word {
                key: letters(k)?,
                text: word(w)?,
                count: count(c)?,
            }),
            ["pick", w, c] => Some(Event::Pick {
                word: word(w)?,
                count: count(c)?,
            }),
            ["pair", a, b, c] => Some(Event::Pair {
                first: word(a)?,
                second: word(b)?,
                count: count(c)?,
            }),
            ["forget", w] => Some(Event::Forget { word: word(w)? }),
            _ => None,
        }
    }
}

#[derive(Debug, Default)]
pub struct UserModel {
    picks: HashMap<String, u32>,
    pairs: HashMap<String, HashMap<String, u32>>,
    learned: HashMap<LearnedId, Learned>,
    by_key: BTreeMap<String, Vec<String>>,
    by_use: BTreeMap<u64, LearnedId>,
    clock: u64,
}

impl UserModel {
    pub fn new() -> UserModel {
        UserModel::default()
    }

    pub fn apply(&mut self, event: &Event) {
        match event {
            Event::Pick { word, count } => {
                let slot = self.picks.entry(word.clone()).or_insert(0);
                *slot = slot.saturating_add(*count);
            }
            Event::Pair {
                first,
                second,
                count,
            } => {
                let slot = self
                    .pairs
                    .entry(first.clone())
                    .or_default()
                    .entry(second.clone())
                    .or_insert(0);
                *slot = slot.saturating_add(*count);
            }
            Event::Forget { word } => {
                self.picks.remove(word);
                self.pairs.remove(word);
                self.pairs.retain(|_, seconds| {
                    seconds.remove(word);
                    !seconds.is_empty()
                });
                let gone: Vec<LearnedId> = self
                    .learned
                    .keys()
                    .filter(|(_, text)| text == word)
                    .cloned()
                    .collect();
                for id in gone {
                    self.remove_learned(&id);
                }
            }
            Event::Word { key, text, count } => {
                self.clock = self.clock.saturating_add(1);
                let used = self.clock;
                let id = (key.clone(), text.clone());
                match self.learned.get_mut(&id) {
                    Some(old) => {
                        self.by_use.remove(&old.used);
                        old.count = old.count.saturating_add(*count);
                        old.used = used;
                    }
                    None => {
                        self.learned.insert(
                            id.clone(),
                            Learned {
                                count: *count,
                                used,
                            },
                        );
                        self.by_key
                            .entry(key.clone())
                            .or_default()
                            .push(text.clone());
                    }
                }
                self.by_use.insert(used, id);
                while self.learned.len() > MAX_LEARNED {
                    let Some((_, oldest)) = self.by_use.pop_first() else {
                        break;
                    };
                    self.remove_learned(&oldest);
                }
            }
        }
    }

    fn remove_learned(&mut self, id: &LearnedId) {
        let Some(old) = self.learned.remove(id) else {
            return;
        };
        self.by_use.remove(&old.used);
        let (key, text) = id;
        if let Some(texts) = self.by_key.get_mut(key) {
            texts.retain(|other| other != text);
            if texts.is_empty() {
                self.by_key.remove(key);
            }
        }
    }

    pub(crate) fn learn(&mut self, words: &[NewWord]) -> Vec<Event> {
        let events: Vec<Event> = words
            .iter()
            .filter(|w| is_letters(&w.key) && is_storable(&w.text))
            .map(|w| Event::Word {
                key: w.key.clone(),
                text: w.text.clone(),
                count: 1,
            })
            .collect();
        for event in &events {
            self.apply(event);
        }
        events
    }

    pub(crate) fn has_learned(&self) -> bool {
        !self.learned.is_empty()
    }

    pub(crate) fn has_learned_prefix(&self, prefix: &str) -> bool {
        self.by_key
            .range::<str, _>((Bound::Included(prefix), Bound::Unbounded))
            .next()
            .is_some_and(|(key, _)| key.starts_with(prefix))
    }

    pub(crate) fn learned(&self, key: &str) -> Vec<(&str, u32)> {
        let mut found: Vec<(&str, Learned)> = self
            .by_key
            .get(key)
            .into_iter()
            .flatten()
            .filter_map(|text| {
                self.learned
                    .get(&(key.to_string(), text.clone()))
                    .map(|l| (text.as_str(), *l))
            })
            .collect();
        found.sort_by(|a, b| b.1.count.cmp(&a.1.count).then(b.1.used.cmp(&a.1.used)));
        found.into_iter().map(|(text, l)| (text, l.count)).collect()
    }

    pub fn record(&mut self, words: &[String], pairs: &[(String, String)]) -> Vec<Event> {
        let picks = words
            .iter()
            .filter(|w| is_storable(w))
            .map(|word| Event::Pick {
                word: word.clone(),
                count: 1,
            });
        let pairs = pairs
            .iter()
            .filter(|(a, b)| is_storable(a) && is_storable(b))
            .map(|(first, second)| Event::Pair {
                first: first.clone(),
                second: second.clone(),
                count: 1,
            });
        let events: Vec<Event> = picks.chain(pairs).collect();
        for event in &events {
            self.apply(event);
        }
        events
    }

    pub fn forget(&mut self, word: &str) -> Option<Event> {
        let event = Event::Forget {
            word: word.to_string(),
        };
        if !is_storable(word) {
            return None;
        }
        self.apply(&event);
        Some(event)
    }

    pub fn picks(&self, word: &str) -> u32 {
        self.picks.get(word).copied().unwrap_or(0)
    }

    pub fn pair_picks(&self, first: &str, second: &str) -> u32 {
        self.pairs
            .get(first)
            .and_then(|seconds| seconds.get(second))
            .copied()
            .unwrap_or(0)
    }

    pub fn has_pairs(&self) -> bool {
        !self.pairs.is_empty()
    }

    pub fn boost(&self, word: &str) -> f64 {
        f64::from(self.picks(word)).ln_1p()
    }

    pub fn pair_boost(&self, first: &str, second: &str) -> f64 {
        f64::from(self.pair_picks(first, second)).ln_1p()
    }

    fn snapshot(&self) -> Vec<Event> {
        let mut picks: Vec<Event> = self
            .picks
            .iter()
            .map(|(word, &count)| Event::Pick {
                word: word.clone(),
                count,
            })
            .collect();
        let mut pairs: Vec<Event> = self
            .pairs
            .iter()
            .flat_map(|(first, seconds)| {
                seconds.iter().map(|(second, &count)| Event::Pair {
                    first: first.clone(),
                    second: second.clone(),
                    count,
                })
            })
            .collect();
        picks.sort_by_key(Event::line);
        pairs.sort_by_key(Event::line);
        picks.extend(pairs);
        picks.extend(self.by_use.values().filter_map(|id| {
            self.learned.get(id).map(|l| Event::Word {
                key: id.0.clone(),
                text: id.1.clone(),
                count: l.count,
            })
        }));
        picks
    }
}

#[derive(Debug)]
pub struct UserLog {
    path: PathBuf,
    writable: bool,
    rewrite: bool,
}

impl UserLog {
    pub fn open(path: PathBuf) -> (UserLog, UserModel, Option<EngineError>) {
        let mut model = UserModel::new();
        let mut log = UserLog {
            path,
            writable: true,
            rewrite: false,
        };
        let text = match fs::read(&log.path) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                log.rewrite = true;
                return (log, model, None);
            }
            Err(source) => {
                log.writable = false;
                let path = log.path.clone();
                return (log, model, Some(EngineError::Io { path, source }));
            }
        };
        if text.is_empty() {
            log.rewrite = true;
            return (log, model, None);
        }
        let complete = text.ends_with(b"\n");
        let text = String::from_utf8_lossy(&text);
        let mut lines = text.lines();
        let header = lines.next().unwrap_or_default();
        let upgrade = header == USER_HEADER_V1;
        if header != USER_HEADER && !upgrade {
            log.writable = false;
            let message = if header.starts_with(USER_HEADER_PREFIX) {
                format!(
                    "{header:?} is a user file version this engine cannot read; it is left unchanged"
                )
            } else {
                "not a Myanglish user file; it is left unchanged".to_string()
            };
            let error = log.error(&message);
            return (log, model, Some(error));
        }
        let lines: Vec<&str> = lines.collect();
        let whole = if complete {
            lines.as_slice()
        } else {
            lines.split_last().map_or(&[][..], |(_, rest)| rest)
        };
        let mut bad = 0;
        for line in whole {
            match Event::parse(line) {
                Some(event) => model.apply(&event),
                None => bad += 1,
            }
        }
        log.rewrite = upgrade || !complete || bad > 0 || whole.len() != model.snapshot().len();
        let error = (bad > 0).then(|| log.error(&format!("{bad} unreadable lines were skipped")));
        if log.rewrite
            && let Err(e) = log.write_all(&model)
        {
            return (log, model, Some(e));
        }
        (log, model, error)
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn save(&mut self, model: &UserModel, events: &[Event]) -> Result<(), EngineError> {
        if !self.writable || events.is_empty() {
            return Ok(());
        }
        if self.rewrite {
            return self.write_all(model);
        }
        let text: String = events.iter().map(Event::line).collect();
        let appended = OpenOptions::new()
            .append(true)
            .open(&self.path)
            .and_then(|mut file| file.write_all(text.as_bytes()));
        match appended {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == io::ErrorKind::NotFound => self.write_all(model),
            Err(source) => {
                self.rewrite = true;
                Err(EngineError::Io {
                    path: self.path.clone(),
                    source,
                })
            }
        }
    }

    fn write_all(&mut self, model: &UserModel) -> Result<(), EngineError> {
        let name = self
            .path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .ok_or_else(|| self.error("needs a file name"))?;
        let tmp = self.path.with_file_name(format!("{name}.tmp"));
        let mut text = format!("{USER_HEADER}\n");
        text.extend(model.snapshot().iter().map(Event::line));
        let io_error = |path: &Path| {
            let path = path.to_path_buf();
            move |source| EngineError::Io { path, source }
        };
        if let Some(parent) = self.path.parent().filter(|p| !p.as_os_str().is_empty()) {
            fs::create_dir_all(parent).map_err(io_error(parent))?;
        }
        let written = File::create(&tmp)
            .and_then(|mut file| {
                file.write_all(text.as_bytes())?;
                file.sync_all()
            })
            .map_err(io_error(&tmp))
            .and_then(|()| fs::rename(&tmp, &self.path).map_err(io_error(&self.path)));
        match written {
            Ok(()) => {
                self.rewrite = false;
                Ok(())
            }
            Err(e) => {
                let _ = fs::remove_file(&tmp);
                self.rewrite = true;
                Err(e)
            }
        }
    }

    fn error(&self, message: &str) -> EngineError {
        EngineError::DataFile {
            path: self.path.clone(),
            message: message.to_string(),
        }
    }
}

fn is_storable(word: &str) -> bool {
    !word.is_empty() && !word.chars().any(char::is_control)
}

fn is_letters(key: &str) -> bool {
    !key.is_empty() && key.chars().all(|c| c.is_ascii_lowercase())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../target/test-learning")
            .join(name);
        let _ = fs::remove_dir_all(&dir);
        dir.join("user.tsv")
    }

    fn pairs(list: &[(&str, &str)]) -> Vec<(String, String)> {
        list.iter()
            .map(|(a, b)| (a.to_string(), b.to_string()))
            .collect()
    }

    #[test]
    fn records_and_forgets_picks() {
        let mut user = UserModel::new();
        assert_eq!(user.boost("စာ"), 0.0);
        user.record(&["စာ".to_string(), "စာ".to_string()], &[]);
        assert_eq!(user.picks("စာ"), 2);
        assert!(user.boost("စာ") > 1.0);
        user.forget("စာ");
        assert_eq!(user.picks("စာ"), 0);
    }

    #[test]
    fn forgetting_a_word_drops_its_pairs() {
        let mut user = UserModel::new();
        user.record(&[], &pairs(&[("ဒီ", "နေ့"), ("နေ့", "ပါ"), ("ဒီ", "စာ")]));
        assert_eq!(user.pair_picks("ဒီ", "နေ့"), 1);
        user.forget("နေ့");
        assert_eq!(user.pair_picks("ဒီ", "နေ့"), 0);
        assert_eq!(user.pair_picks("နေ့", "ပါ"), 0);
        assert_eq!(user.pair_picks("ဒီ", "စာ"), 1);
        user.forget("ဒီ");
        assert!(!user.has_pairs());
    }

    #[test]
    fn picks_survive_a_restart() {
        let path = temp("restart");
        let (mut log, mut user, error) = UserLog::open(path.clone());
        assert!(error.is_none());
        assert!(!path.exists());
        let events = user.record(&["စာ".to_string()], &pairs(&[("ဒီ", "စာ")]));
        log.save(&user, &events).unwrap();
        let events = user.record(&["စာ".to_string(), "လာ".to_string()], &[]);
        log.save(&user, &events).unwrap();
        let event = user.forget("လာ").unwrap();
        log.save(&user, &[event]).unwrap();
        let text = fs::read_to_string(&path).unwrap();
        assert!(text.starts_with(USER_HEADER));
        assert_eq!(text.lines().count(), 6);

        let (_, user, error) = UserLog::open(path.clone());
        assert!(error.is_none());
        assert_eq!(user.picks("စာ"), 2);
        assert_eq!(user.picks("လာ"), 0);
        assert_eq!(user.pair_picks("ဒီ", "စာ"), 1);
        let text = fs::read_to_string(&path).unwrap();
        assert_eq!(
            text,
            format!("{USER_HEADER}\npick\tစာ\t2\npair\tဒီ\tစာ\t1\n"),
            "compacted at startup"
        );
        assert!(!path.with_file_name("user.tsv.tmp").exists());
    }

    #[test]
    fn a_torn_last_line_is_ignored() {
        let path = temp("torn");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(
            &path,
            format!("{USER_HEADER}\npick\tစာ\t3\npick\tလာ\t12\npick\tလာ\t9"),
        )
        .unwrap();
        let (_, user, error) = UserLog::open(path.clone());
        assert!(error.is_none());
        assert_eq!(user.picks("စာ"), 3);
        assert_eq!(user.picks("လာ"), 12);
        let text = fs::read_to_string(&path).unwrap();
        assert!(text.ends_with('\n') && !text.contains("\t9"), "{text}");
    }

    #[test]
    fn bad_lines_are_skipped_and_reported() {
        let path = temp("bad");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(
            &path,
            format!("{USER_HEADER}\npick\tစာ\tmany\njunk\npick\tလာ\t2\n"),
        )
        .unwrap();
        let (_, user, error) = UserLog::open(path.clone());
        assert!(error.unwrap().to_string().contains("2 unreadable lines"));
        assert_eq!(user.picks("လာ"), 2);
    }

    #[test]
    fn other_files_and_versions_are_left_unchanged() {
        for (name, text) in [
            ("newer", "# myanglish user 3\npick\tစာ\t1\nfuture\tline\n"),
            ("other", "these are my notes\n"),
        ] {
            let path = temp(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, text).unwrap();
            let (mut log, mut user, error) = UserLog::open(path.clone());
            assert!(error.unwrap().to_string().contains("left unchanged"));
            let events = user.record(&["လာ".to_string()], &[]);
            log.save(&user, &events).unwrap();
            assert_eq!(fs::read_to_string(&path).unwrap(), text);
        }
    }

    fn new_word(key: &str, text: &str) -> NewWord {
        NewWord {
            key: key.to_string(),
            text: text.to_string(),
        }
    }

    #[test]
    fn a_version_1_file_is_read_and_upgraded() {
        let path = temp("upgrade");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, "# myanglish user 1\npick\tစာ\t2\n").unwrap();
        let (_, user, error) = UserLog::open(path.clone());
        assert!(error.is_none());
        assert_eq!(user.picks("စာ"), 2);
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            format!("{USER_HEADER}\npick\tစာ\t2\n")
        );
    }

    #[test]
    fn learned_words_are_found_by_key_and_forgotten() {
        let path = temp("learned");
        let (mut log, mut user, _) = UserLog::open(path.clone());
        let events = user.learn(&[
            new_word("kyawkyaw", "ကျော်ကျော်"),
            new_word("kyawkyaw", "ကျောကျော"),
        ]);
        log.save(&user, &events).unwrap();
        let events = user.learn(&[new_word("kyawkyaw", "ကျောကျော")]);
        log.save(&user, &events).unwrap();
        assert_eq!(user.learned("kyawkyaw"), [("ကျောကျော", 2), ("ကျော်ကျော်", 1)]);
        assert!(user.has_learned_prefix("kya"));
        assert!(!user.has_learned_prefix("ki"));
        assert!(user.learned("kya").is_empty());

        let (mut log, mut user, error) = UserLog::open(path.clone());
        assert!(error.is_none());
        assert_eq!(user.learned("kyawkyaw"), [("ကျောကျော", 2), ("ကျော်ကျော်", 1)]);
        let event = user.forget("ကျောကျော").unwrap();
        log.save(&user, &[event]).unwrap();
        assert_eq!(user.learned("kyawkyaw"), [("ကျော်ကျော်", 1)]);

        let (_, user, _) = UserLog::open(path.clone());
        assert_eq!(user.learned("kyawkyaw"), [("ကျော်ကျော်", 1)]);
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            format!("{USER_HEADER}\nword\tkyawkyaw\tကျော်ကျော်\t1\n")
        );
    }

    #[test]
    fn learned_words_are_capped_and_the_least_recently_used_go_first() {
        let path = temp("cap");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let mut text = format!("{USER_HEADER}\n");
        for i in 0..MAX_LEARNED + 3 {
            text.push_str(&format!("word\tk{}\tစ{i}\t1\n", letters_for(i)));
        }
        text.push_str(&format!("word\tk{}\tစ3\t1\n", letters_for(3)));
        fs::write(&path, text).unwrap();
        let (mut log, mut user, error) = UserLog::open(path.clone());
        assert!(error.is_none());
        assert_eq!(user.learned.len(), MAX_LEARNED);
        let learned = |user: &UserModel, i: usize| {
            user.learned(&format!("k{}", letters_for(i)))
                .into_iter()
                .map(|(text, count)| (text.to_string(), count))
                .collect::<Vec<_>>()
        };
        for gone in [0, 1, 2] {
            assert!(learned(&user, gone).is_empty());
        }
        assert_eq!(learned(&user, 3), [("စ3".to_string(), 2)]);
        assert_eq!(learned(&user, 4), [("စ4".to_string(), 1)]);
        let saved = fs::read_to_string(&path).unwrap();
        assert_eq!(
            saved.lines().count(),
            MAX_LEARNED + 1,
            "compacted to the cap"
        );
        assert!(saved.ends_with(&format!("word\tk{}\tစ3\t2\n", letters_for(3))));

        let events = user.learn(&[new_word("knew", "စသစ်")]);
        log.save(&user, &events).unwrap();
        assert_eq!(user.learned.len(), MAX_LEARNED);
        assert!(learned(&user, 4).is_empty(), "least recently used");
        assert_eq!(learned(&user, 3), [("စ3".to_string(), 2)]);
        assert_eq!(user.learned("knew"), [("စသစ်", 1)]);
    }

    fn letters_for(mut n: usize) -> String {
        let mut out = String::new();
        loop {
            out.push(char::from(b'a' + (n % 26) as u8));
            n /= 26;
            if n == 0 {
                return out;
            }
        }
    }

    #[test]
    fn learned_words_need_letters_and_text() {
        let mut user = UserModel::new();
        let events = user.learn(&[
            new_word("", "စ"),
            new_word("Kyawkyaw", "ကျော်"),
            new_word("kyaw kyaw", "ကျော်"),
            new_word("kyawkyaw", ""),
            new_word("kyawkyaw", "ကျော်\tကျော်"),
        ]);
        assert!(events.is_empty());
        assert!(!user.has_learned());
    }

    #[test]
    fn words_that_cannot_be_stored_are_not_recorded() {
        let mut user = UserModel::new();
        let events = user.record(
            &["a\tb".to_string(), String::new()],
            &pairs(&[("x\ny", "z")]),
        );
        assert!(events.is_empty());
        assert!(user.forget("a\nb").is_none());
    }
}
