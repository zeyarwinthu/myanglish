use engine::Engine;
use windows::Win32::Foundation::{LPARAM, WPARAM};
use windows::Win32::System::Variant::{VT_I4, VariantClear};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, VIRTUAL_KEY, VK_CONTROL, VK_MENU, VK_SHIFT,
};
use windows::Win32::UI::TextServices::{
    GUID_COMPARTMENT_EMPTYCONTEXT, GUID_COMPARTMENT_KEYBOARD_DISABLED, ITfCompartmentMgr,
    ITfContext, ITfKeyEventSink_Impl,
};
use windows_core::{BOOL, GUID, Interface, Ref};

use super::composition::Work;
use super::failed;
use super::service::TextService_Impl;
use super::window::List;
use crate::config::Toggle;
use crate::guard::guard;
use crate::keys::{Action, Key, Step, decide, pick_index, step_index};
use crate::log;

impl ITfKeyEventSink_Impl for TextService_Impl {
    fn OnSetFocus(&self, _fforeground: BOOL) -> windows_core::Result<()> {
        Ok(())
    }

    fn OnTestKeyDown(
        &self,
        pic: Ref<ITfContext>,
        wparam: WPARAM,
        _lparam: LPARAM,
    ) -> windows_core::Result<BOOL> {
        guard("OnTestKeyDown", failed, || {
            Ok(self.test_key_down(pic.as_ref(), key(wparam)).into())
        })
    }

    fn OnTestKeyUp(
        &self,
        pic: Ref<ITfContext>,
        wparam: WPARAM,
        _lparam: LPARAM,
    ) -> windows_core::Result<BOOL> {
        guard("OnTestKeyUp", failed, || {
            self.key_up(pic.as_ref(), key(wparam));
            Ok(false.into())
        })
    }

    fn OnKeyDown(
        &self,
        pic: Ref<ITfContext>,
        wparam: WPARAM,
        _lparam: LPARAM,
    ) -> windows_core::Result<BOOL> {
        guard("OnKeyDown", failed, || {
            Ok(self.key_down(pic.as_ref(), key(wparam)).into())
        })
    }

    fn OnKeyUp(
        &self,
        pic: Ref<ITfContext>,
        wparam: WPARAM,
        _lparam: LPARAM,
    ) -> windows_core::Result<BOOL> {
        guard("OnKeyUp", failed, || {
            self.key_up(pic.as_ref(), key(wparam));
            Ok(false.into())
        })
    }

    fn OnPreservedKey(
        &self,
        _pic: Ref<ITfContext>,
        _rguid: *const GUID,
    ) -> windows_core::Result<BOOL> {
        Ok(false.into())
    }
}

impl TextService_Impl {
    fn test_key_down(&self, context: Option<&ITfContext>, key: Key) -> bool {
        let action = {
            let Ok(mut state) = self.state.try_borrow_mut() else {
                return false;
            };
            state.shift_tap.key_down(key);
            if !state.on {
                return false;
            }
            let Some(engine) = state.engine.as_ref() else {
                return false;
            };
            decide(key, step(engine, state.step), state.options)
        };
        action != Action::Pass && context.is_some_and(|c| !keyboard_disabled(c))
    }

    fn key_down(&self, context: Option<&ITfContext>, key: Key) -> bool {
        let Some(context) = context else {
            return false;
        };
        let (eaten, work, list, sync) = {
            let Ok(mut state) = self.state.try_borrow_mut() else {
                return false;
            };
            let state = &mut *state;
            state.shift_tap.key_down(key);
            if !state.on {
                return false;
            }
            let Some(engine) = state.engine.as_mut() else {
                return false;
            };
            let action = decide(key, step(engine, state.step), state.options);
            if action == Action::Pass || keyboard_disabled(context) {
                return false;
            }
            let (eaten, work) = run(engine, &mut state.step, action);
            (
                eaten,
                work,
                list(engine, state.step, state.options.predictions),
                action == Action::InsertThenPass,
            )
        };
        if let Some(work) = work {
            self.request(context, work, list, sync);
        }
        eaten
    }

