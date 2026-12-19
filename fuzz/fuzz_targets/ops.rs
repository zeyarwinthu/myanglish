#![no_main]

mod common;

use arbitrary::Arbitrary;
use engine::Settings;
use libfuzzer_sys::fuzz_target;

#[derive(Arbitrary, Debug)]
enum Op {
    Key(char),
    Letter(u8),
    Backspace,
    Move(i32),
    Commit(u8),
    CommitRaw,
    Reset,
    Forget(u8),
    Settings(bool, bool),
}

fuzz_target!(|ops: Vec<Op>| {
    let mut engine = common::engine();
    for op in ops.iter().take(common::MAX_KEYS) {
        let before = engine.state();
        let state = match *op {
            Op::Key(ch) => engine.key(ch).state,
            Op::Letter(n) => engine.key(char::from(b'a' + n % 26)).state,
            Op::Backspace => engine.backspace(),
            Op::Move(delta) => engine.move_selection(delta),
            Op::Commit(index) => {
                let commit = engine.commit(usize::from(index));
                if usize::from(index) >= before.candidates.len() {
                    assert!(commit.text.is_empty());
                }
                commit.state
            }
            Op::CommitRaw => {
                assert_eq!(engine.commit_raw(), before.preedit);
                engine.state()
            }
            Op::Reset => {
                engine.reset();
                engine.state()
            }
            Op::Forget(index) => {
                if let Some(word) = before.candidates.get(usize::from(index)) {
                    engine.forget(word);
                }
                engine.state()
            }
            Op::Settings(myanmar_punctuation, always_myanmar_digits) => {
                engine.set_settings(Settings {
                    myanmar_punctuation,
                    always_myanmar_digits,
                })
            }
        };
        assert_eq!(state, engine.state());
        common::check(&state);
    }
    common::commit_everything(&mut engine);
});
