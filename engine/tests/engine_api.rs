use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use engine::myanmar::is_storage_order;
use engine::{Engine, EngineConfig, EngineError};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

static USER_FILES: AtomicUsize = AtomicUsize::new(0);

fn fresh_user_path() -> PathBuf {
    let n = USER_FILES.fetch_add(1, Ordering::Relaxed);
    let path = root()
        .join("../target/test-users")
        .join(format!("{}-{n}.tsv", std::process::id()));
    let _ = std::fs::remove_file(&path);
    path
}

fn config() -> EngineConfig {
    EngineConfig {
        dict_path: root().join("tests/data/sample_dict.tsv"),
        spec_dir: root().join("../spec"),
        user_path: fresh_user_path(),
    }
}

fn engine() -> Engine {
    Engine::new(config()).unwrap()
}

fn type_text(engine: &mut Engine, text: &str) -> engine::State {
    let mut state = engine.state();
    for ch in text.chars() {
        state = engine.key(ch).state;
    }
    state
}

#[test]
fn sample_dictionary_words_are_in_storage_order() {
    let text = std::fs::read_to_string(config().dict_path).unwrap();
    let mut words = std::collections::HashSet::new();
    for line in text.lines().filter(|l| !l.starts_with('#')) {
        let word = line.split('\t').nth(1).unwrap();
        assert!(is_storage_order(word), "{word}");
        words.insert(word);
    }
    assert!(words.len() >= 30);
    assert_eq!(engine().dictionary_len(), words.len());
}

#[test]
fn alias_key_finds_the_same_word() {
    for input in ["kyuntaw", "kyanaw"] {
        let mut e = engine();
        let state = type_text(&mut e, input);
        assert_eq!(
            state.candidates.first().map(String::as_str),
            Some("ကျွန်တော်"),
            "{input}"
        );
        assert_eq!(
            state.candidates.iter().filter(|c| *c == "ကျွန်တော်").count(),
            1
        );
    }
}

#[test]
fn word_pairs_load_next_to_the_dictionary() {
    let mut e = engine();
    assert_eq!(e.pairs_len(), 3);
    let state = type_text(&mut e, "naykaunglar");
    assert_eq!(
        state.candidates.first().map(String::as_str),
        Some("နေကောင်းလား")
    );
}

#[test]
fn the_last_committed_word_is_context() {
    let mut e = engine();
    let state = type_text(&mut e, "di");
    let index = state.candidates.iter().position(|c| c == "ဒီ").unwrap();
    e.commit(index);
    let state = type_text(&mut e, "nay");
    assert_eq!(state.candidates.first().map(String::as_str), Some("နေ့"));
    e.reset();
    let state = type_text(&mut e, "nay");
    assert_eq!(state.candidates.first().map(String::as_str), Some("နေ"));
    e.commit(0);
    assert_eq!(e.commit_raw(), "");
    let state = type_text(&mut e, "nay");
    assert_eq!(state.candidates.first().map(String::as_str), Some("နေ"));
}

#[test]
fn mingalarpar_shows_the_greeting() {
    let mut e = engine();
    let state = type_text(&mut e, "mingalarpar");
    assert_eq!(state.preedit, "mingalarpar");
    assert_eq!(
        state.candidates.first().map(String::as_str),
        Some("မင်္ဂလာပါ")
    );
    assert_eq!(state.selected, 0);
    let commit = e.commit(0);
    assert_eq!(commit.text, "မင်္ဂလာပါ");
    assert_eq!(commit.state, engine::State::default());
}

#[test]
fn offers_the_word_before_its_last_syllable_is_finished() {
    let mut e = engine();
    let state = type_text(&mut e, "mingalarp");
    assert_eq!(
        state.candidates.first().map(String::as_str),
        Some("မင်္ဂလာပါ")
    );
    let commit = e.commit(0);
    assert_eq!(commit.text, "မင်္ဂလာပါ");
    assert_eq!(commit.state, engine::State::default());
}