    fn key_up(&self, context: Option<&ITfContext>, key: Key) {
        let work = {
            let Ok(mut state) = self.state.try_borrow_mut() else {
                return;
            };
            let state = &mut *state;
            if !state.shift_tap.key_up(key) || state.toggle != Toggle::Shift {
                return;
            }
            let Some(engine) = state.engine.as_mut() else {
                return;
            };
            state.on = !state.on;
            log::info(if state.on {
                "mode: Myanmar"
            } else {
                "mode: English"
            });
            if state.on || context.is_none() || !composing(engine) {
                return;
            }
            Work {
                commit: insert_shown(engine, &mut state.step),
                shown: String::new(),
                converted: 0,
            }
        };
        if let Some(context) = context {
            self.request(context, work, List::default(), false);
        }
    }
}

fn step(engine: &Engine, step: Step) -> Option<Step> {
    composing(engine).then_some(step)
}

fn list(engine: &Engine, step: Step, predictions: bool) -> List {
    if !composing(engine) {
        return List::default();
    }
    let state = engine.state();
    match step {
        Step::Typing if predictions => List {
            candidates: state.candidates,
            selected: None,
        },
        Step::List => List {
            candidates: state.candidates,
            selected: Some(state.selected),
        },
        Step::Typing | Step::Word => List::default(),
    }
}

fn run(engine: &mut Engine, step: &mut Step, action: Action) -> (bool, Option<Work>) {
    match action {
        Action::Pass => (false, None),
        Action::Eat => (true, None),
        Action::Type(ch) => {
            let mut commit = String::new();
            if *step != Step::Typing && !matches!(ch, '.' | ',') {
                commit = engine.commit(engine.state().selected).text;
            }
            *step = Step::Typing;
            if let Some(text) = engine.key(ch).commit {
                commit.push_str(&text);
            }
            (
                true,
                Some(Work {
                    commit,
                    shown: shown(engine, false),
                    converted: 0,
                }),
            )
        }
        Action::Convert | Action::Focus | Action::Next | Action::Previous => {
            let state = engine.state();
            if state.candidates.is_empty() {
                return (true, None);
            }
            let forward = action != Action::Previous;
            let index = match (*step, action) {
                (Step::Typing, _) | (_, Action::Convert | Action::Focus) => 0,
                (Step::Word | Step::List, _) => {
                    step_index(state.selected, state.candidates.len(), forward)
                }
            };
            select(engine, index);
            *step = match (*step, action) {
                (Step::Typing, Action::Focus) => Step::List,
                (Step::Typing, _) => Step::Word,
                (Step::Word | Step::List, _) => Step::List,
            };
            (
                true,
                Some(Work {
                    commit: String::new(),
                    shown: shown(engine, true),
                    converted: converted(engine),
                }),
            )
        }
        Action::Pick(digit) => {
            let state = engine.state();
            match pick_index(state.selected, digit, state.candidates.len()) {
                Some(index) => {
                    *step = Step::Typing;
                    (true, Some(commit_at(engine, index)))
                }
                None => (true, None),
            }
        }
        Action::Digit(ch) => {
            let mut commit = insert_shown(engine, step);
            commit.push(ch);
            (
                true,
                Some(Work {
                    commit,
                    shown: String::new(),
                    converted: 0,
                }),
            )
        }
        Action::Accept if !engine.state().candidates.is_empty() => {
            let index = match std::mem::take(step) {
                Step::Typing => 0,
                Step::Word | Step::List => engine.state().selected,
            };
            (true, Some(commit_at(engine, index)))
        }
        Action::Accept | Action::AcceptLatin => {
            *step = Step::Typing;
            (
                true,
                Some(Work {
                    commit: engine.commit_raw(),
                    shown: String::new(),
                    converted: 0,
                }),
            )
        }
        Action::Escape => {
            if std::mem::take(step) != Step::Typing {
                select(engine, 0);
                (
                    true,
                    Some(Work {
                        commit: String::new(),
                        shown: shown(engine, false),
                        converted: 0,
                    }),
                )
            } else {
                engine.reset();
                (true, Some(Work::default()))
            }
        }
        Action::Backspace => {
            *step = Step::Typing;
            let state = engine.backspace();
            (
                true,
                Some(Work {
                    commit: String::new(),
                    shown: state.preedit,
                    converted: 0,
                }),
            )
        }
        Action::InsertThenPass => (
            false,
            Some(Work {
                commit: insert_shown(engine, step),
                shown: String::new(),
                converted: 0,
            }),
        ),
    }
}

