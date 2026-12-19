use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use engine::myanmar::is_storage_order;
use engine::{Engine, EngineConfig, State};
use proptest::prelude::*;

#[derive(Clone, Debug)]
enum Op {
    Key(char),
    Backspace,
    Move(i32),
    Commit(usize),
    CommitRaw,
    Reset,
    Forget(usize),
}

static ENGINES: AtomicUsize = AtomicUsize::new(0);

struct Fresh {
    engine: Engine,
    user_path: PathBuf,
}

impl Drop for Fresh {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.user_path);
    }
}

fn fresh() -> Fresh {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let n = ENGINES.fetch_add(1, Ordering::Relaxed);
    let user_path = root
        .join("../target/test-users")
        .join(format!("prop-{}-{n}.tsv", std::process::id()));
    let _ = std::fs::remove_file(&user_path);
    let engine = Engine::new(EngineConfig {
        dict_path: root.join("tests/data/sample_dict.tsv"),
        spec_dir: root.join("../spec"),
        user_path: user_path.clone(),
    })
    .unwrap();
    Fresh { engine, user_path }
}

fn latin_key() -> impl Strategy<Value = char> {
    prop_oneof![
        12 => prop::char::range('a', 'z'),
        1 => prop::char::range('A', 'Z'),
        2 => prop::sample::select(vec!['0', '7', '.', ',', ' ', '!', '-', '\'']),
    ]
}

fn any_key() -> impl Strategy<Value = char> {
    prop_oneof![
        6 => latin_key(),
        1 => prop::char::range('\u{1000}', '\u{109F}'),
        1 => any::<char>(),
    ]
}

fn op(key: impl Strategy<Value = char>) -> impl Strategy<Value = Op> {
    prop_oneof![
        12 => key.prop_map(Op::Key),
        2 => Just(Op::Backspace),
        1 => (-3i32..4).prop_map(Op::Move),
        2 => (0usize..12).prop_map(Op::Commit),
        1 => Just(Op::CommitRaw),
        1 => Just(Op::Reset),
        1 => (0usize..12).prop_map(Op::Forget),
    ]
}

fn check_state(state: &State) -> Result<(), TestCaseError> {
    if state.candidates.is_empty() {
        prop_assert_eq!(state.selected, 0);
    } else {
        prop_assert!(state.selected < state.candidates.len());
    }
    let mut seen = HashSet::new();
    for candidate in &state.candidates {
        prop_assert!(seen.insert(candidate), "duplicate candidate {}", candidate);
    }
    Ok(())
}

fn run(ops: &[Op], latin: bool) -> Result<(), TestCaseError> {
    let mut fresh = fresh();
    let e = &mut fresh.engine;
    let mut output = String::new();
    for op in ops {
        let before = e.state();
        let state = match op {
            Op::Key(ch) => {
                let result = e.key(*ch);
                if let Some(text) = result.commit {
                    output.push_str(&text);
                } else {
                    prop_assert_eq!(&result.state.preedit, &format!("{}{ch}", before.preedit));
                }
                result.state
            }
            Op::Backspace => {
                let state = e.backspace();
                let mut expected = before.preedit.clone();
                expected.pop();
                prop_assert_eq!(&state.preedit, &expected);
                state
            }
            Op::Move(delta) => e.move_selection(*delta),
            Op::Commit(index) => {
                let commit = e.commit(*index);
                if *index >= before.candidates.len() {
                    prop_assert_eq!(&commit.text, "");
                    prop_assert_eq!(&commit.state, &before);
                } else {
                    prop_assert_eq!(before.candidates.get(*index), Some(&commit.text));
                }
                output.push_str(&commit.text);
                commit.state
            }
            Op::CommitRaw => {
                let text = e.commit_raw();
                prop_assert_eq!(&text, &before.preedit);
                output.push_str(&text);
                e.state()
            }
            Op::Reset => {
                e.reset();
                e.state()
            }
            Op::Forget(index) => {
                if let Some(word) = before.candidates.get(*index) {
                    e.forget(word);
                }
                e.state()
            }
        };
        prop_assert_eq!(&state, &e.state());
        check_state(&state)?;
        if latin {
            for candidate in &state.candidates {
                prop_assert!(is_storage_order(candidate), "candidate {:?}", candidate);
            }
            prop_assert!(is_storage_order(&output), "output {:?}", output);
        }
    }
    Ok(())
}

proptest! {
    #[test]
    fn latin_typing_keeps_storage_order(ops in prop::collection::vec(op(latin_key()), 0..40)) {
        run(&ops, true)?;
    }

    #[test]
    fn any_keys_never_break_the_engine(ops in prop::collection::vec(op(any_key()), 0..40)) {
        run(&ops, false)?;
    }

    #[test]
    fn backspace_undoes_a_letter(
        typed in "[a-z]{0,12}",
        last in prop::char::range('a', 'z'),
    ) {
        let mut fresh = fresh();
        let e = &mut fresh.engine;
        for ch in typed.chars() {
            e.key(ch);
        }
        let before = e.state();
        e.key(last);
        prop_assert_eq!(e.backspace(), before);
    }
}