#[test]
fn commits_a_phrase_one_word_at_a_time() {
    let mut e = engine();
    let state = type_text(&mut e, "kyayzutinpartal");
    assert_eq!(
        state.candidates.first().map(String::as_str),
        Some("ကျေးဇူးတင်ပါတယ်")
    );
    let index = state.candidates.iter().position(|c| c == "ကျေးဇူး").unwrap();
    let commit = e.commit(index);
    assert_eq!(commit.text, "ကျေးဇူး");
    assert_eq!(commit.state.preedit, "tinpartal");
    assert_eq!(
        commit.state.candidates.first().map(String::as_str),
        Some("တင်ပါတယ်")
    );
}

#[test]
fn each_candidate_says_how_many_letters_it_covers() {
    let mut e = engine();
    let state = type_text(&mut e, "kyayzutinpartal");
    assert_eq!(state.consumed.len(), state.candidates.len());
    assert_eq!(state.consumed.first(), Some(&15));
    let index = state.candidates.iter().position(|c| c == "ကျေးဇူး").unwrap();
    assert_eq!(state.consumed.get(index), Some(&6));
    let rest: String = state.preedit.chars().skip(state.consumed[index]).collect();
    assert_eq!(e.commit(index).state.preedit, rest);
    assert!(engine::State::default().consumed.is_empty());
}

#[test]
fn backspace_and_reset() {
    let mut e = engine();
    type_text(&mut e, "sarr");
    let state = e.backspace();
    assert_eq!(state.preedit, "sar");
    assert_eq!(state.candidates.first().map(String::as_str), Some("စား"));
    e.reset();
    assert_eq!(e.state(), engine::State::default());
    assert_eq!(e.backspace(), engine::State::default());
}

#[test]
fn selection_stays_in_range() {
    let mut e = engine();
    let state = type_text(&mut e, "sar");
    let last = state.candidates.len() - 1;
    assert_eq!(e.move_selection(1).selected, 1);
    assert_eq!(e.move_selection(-5).selected, 0);
    assert_eq!(e.move_selection(i32::MAX).selected, last);
    assert_eq!(e.move_selection(i32::MIN).selected, 0);
    e.reset();
    assert_eq!(e.move_selection(3).selected, 0);
}

#[test]
fn commit_out_of_range_changes_nothing() {
    let mut e = engine();
    let state = type_text(&mut e, "sar");
    let commit = e.commit(999);
    assert_eq!(commit.text, "");
    assert_eq!(commit.state, state);
}

#[test]
fn commit_raw_keeps_the_latin_text() {
    let mut e = engine();
    type_text(&mut e, "Hello");
    assert_eq!(e.commit_raw(), "Hello");
    assert_eq!(e.state(), engine::State::default());
}

#[test]
fn picks_are_learned_and_forgotten() {
    let mut e = engine();
    for _ in 0..2 {
        let state = type_text(&mut e, "sar");
        let index = state.candidates.iter().position(|c| c == "စာ").unwrap();
        e.commit(index);
    }
    let state = type_text(&mut e, "sar");
    assert_eq!(state.candidates.first().map(String::as_str), Some("စာ"));
    e.forget("စာ");
    assert_eq!(
        e.state().candidates.first().map(String::as_str),
        Some("စား")
    );
}

#[test]
fn picks_and_forgets_survive_a_restart() {
    let config = config();
    let mut e = Engine::new(config.clone()).unwrap();
    for _ in 0..2 {
        let state = type_text(&mut e, "sar");
        let index = state.candidates.iter().position(|c| c == "စာ").unwrap();
        e.commit(index);
    }
    let state = type_text(&mut e, "lar");
    let index = state.candidates.iter().position(|c| c == "လာ").unwrap();
    e.commit(index);
    e.forget("လာ");
    assert!(e.user_error().is_none());
    drop(e);

    let mut e = Engine::new(config.clone()).unwrap();
    assert!(e.user_error().is_none());
    let state = type_text(&mut e, "sar");
    assert_eq!(state.candidates.first().map(String::as_str), Some("စာ"));
    e.forget("စာ");
    drop(e);

    let mut e = Engine::new(config).unwrap();
    let state = type_text(&mut e, "sar");
    assert_eq!(state.candidates.first().map(String::as_str), Some("စား"));
}