pub fn insert_shown(engine: &mut Engine, step: &mut Step) -> String {
    let mut text = String::new();
    if std::mem::take(step) != Step::Typing {
        text = engine.commit(engine.state().selected).text;
    }
    text.push_str(&engine.commit_raw());
    text
}

fn shown(engine: &Engine, selecting: bool) -> String {
    let state = engine.state();
    if !selecting {
        return state.preedit;
    }
    match (
        state.candidates.get(state.selected),
        state.consumed.get(state.selected),
    ) {
        (Some(word), Some(&consumed)) => {
            let mut text = word.clone();
            text.extend(state.preedit.chars().skip(consumed));
            text
        }
        _ => state.preedit,
    }
}

fn select(engine: &mut Engine, index: usize) {
    let current = engine.state().selected;
    let delta = i64::try_from(index)
        .unwrap_or(0)
        .saturating_sub(i64::try_from(current).unwrap_or(0));
    engine.move_selection(i32::try_from(delta).unwrap_or(0));
}

fn converted(engine: &Engine) -> usize {
    let state = engine.state();
    state
        .candidates
        .get(state.selected)
        .map_or(0, |word| word.encode_utf16().count())
}

fn commit_at(engine: &mut Engine, index: usize) -> Work {
    let commit = engine.commit(index);
    Work {
        commit: commit.text,
        shown: commit.state.preedit,
        converted: 0,
    }
}

fn composing(engine: &Engine) -> bool {
    !engine.state().preedit.is_empty()
}

fn key(wparam: WPARAM) -> Key {
    Key {
        vk: VIRTUAL_KEY(u16::try_from(wparam.0).unwrap_or(0)),
        shift: pressed(VK_SHIFT),
        ctrl: pressed(VK_CONTROL),
        alt: pressed(VK_MENU),
    }
}

fn pressed(vk: VIRTUAL_KEY) -> bool {
    // SAFETY: a plain query of the key state that goes with this thread's current message.
    let state = unsafe { GetKeyState(i32::from(vk.0)) };
    state < 0
}

fn keyboard_disabled(context: &ITfContext) -> bool {
    let Ok(compartments) = context.cast::<ITfCompartmentMgr>() else {
        return false;
    };
    [
        GUID_COMPARTMENT_KEYBOARD_DISABLED,
        GUID_COMPARTMENT_EMPTYCONTEXT,
    ]
    .iter()
    .any(|guid| compartment_set(&compartments, guid))
}

