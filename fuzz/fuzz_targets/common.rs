use std::collections::HashSet;
use std::path::PathBuf;

use engine::{Engine, EngineConfig, State};

pub const MAX_KEYS: usize = 64;

pub fn engine() -> Engine {
    let fuzz = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let root = fuzz.join("..");
    Engine::new(EngineConfig {
        dict_path: root.join("engine/tests/data/sample_dict.tsv"),
        spec_dir: root.join("spec"),
        // A folder, not a file: the engine cannot read it as a user file, so it never
        // writes learned picks while fuzzing.
        user_path: fuzz,
    })
    .expect("the sample dictionary and spec load")
}

pub fn check(state: &State) {
    if state.candidates.is_empty() {
        assert_eq!(state.selected, 0);
    } else {
        assert!(state.selected < state.candidates.len());
    }
    let mut seen = HashSet::new();
    for candidate in &state.candidates {
        assert!(seen.insert(candidate), "duplicate candidate {candidate:?}");
    }
}

pub fn commit_everything(engine: &mut Engine) {
    while !engine.state().candidates.is_empty() {
        let before = engine.state().preedit;
        let commit = engine.commit(0);
        check(&commit.state);
        if commit.state.preedit == before {
            break;
        }
    }
    engine.commit_raw();
    assert!(engine.state().preedit.is_empty());
}