fn commit_text(engine: &mut Engine, input: &str, text: &str) {
    let state = type_text(engine, input);
    let index = state.candidates.iter().position(|c| c == text).unwrap();
    assert_eq!(engine.commit(index).text, text);
    engine.reset();
}

fn first(engine: &mut Engine, input: &str) -> Option<String> {
    let state = type_text(engine, input);
    engine.reset();
    state.candidates.first().cloned()
}

fn user_fields(config: &EngineConfig) -> Vec<Vec<String>> {
    std::fs::read_to_string(&config.user_path)
        .unwrap()
        .lines()
        .map(|line| line.split('\t').map(str::to_string).collect())
        .collect()
}

#[test]
fn a_fallback_word_is_learned_and_comes_first_next_time() {
    let config = config();
    let mut e = Engine::new(config.clone()).unwrap();
    assert_eq!(first(&mut e, "kyaw").as_deref(), Some("ကျော်"));
    commit_text(&mut e, "kyawzin", "ကျော");
    assert_eq!(first(&mut e, "kyaw").as_deref(), Some("ကျော"));
    assert_eq!(first(&mut e, "kyawzin").as_deref(), Some("ကျောဇင်"));
    assert!(e.user_error().is_none());
    drop(e);

    let mut e = Engine::new(config.clone()).unwrap();
    assert!(e.user_error().is_none());
    assert_eq!(first(&mut e, "kyaw").as_deref(), Some("ကျော"));
    let fields = user_fields(&config);
    assert_eq!(
        fields.first().map(|f| f.join("")),
        Some("# myanglish user 2".into())
    );
    assert!(fields.contains(&vec![
        "word".to_string(),
        "kyaw".to_string(),
        "ကျော".to_string(),
        "1".to_string()
    ]));
}

#[test]
fn a_fallback_word_committed_by_mistake_is_forgotten_also_after_a_restart() {
    let config = config();
    let mut e = Engine::new(config.clone()).unwrap();
    commit_text(&mut e, "kyawzin", "ကျော");
    assert_eq!(first(&mut e, "kyaw").as_deref(), Some("ကျော"));
    e.forget("ကျော");
    assert_eq!(first(&mut e, "kyaw").as_deref(), Some("ကျော်"));
    assert!(e.user_error().is_none());
    drop(e);

    let mut e = Engine::new(config.clone()).unwrap();
    assert_eq!(first(&mut e, "kyaw").as_deref(), Some("ကျော်"));
    assert!(
        user_fields(&config)
            .iter()
            .all(|f| !f.contains(&"ကျော".to_string())),
        "{:?}",
        user_fields(&config)
    );
}

#[test]
fn a_version_1_user_file_is_upgraded() {
    let config = config();
    std::fs::create_dir_all(config.user_path.parent().unwrap()).unwrap();
    std::fs::write(&config.user_path, "# myanglish user 1\npick\tစာ\t2\n").unwrap();
    let mut e = Engine::new(config.clone()).unwrap();
    assert!(e.user_error().is_none());
    assert_eq!(first(&mut e, "sar").as_deref(), Some("စာ"));
    assert_eq!(
        std::fs::read_to_string(&config.user_path).unwrap(),
        "# myanglish user 2\npick\tစာ\t2\n"
    );
}

#[test]
fn a_user_file_that_cannot_be_read_is_reported_and_kept() {
    let config = config();
    std::fs::create_dir_all(config.user_path.parent().unwrap()).unwrap();
    std::fs::write(&config.user_path, "my own notes\n").unwrap();
    let mut e = Engine::new(config.clone()).unwrap();
    let error = e.user_error().map(ToString::to_string).unwrap_or_default();
    assert!(error.contains("left unchanged"), "{error}");
    let state = type_text(&mut e, "sar");
    assert!(!state.candidates.is_empty());
    e.commit(0);
    assert_eq!(
        std::fs::read_to_string(&config.user_path).unwrap(),
        "my own notes\n"
    );
}