fn compartment_set(compartments: &ITfCompartmentMgr, guid: &GUID) -> bool {
    // SAFETY: the GUID outlives the call; the result is an owned interface.
    let Ok(compartment) = (unsafe { compartments.GetCompartment(guid) }) else {
        return false;
    };
    // SAFETY: a plain call; the result is an owned VARIANT.
    let Ok(mut value) = (unsafe { compartment.GetValue() }) else {
        return false;
    };
    // SAFETY: vt is valid in every VARIANT, and lVal is read only when vt says it holds one.
    let set = unsafe {
        value.Anonymous.Anonymous.vt == VT_I4 && value.Anonymous.Anonymous.Anonymous.lVal != 0
    };
    // SAFETY: value is an initialized VARIANT owned here and not used after this call.
    let _ = unsafe { VariantClear(&mut value) };
    set
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine::EngineConfig;
    use std::path::PathBuf;

    struct TestEngine {
        engine: Engine,
        step: Step,
        user_path: PathBuf,
    }

    impl TestEngine {
        fn new(name: &str) -> TestEngine {
            let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
            TestEngine::open(name, root.join("../engine/tests/data/sample_dict.tsv"))
        }

        fn latin(name: &str) -> TestEngine {
            let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
            let dir = root.join(format!("../target/test-tsf-{name}"));
            std::fs::create_dir_all(&dir).unwrap();
            let dict = dir.join("dict.tsv");
            std::fs::write(
                &dict,
                "konepani\tကုမ္ပဏီ\t3253\ncompany\tကုမ္ပဏီ\t3253\ntibwi\tတီဗွီ\t167\ntv\tတီဗွီ\t167\n",
            )
            .unwrap();
            let t = TestEngine::open(name, dict);
            let _ = std::fs::remove_dir_all(&dir);
            t
        }

        fn open(name: &str, dict_path: PathBuf) -> TestEngine {
            let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
            let user_path = std::env::temp_dir()
                .join(format!("myanglish-tsf-{name}-{}.tsv", std::process::id()));
            let _ = std::fs::remove_file(&user_path);
            let engine = Engine::new(EngineConfig {
                dict_path,
                spec_dir: root.join("../spec"),
                user_path: user_path.clone(),
            })
            .unwrap();
            TestEngine {
                engine,
                step: Step::Typing,
                user_path,
            }
        }

        fn run(&mut self, action: Action) -> (bool, Option<Work>) {
            run(&mut self.engine, &mut self.step, action)
        }

        fn list(&self, predictions: bool) -> List {
            list(&self.engine, self.step, predictions)
        }

        fn type_text(&mut self, text: &str) -> Option<Work> {
            let mut last = None;
            for ch in text.chars() {
                let (eaten, work) = self.run(Action::Type(ch));
                assert!(eaten);
                last = work;
            }
            last
        }

        fn candidates(&self) -> Vec<String> {
            self.engine.state().candidates
        }
    }

    impl Drop for TestEngine {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.user_path);
        }
    }

    fn work(commit: &str, shown: &str) -> Option<Work> {
        Some(Work {
            commit: commit.to_string(),
            shown: shown.to_string(),
            converted: 0,
        })
    }

    fn word(shown: &str, word: &str) -> Option<Work> {
        Some(Work {
            commit: String::new(),
            shown: shown.to_string(),
            converted: word.encode_utf16().count(),
        })
    }

    #[test]
    fn space_shows_word_one_and_enter_inserts_it() {
        let mut t = TestEngine::new("space");
        assert_eq!(t.type_text("mingalarpar"), work("", "mingalarpar"));
        assert_eq!(t.run(Action::Convert), (true, word("မင်္ဂလာပါ", "မင်္ဂလာပါ")));
        assert_eq!(t.step, Step::Word);
        assert_eq!(t.run(Action::Accept), (true, work("မင်္ဂလာပါ", "")));
        assert_eq!(t.step, Step::Typing);
        assert!(!composing(&t.engine));
    }

    #[test]
    fn the_second_space_opens_the_list_on_word_two_and_steps_wrap() {
        let mut t = TestEngine::new("step");
        t.type_text("nay");
        let words = t.candidates();
        assert!(words.len() >= 2);
        assert_eq!(t.run(Action::Convert), (true, word(&words[0], &words[0])));
        for next in words.iter().skip(1).chain(words.first()) {
            assert_eq!(t.run(Action::Next), (true, word(next, next)));
            assert_eq!(t.step, Step::List);
        }
        let last = words.last().unwrap();
        assert_eq!(t.run(Action::Previous), (true, word(last, last)));
    }

    #[test]
    fn up_on_word_one_opens_the_list_on_the_last_word() {
        let mut t = TestEngine::new("up");
        t.type_text("nay");
        let words = t.candidates();
        t.run(Action::Convert);
        assert_eq!(
            t.run(Action::Previous),
            (true, word(words.last().unwrap(), words.last().unwrap()))
        );
        assert_eq!(t.step, Step::List);
    }

    #[test]
    fn tab_enters_the_prediction_list_on_word_one() {
        let mut t = TestEngine::new("focus");
        t.type_text("nay");
        let words = t.candidates();
        assert_eq!(t.run(Action::Focus), (true, word(&words[0], &words[0])));
        assert_eq!(t.step, Step::List);
        assert_eq!(t.run(Action::Next), (true, word(&words[1], &words[1])));
    }

    #[test]
    fn the_list_shows_while_typing_hides_after_space_and_opens_again() {
        let mut t = TestEngine::new("list");
        assert_eq!(t.list(true), List::default());
        t.type_text("nay");
        let words = t.candidates();
        assert_eq!(
            t.list(true),
            List {
                candidates: words.clone(),
                selected: None,
            }
        );
        assert_eq!(t.list(false), List::default());
        t.run(Action::Convert);
        assert_eq!(t.list(true), List::default());
        t.run(Action::Next);
        for predictions in [true, false] {
            assert_eq!(
                t.list(predictions),
                List {
                    candidates: words.clone(),
                    selected: Some(1),
                }
            );
        }
        t.run(Action::Escape);
        assert_eq!(t.list(true).selected, None);
    }

    #[test]
    fn enter_inserts_word_one_and_shift_enter_the_latin() {
        let mut t = TestEngine::new("enter");
        t.type_text("tin");
        let first = t.candidates()[0].clone();
        assert_eq!(t.run(Action::Accept), (true, work(&first, "")));
        t.type_text("tin");
        assert_eq!(t.run(Action::AcceptLatin), (true, work("tin", "")));
        assert_eq!(t.step, Step::Typing);
    }

    #[test]
    fn an_english_key_offers_the_latin_on_key_two() {
        let mut t = TestEngine::latin("latin-two");
        t.type_text("company");
        assert_eq!(t.candidates()[..2], ["ကုမ္ပဏီ", "company"]);
        assert_eq!(t.run(Action::Pick(2)), (true, work("company", "")));
        assert!(!composing(&t.engine));
    }

    #[test]
    fn tv_space_enter_inserts_the_latin_as_shift_enter_would() {
        let mut t = TestEngine::latin("latin-first");
        t.type_text("tv ");
        assert_eq!(t.run(Action::Accept), (true, work("tv ", "")));
        t.type_text("tv ");
        assert_eq!(t.run(Action::AcceptLatin), (true, work("tv ", "")));
        t.type_text("tv");
        assert_eq!(t.run(Action::Accept), (true, work("tv", "")));
    }

    #[test]
    fn a_space_keeps_the_phrase_open_and_enter_inserts_all_of_it() {
        let mut t = TestEngine::new("syllable");
        assert_eq!(
            t.type_text("kyay zu tin par tal"),
            work("", "kyay zu tin par tal")
        );
        assert_eq!(t.step, Step::Typing);
        assert_eq!(t.candidates()[0], "ကျေးဇူးတင်ပါတယ်");
        assert_eq!(t.run(Action::Accept), (true, work("ကျေးဇူးတင်ပါတယ်", "")));
        assert!(!composing(&t.engine));
        t.type_text("kyay zu tin par tal");
        assert_eq!(t.type_text("."), work("ကျေးဇူးတင်ပါတယ်။", ""));
    }

    #[test]
    fn a_part_word_takes_the_space_after_it() {
        let mut t = TestEngine::new("partspace");
        t.type_text("kyay zu tin");
        let count = t.candidates().len();
        let mut shown = t.run(Action::Focus);
        let mut found = false;
        for _ in 0..count {
            if shown == (true, word("ကျေးဇူးtin", "ကျေးဇူး")) {
                found = true;
                break;
            }
            shown = t.run(Action::Next);
        }
        assert!(found);
        assert_eq!(t.run(Action::Accept), (true, work("ကျေးဇူး", "tin")));
    }

    #[test]
    fn esc_goes_back_to_the_latin_and_then_clears() {
        let mut t = TestEngine::new("esc");
        t.type_text("nay");
        let first = t.candidates()[0].clone();
        t.run(Action::Convert);
        t.run(Action::Next);
        assert_eq!(t.run(Action::Escape), (true, work("", "nay")));
        assert_eq!(t.step, Step::Typing);
        assert_eq!(t.run(Action::Convert), (true, word(&first, &first)));
        t.run(Action::Escape);
        assert_eq!(t.run(Action::Escape), (true, work("", "")));
        assert!(!composing(&t.engine));
    }

    #[test]
    fn backspace_goes_back_to_the_latin_minus_a_letter() {
        let mut t = TestEngine::new("back");
        t.type_text("tin");
        t.run(Action::Convert);
        assert_eq!(t.run(Action::Backspace), (true, work("", "ti")));
        assert_eq!(t.step, Step::Typing);
        assert_eq!(t.run(Action::Backspace), (true, work("", "t")));
        assert_eq!(t.run(Action::Backspace), (true, work("", "")));
    }

    #[test]
    fn a_digit_inserts_from_the_page_and_a_missing_one_is_eaten() {
        let mut t = TestEngine::new("pick");
        t.type_text("mingalarpar");
        t.run(Action::Focus);
        assert_eq!(t.run(Action::Pick(9)), (true, None));
        assert!(composing(&t.engine));
        assert_eq!(t.run(Action::Pick(1)), (true, work("မင်္ဂလာပါ", "")));
        assert_eq!(t.step, Step::Typing);
    }

    #[test]
    fn typing_on_inserts_the_shown_word() {
        let mut t = TestEngine::new("typeon");
        t.type_text("tal");
        let first = t.candidates()[0].clone();
        t.run(Action::Convert);
        assert_eq!(t.run(Action::Type('p')), (true, work(&first, "p")));
        assert_eq!(t.step, Step::Typing);
    }

    #[test]
    fn a_full_stop_inserts_the_shown_word_and_a_myanmar_full_stop() {
        let mut t = TestEngine::new("stop");
        assert_eq!(t.type_text("."), work(".", ""));
        assert_eq!(t.type_text("tal."), work("တယ်။", ""));
        t.type_text("nay");
        let second = t.candidates()[1].clone();
        t.run(Action::Convert);
        t.run(Action::Next);
        assert_eq!(t.type_text("."), work(&format!("{second}။"), ""));
    }

    #[test]
    fn a_part_word_is_shown_with_the_rest_of_the_latin() {
        let mut t = TestEngine::new("part");
        t.type_text("kyayzutinpartal");
        let count = t.candidates().len();
        let mut shown = t.run(Action::Focus);
        let mut found = false;
        for _ in 0..count {
            if shown == (true, word("ကျေးဇူးtinpartal", "ကျေးဇူး")) {
                found = true;
                break;
            }
            shown = t.run(Action::Next);
        }
        assert!(found);
        assert_eq!(t.run(Action::Accept), (true, work("ကျေးဇူး", "tinpartal")));
        assert!(composing(&t.engine));
    }

    #[test]
    fn a_shortcut_inserts_what_is_shown_and_lets_the_key_through() {
        let mut t = TestEngine::new("shortcut");
        t.type_text("par");
        assert_eq!(t.run(Action::InsertThenPass), (false, work("par", "")));
        t.type_text("par");
        let first = t.candidates()[0].clone();
        t.run(Action::Convert);
        assert_eq!(t.run(Action::InsertThenPass), (false, work(&first, "")));
        assert_eq!(t.step, Step::Typing);
    }

    #[test]
    fn a_myanmar_digit_is_typed_after_what_is_shown() {
        let mut t = TestEngine::new("digit");
        assert_eq!(t.run(Action::Digit('၂')), (true, work("၂", "")));
        t.type_text("nay");
        let first = t.candidates()[0].clone();
        assert_eq!(t.run(Action::Digit('၁')), (true, work("nay၁", "")));
        t.type_text("nay");
        t.run(Action::Convert);
        assert_eq!(
            t.run(Action::Digit('၀')),
            (true, work(&format!("{first}၀"), ""))
        );
        assert_eq!(t.step, Step::Typing);
        assert!(!composing(&t.engine));
    }

    #[test]
    fn keys_that_do_nothing_are_still_eaten_or_passed() {
        let mut t = TestEngine::new("nothing");
        assert_eq!(t.run(Action::Pass), (false, None));
        assert_eq!(t.run(Action::Eat), (true, None));
    }
}
