#![no_main]

mod common;

use libfuzzer_sys::fuzz_target;

fuzz_target!(|text: &str| {
    let mut engine = common::engine();
    for ch in text.chars().take(common::MAX_KEYS) {
        let result = engine.key(ch);
        common::check(&result.state);
    }
    common::commit_everything(&mut engine);
});