#[test]
fn a_failed_save_never_fails_a_commit() {
    let config = config();
    std::fs::create_dir_all(&config.user_path).unwrap();
    let mut e = Engine::new(config.clone()).unwrap();
    let state = type_text(&mut e, "sar");
    let commit = e.commit(0);
    assert_eq!(Some(&commit.text), state.candidates.first());
    assert!(e.user_error().is_some());
    let _ = std::fs::remove_dir_all(&config.user_path);
}

#[test]
fn every_candidate_is_in_storage_order() {
    let mut e = engine();
    for input in [
        "mingalaba",
        "naykaunglar",
        "kyaw",
        "eainpyan",
        "shway",
        "hmar",
    ] {
        e.reset();
        for candidate in type_text(&mut e, input).candidates {
            assert!(is_storage_order(&candidate), "{input}: {candidate}");
        }
    }
}

#[test]
fn missing_files_are_errors() {
    let mut cfg = config();
    cfg.dict_path = root().join("tests/data/no-such-file.tsv");
    assert!(matches!(Engine::new(cfg), Err(EngineError::Io { .. })));
    let mut cfg = config();
    cfg.spec_dir = root().join("tests/data");
    assert!(matches!(Engine::new(cfg), Err(EngineError::Io { .. })));
}

#[test]
fn full_stop_and_comma_commit_myanmar_punctuation() {
    let mut e = engine();
    type_text(&mut e, "lar");
    let result = e.key('.');
    assert_eq!(result.commit.as_deref(), Some("လာ။"));
    assert_eq!(result.state, engine::State::default());
    type_text(&mut e, "tin");
    assert_eq!(e.commit(0).text, "တင်");
    assert_eq!(e.key(',').commit.as_deref(), Some("၊"));
    type_text(&mut e, "mingalarpartal");
    let result = e.key(',');
    assert_eq!(result.commit.as_deref(), Some("မင်္ဂလာပါတယ်၊"));
    assert!(result.state.preedit.is_empty());
}

#[test]
fn punctuation_stays_latin_after_latin_text_and_digits() {
    let mut e = engine();
    assert_eq!(e.key('.').commit.as_deref(), Some("."));
    type_text(&mut e, "ok");
    assert_eq!(e.commit_raw(), "ok");
    assert_eq!(e.key(',').commit.as_deref(), Some(","));
    type_text(&mut e, "3");
    assert_eq!(e.key('.').commit.as_deref(), Some("3."));
    type_text(&mut e, "lar");
    e.key('.');
    e.reset();
    assert_eq!(e.key('.').commit.as_deref(), Some("."));
}

#[test]
fn punctuation_setting_can_be_turned_off() {
    let mut e = engine();
    let mut settings = e.settings();
    assert!(settings.myanmar_punctuation);
    settings.myanmar_punctuation = false;
    e.set_settings(settings);
    type_text(&mut e, "lar");
    let result = e.key('.');
    assert_eq!(result.commit, None);
    assert_eq!(result.state.preedit, "lar.");
    assert_eq!(
        result.state.candidates.first().map(String::as_str),
        Some("လာ.")
    );
}

#[test]
fn digits_stay_latin_with_myanmar_offered_second() {
    let mut e = engine();
    assert_eq!(type_text(&mut e, "1").candidates, ["1", "၁"]);
    e.reset();
    let state = type_text(&mut e, "lar2");
    assert_eq!(state.candidates.first().map(String::as_str), Some("လာ2"));
    assert_eq!(state.candidates.get(1).map(String::as_str), Some("လာ၂"));
}

