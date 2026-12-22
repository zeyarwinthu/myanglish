use std::collections::HashSet;
use std::path::PathBuf;

use crate::binary;
use crate::convert::{Candidate, Converter};
use crate::dict::Dictionary;
use crate::error::EngineError;
use crate::learning::{Event, UserLog, UserModel};
use crate::myanmar::{is_myanmar_letter, to_myanmar_digits};
use crate::pairs::{PAIRS_FILE, Pairs};
use crate::rules::Variants;
use crate::spec::{Aliases, EnglishKeys, KeepLatin, Spec, SpokenKeys};
use crate::syllables::{SYLLABLES_FILE, Syllables};

const MYANMAR_COMMA: char = '\u{104A}';
const MYANMAR_FULL_STOP: char = '\u{104B}';

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EngineConfig {
    pub dict_path: PathBuf,
    pub spec_dir: PathBuf,
    pub user_path: PathBuf,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Settings {
    pub myanmar_punctuation: bool,
    pub always_myanmar_digits: bool,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings {
            myanmar_punctuation: true,
            always_myanmar_digits: false,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct State {
    pub preedit: String,
    pub candidates: Vec<String>,
    pub consumed: Vec<usize>,
    pub selected: usize,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct KeyResult {
    pub commit: Option<String>,
    pub state: State,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Commit {
    pub text: String,
    pub state: State,
}

#[derive(Debug)]
pub struct Engine {
    converter: Converter,
    user: UserModel,
    log: UserLog,
    user_error: Option<EngineError>,
    preedit: String,
    candidates: Vec<Candidate>,
    selected: usize,
    settings: Settings,
    last_committed: Option<char>,
    last_word: Option<String>,
}

impl Engine {
    pub fn new(config: EngineConfig) -> Result<Engine, EngineError> {
        let converter = if config.dict_path.is_dir() {
            let loaded = binary::open(&config.dict_path)?;
            Converter::new(
                loaded.dict,
                loaded.pairs,
                loaded.syllables,
                loaded.spec,
                loaded.variants,
            )
            .with_aliases(loaded.aliases)
            .with_spoken_keys(loaded.spoken)
            .with_latin(loaded.english, loaded.keep_latin)
        } else {
            Engine::load_tsv(&config)?
        };
        let (log, user, user_error) = UserLog::open(config.user_path);
        Ok(Engine {
            converter,
            user,
            log,
            user_error,
            preedit: String::new(),
            candidates: Vec::new(),
            selected: 0,
            settings: Settings::default(),
            last_committed: None,
            last_word: None,
        })
    }

    fn load_tsv(config: &EngineConfig) -> Result<Converter, EngineError> {
        let dict = Dictionary::load(&config.dict_path)?;
        let beside = |name: &str| {
            let path = config
                .dict_path
                .parent()
                .map_or_else(|| PathBuf::from(name), |dir| dir.join(name));
            path.is_file().then_some(path)
        };
        let pairs = match beside(PAIRS_FILE) {
            Some(path) => Pairs::load(&path, &dict)?,
            None => Pairs::default(),
        };
        let syllables = match beside(SYLLABLES_FILE) {
            Some(path) => Syllables::load(&path)?,
            None => Syllables::default(),
        };
        let spec = Spec::load(&config.spec_dir)?;
        let variants = Variants::load(&config.spec_dir, &spec)?;
        let aliases = Aliases::load(&config.spec_dir)?;
        let spoken = SpokenKeys::load(&config.spec_dir)?;
        let english = EnglishKeys::load(&config.spec_dir)?;
        let keep_latin = KeepLatin::load(&config.spec_dir, &english);
        Ok(Converter::new(dict, pairs, syllables, spec, variants)
            .with_aliases(aliases)
            .with_spoken_keys(spoken)
            .with_latin(english, keep_latin))
    }

    pub fn key(&mut self, ch: char) -> KeyResult {
        if self.settings.myanmar_punctuation && matches!(ch, '.' | ',') {
            let mut text = self.commit_all();
            text.push(punctuation(ch, text.chars().last().or(self.last_committed)));
            self.last_committed = text.chars().last();
            self.last_word = None;
            return KeyResult {
                commit: Some(text),
                state: self.state(),
            };
        }
        self.preedit.push(ch);
        self.refresh();
        KeyResult {
            commit: None,
            state: self.state(),
        }
    }

    pub fn backspace(&mut self) -> State {
        self.preedit.pop();
        self.refresh();
        self.state()
    }

    pub fn move_selection(&mut self, delta: i32) -> State {
        if let Some(last) = self.candidates.len().checked_sub(1) {
            let current = i64::try_from(self.selected).unwrap_or(i64::MAX);
            let last = i64::try_from(last).unwrap_or(i64::MAX);
            let target = current.saturating_add(i64::from(delta)).clamp(0, last);
            self.selected = usize::try_from(target).unwrap_or(0);
        }
        self.state()
    }

    pub fn commit(&mut self, index: usize) -> Commit {
        let Some(candidate) = self.candidates.get(index).cloned() else {
            return Commit {
                text: String::new(),
                state: self.state(),
            };
        };
        let mut events = self.user.record(&candidate.words, &candidate.pairs);
        events.extend(self.user.learn(&candidate.learn));
        self.save(&events);
        self.preedit = self.preedit.chars().skip(candidate.consumed).collect();
        if let Some(last) = candidate.text.chars().last() {
            self.last_committed = Some(last);
        }
        self.last_word = candidate.last_word;
        self.refresh();
        Commit {
            text: candidate.text,
            state: self.state(),
        }
    }

    pub fn commit_raw(&mut self) -> String {
        let text = std::mem::take(&mut self.preedit);
        if let Some(last) = text.chars().last() {
            self.last_committed = Some(last);
        }
        self.last_word = None;
        self.refresh();
        text
    }

    pub fn reset(&mut self) {
        self.preedit.clear();
        self.candidates.clear();
        self.selected = 0;
        self.last_committed = None;
        self.last_word = None;
    }

    pub fn settings(&self) -> Settings {
        self.settings
    }

    pub fn set_settings(&mut self, settings: Settings) -> State {
        self.settings = settings;
        self.refresh();
        self.state()
    }

    pub fn forget(&mut self, word: &str) {
        if let Some(event) = self.user.forget(word) {
            self.save(&[event]);
        }
        self.refresh();
    }

    pub fn user_error(&self) -> Option<&EngineError> {
        self.user_error.as_ref()
    }

    pub fn state(&self) -> State {
        State {
            preedit: self.preedit.clone(),
            candidates: self.candidates.iter().map(|c| c.text.clone()).collect(),
            consumed: self.candidates.iter().map(|c| c.consumed).collect(),
            selected: self.selected,
        }
    }

    pub fn dictionary_len(&self) -> usize {
        self.converter.dictionary().len()
    }

    pub fn pairs_len(&self) -> usize {
        self.converter.pairs().len()
    }

    fn save(&mut self, events: &[Event]) {
        if let Err(e) = self.log.save(&self.user, events) {
            self.user_error = Some(e);
        }
    }

    fn commit_all(&mut self) -> String {
        let mut text = self.commit(self.selected).text;
        while !self.preedit.is_empty() {
            let before = self.preedit.len();
            let next = self.commit(0).text;
            if self.preedit.len() == before {
                text.push_str(&self.commit_raw());
                break;
            }
            text.push_str(&next);
        }
        text
    }

    fn refresh(&mut self) {
        let mut candidates =
            self.converter
                .candidates(&self.preedit, &self.user, self.last_word.as_deref());
        if self.settings.always_myanmar_digits {
            for candidate in &mut candidates {
                candidate.text = to_myanmar_digits(&candidate.text);
            }
            let mut seen = HashSet::new();
            candidates.retain(|candidate| seen.insert(candidate.text.clone()));
        } else if let Some(top) = candidates.first()
            && top.text.chars().any(|c| c.is_ascii_digit())
        {
            let myanmar = Candidate {
                text: to_myanmar_digits(&top.text),
                ..top.clone()
            };
            if !candidates.iter().any(|c| c.text == myanmar.text) {
                candidates.insert(1, myanmar);
            }
        }
        self.candidates = candidates;
        self.selected = 0;
    }
}

fn punctuation(ch: char, before: Option<char>) -> char {
    match (ch, before.is_some_and(is_myanmar_letter)) {
        ('.', true) => MYANMAR_FULL_STOP,
        (',', true) => MYANMAR_COMMA,
        _ => ch,
    }
}