#[test]
fn always_myanmar_digits_setting() {
    let mut e = engine();
    let mut settings = e.settings();
    assert!(!settings.always_myanmar_digits);
    settings.always_myanmar_digits = true;
    e.set_settings(settings);
    assert_eq!(type_text(&mut e, "1").candidates, ["၁"]);
    e.reset();
    let state = type_text(&mut e, "lar2");
    assert_eq!(state.candidates.first().map(String::as_str), Some("လာ၂"));
    assert!(
        state
            .candidates
            .iter()
            .all(|c| !c.chars().any(|ch| ch.is_ascii_digit()))
    );
}

#[test]
fn every_key_result_carries_the_full_state() {
    let mut e = engine();
    let result = e.key('l');
    assert_eq!(result.commit, None);
    assert_eq!(result.state.preedit, "l");
    assert_eq!(result.state, e.state());
    e.key('a');
    e.key('r');
    let result = e.key('.');
    assert_eq!(result.commit.as_deref(), Some("လာ။"));
    assert_eq!(result.state, e.state());
}

fn built_folder(name: &str) -> PathBuf {
    let dir = root().join("../target").join(name);
    let _ = std::fs::remove_dir_all(&dir);
    let config = config();
    engine::binary::build(&config.dict_path, &config.spec_dir)
        .unwrap()
        .write(&dir)
        .unwrap();
    dir
}

#[test]
fn a_built_folder_gives_the_same_candidates_as_the_tsv_files() {
    let dir = built_folder("test-dict-same");
    let mut binary = Engine::new(EngineConfig {
        dict_path: dir.clone(),
        spec_dir: root().join("no-such-spec-folder"),
        ..config()
    })
    .unwrap();
    let mut tsv = engine();
    assert_eq!(binary.dictionary_len(), tsv.dictionary_len());
    assert_eq!(binary.pairs_len(), tsv.pairs_len());
    let tests = std::fs::read_to_string(root().join("tests/data/sample_testset.tsv")).unwrap();
    let inputs = tests
        .lines()
        .filter(|l| !l.starts_with('#'))
        .filter_map(|l| l.split('\t').next());
    for input in inputs.chain(["mingalarp", "naykaunglar", "xq"]) {
        binary.reset();
        tsv.reset();
        assert_eq!(
            type_text(&mut binary, input),
            type_text(&mut tsv, input),
            "{input}"
        );
    }
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn an_incomplete_folder_names_the_missing_file() {
    let dir = built_folder("test-dict-incomplete");
    std::fs::remove_file(dir.join("pairs.bin")).unwrap();
    let err = Engine::new(EngineConfig {
        dict_path: dir.clone(),
        ..config()
    })
    .unwrap_err();
    assert!(matches!(err, EngineError::DataFile { .. }));
    let message = err.to_string();
    assert!(
        message.contains("pairs.bin") && message.contains("missing"),
        "{message}"
    );
    let _ = std::fs::remove_dir_all(dir);
}

const LATIN_DICT: &str = "konepani\tကုမ္ပဏီ\t3253\ncompany\tကုမ္ပဏီ\t3253\n\
                          tibwi\tတီဗွီ\t167\ntv\tတီဗွီ\t167\n";

fn latin_config(name: &str) -> EngineConfig {
    let dir = root().join("../target").join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("dict.tsv"), LATIN_DICT).unwrap();
    EngineConfig {
        dict_path: dir.join("dict.tsv"),
        ..config()
    }
}

fn user_lines(config: &EngineConfig) -> Vec<String> {
    std::fs::read_to_string(&config.user_path)
        .unwrap_or_default()
        .lines()
        .filter(|line| !line.starts_with('#'))
        .map(str::to_string)
        .collect()
}

#[test]
fn an_english_key_offers_the_latin_and_committing_it_learns_nothing() {
    let config = latin_config("test-latin-second");
    let mut e = Engine::new(config.clone()).unwrap();
    let state = type_text(&mut e, "company");
    assert_eq!(state.candidates[..2], ["ကုမ္ပဏီ", "company"]);
    assert_eq!(state.consumed[1], 7);
    let commit = e.commit(1);
    assert_eq!(commit.text, "company");
    assert_eq!(commit.state, engine::State::default());
    assert!(user_lines(&config).is_empty());
    type_text(&mut e, "company");
    assert_eq!(e.commit(0).text, "ကုမ္ပဏီ");
    assert!(!user_lines(&config).is_empty());
    let _ = std::fs::remove_dir_all(root().join("../target/test-latin-second"));
}

#[test]
fn a_keep_latin_key_gives_the_latin_first_also_with_a_space_at_the_end() {
    let config = latin_config("test-latin-first");
    let mut e = Engine::new(config.clone()).unwrap();
    assert_eq!(type_text(&mut e, "tv").candidates[..2], ["tv", "တီဗွီ"]);
    e.reset();
    assert_eq!(type_text(&mut e, "tv ").candidates[0], "tv ");
    let mut raw = Engine::new(EngineConfig {
        user_path: fresh_user_path(),
        ..config.clone()
    })
    .unwrap();
    type_text(&mut raw, "tv ");
    assert_eq!(e.commit(0).text, raw.commit_raw());
    assert!(
        !type_text(&mut e, "tv tv")
            .candidates
            .contains(&"tv tv".to_string())
    );
    let _ = std::fs::remove_dir_all(root().join("../target/test-latin-first"));
}

#[test]
fn a_built_folder_offers_the_same_latin_candidates() {
    let config = latin_config("test-latin-folder");
    let dir = root().join("../target/test-latin-folder-built");
    let _ = std::fs::remove_dir_all(&dir);
    engine::binary::build(&config.dict_path, &config.spec_dir)
        .unwrap()
        .write(&dir)
        .unwrap();
    let mut binary = Engine::new(EngineConfig {
        dict_path: dir.clone(),
        spec_dir: root().join("no-such-spec-folder"),
        user_path: fresh_user_path(),
    })
    .unwrap();
    let mut tsv = Engine::new(config).unwrap();
    for input in ["company", "Company ", "tv", "tv ", "company tv"] {
        binary.reset();
        tsv.reset();
        assert_eq!(
            type_text(&mut binary, input),
            type_text(&mut tsv, input),
            "{input}"
        );
    }
    binary.reset();
    assert_eq!(type_text(&mut binary, "tv").candidates[0], "tv");
    let _ = std::fs::remove_dir_all(dir);
    let _ = std::fs::remove_dir_all(root().join("../target/test-latin-folder"));
}

#[test]
fn a_keep_latin_line_that_is_not_an_english_key_is_skipped_not_an_error() {
    let config = latin_config("test-latin-skip");
    let spec_dir = root().join("../target/test-latin-skip/spec");
    std::fs::create_dir_all(&spec_dir).unwrap();
    for name in [
        "canonical-keys.md",
        "variant-rules.toml",
        "english-keys.tsv",
    ] {
        std::fs::copy(config.spec_dir.join(name), spec_dir.join(name)).unwrap();
    }
    std::fs::write(spec_dir.join("keep-latin.txt"), "notakey\nTV\ntv\n").unwrap();
    let mut e = Engine::new(EngineConfig {
        spec_dir: spec_dir.clone(),
        ..config.clone()
    })
    .unwrap();
    assert_eq!(type_text(&mut e, "tv").candidates[0], "tv");
    assert!(engine::binary::build(&config.dict_path, &spec_dir).is_err());
    let _ = std::fs::remove_dir_all(root().join("../target/test-latin-skip"));
}

#[test]
fn a_built_folder_is_never_overwritten() {
    let dir = built_folder("test-dict-keep");
    let config = config();
    let err = engine::binary::build(&config.dict_path, &config.spec_dir)
        .unwrap()
        .write(&dir)
        .unwrap_err();
    assert!(err.to_string().contains("already exists"), "{err}");
    let _ = std::fs::remove_dir_all(dir);
}
