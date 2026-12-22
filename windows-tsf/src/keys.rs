use windows::Win32::UI::Input::KeyboardAndMouse::{
    VIRTUAL_KEY, VK_0, VK_1, VK_9, VK_A, VK_BACK, VK_CAPITAL, VK_CONTROL, VK_DELETE, VK_DOWN,
    VK_END, VK_ESCAPE, VK_HOME, VK_INSERT, VK_LCONTROL, VK_LEFT, VK_LMENU, VK_LSHIFT, VK_LWIN,
    VK_MENU, VK_NEXT, VK_NUMLOCK, VK_NUMPAD0, VK_NUMPAD9, VK_OEM_7, VK_OEM_COMMA, VK_OEM_PERIOD,
    VK_PRIOR, VK_RCONTROL, VK_RETURN, VK_RIGHT, VK_RMENU, VK_RSHIFT, VK_RWIN, VK_SCROLL, VK_SHIFT,
    VK_SPACE, VK_TAB, VK_UP, VK_Z,
};

pub const PAGE_SIZE: usize = 9;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Step {
    #[default]
    Typing,
    Word,
    List,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Options {
    pub predictions: bool,
    pub myanmar_punctuation: bool,
    pub myanmar_digits: bool,
    pub syllable_space: bool,
}

impl Default for Options {
    fn default() -> Options {
        Options {
            predictions: true,
            myanmar_punctuation: true,
            myanmar_digits: false,
            syllable_space: true,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Key {
    pub vk: VIRTUAL_KEY,
    pub shift: bool,
    pub ctrl: bool,
    pub alt: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Pass,
    Type(char),
    Convert,
    Focus,
    Next,
    Previous,
    Pick(usize),
    Digit(char),
    Accept,
    AcceptLatin,
    Escape,
    Backspace,
    Eat,
    InsertThenPass,
}

pub fn decide(key: Key, step: Option<Step>, options: Options) -> Action {
    if is_modifier(key.vk) {
        return Action::Pass;
    }
    let Some(step) = step else {
        if let Some(ch) = myanmar_digit(key, options) {
            return Action::Digit(ch);
        }
        return match typed(key, options) {
            Some('\'') | None => Action::Pass,
            Some(ch) => Action::Type(ch),
        };
    };
    if key.ctrl || key.alt {
        return Action::InsertThenPass;
    }
    if let Some(ch) = typed(key, options) {
        return Action::Type(ch);
    }
    if step == Step::List
        && let Some(n) = digit(key)
    {
        return Action::Pick(n);
    }
    if let Some(ch) = myanmar_digit(key, options) {
        return Action::Digit(ch);
    }
    let predictions = options.predictions;
    let syllables = options.syllable_space;
    match (key.vk, step) {
        (VK_RETURN, Step::Typing) if !syllables || key.shift => Action::AcceptLatin,
        (VK_RETURN, _) => Action::Accept,
        (VK_ESCAPE, _) => Action::Escape,
        (VK_BACK, _) => Action::Backspace,
        (VK_LEFT | VK_RIGHT | VK_HOME | VK_END | VK_DELETE | VK_PRIOR | VK_NEXT | VK_INSERT, _) => {
            Action::Eat
        }
        (VK_SPACE, Step::Typing) if syllables => Action::Type(' '),
        (VK_SPACE, Step::Typing) => Action::Convert,
        (VK_DOWN | VK_UP | VK_TAB, Step::Typing) if predictions => Action::Focus,
        (VK_DOWN | VK_UP, Step::Typing) => Action::Convert,
        (VK_SPACE | VK_DOWN, Step::Word) => Action::Next,
        (VK_UP, Step::Word) => Action::Previous,
        (VK_SPACE | VK_TAB, Step::List) if key.shift => Action::Previous,
        (VK_SPACE | VK_DOWN | VK_TAB, Step::List) => Action::Next,
        (VK_UP, Step::List) => Action::Previous,
        _ => Action::InsertThenPass,
    }
}

pub fn pick_index(selected: usize, digit: usize, len: usize) -> Option<usize> {
    if !(1..=PAGE_SIZE).contains(&digit) {
        return None;
    }
    let index = selected / PAGE_SIZE * PAGE_SIZE + digit - 1;
    (index < len).then_some(index)
}

pub fn step_index(selected: usize, len: usize, forward: bool) -> usize {
    let Some(last) = len.checked_sub(1) else {
        return 0;
    };
    match (forward, selected) {
        (true, s) if s >= last => 0,
        (true, s) => s + 1,
        (false, 0) => last,
        (false, s) => s.min(len) - 1,
    }
}

#[derive(Debug, Default)]
pub struct ShiftTap {
    held: bool,
    armed: bool,
}

impl ShiftTap {
    pub fn key_down(&mut self, key: Key) {
        if !is_shift(key.vk) {
            self.armed = false;
        } else if !self.held {
            self.held = true;
            self.armed = !key.ctrl && !key.alt;
        }
    }

    pub fn key_up(&mut self, key: Key) -> bool {
        if !is_shift(key.vk) {
            return false;
        }
        let tap = self.armed;
        self.held = false;
        self.armed = false;
        tap
    }
}

fn typed(key: Key, options: Options) -> Option<char> {
    if key.ctrl || key.alt {
        return None;
    }
    let vk = key.vk.0;
    if (VK_A.0..=VK_Z.0).contains(&vk) {
        return u8::try_from(vk)
            .ok()
            .map(|b| char::from(b).to_ascii_lowercase());
    }
    if key.shift {
        return None;
    }
    match key.vk {
        VK_OEM_7 => Some('\''),
        VK_OEM_PERIOD if options.myanmar_punctuation => Some('.'),
        VK_OEM_COMMA if options.myanmar_punctuation => Some(','),
        _ => None,
    }
}

fn digit(key: Key) -> Option<usize> {
    let vk = key.vk.0;
    (!key.shift && (VK_1.0..=VK_9.0).contains(&vk)).then(|| usize::from(vk - VK_0.0))
}

fn myanmar_digit(key: Key, options: Options) -> Option<char> {
    if !options.myanmar_digits || key.shift || key.ctrl || key.alt {
        return None;
    }
    let vk = key.vk.0;
    let n = if (VK_0.0..=VK_9.0).contains(&vk) {
        vk - VK_0.0
    } else if (VK_NUMPAD0.0..=VK_NUMPAD9.0).contains(&vk) {
        vk - VK_NUMPAD0.0
    } else {
        return None;
    };
    char::from_u32(0x1040 + u32::from(n))
}

fn is_shift(vk: VIRTUAL_KEY) -> bool {
    matches!(vk, VK_SHIFT | VK_LSHIFT | VK_RSHIFT)
}

fn is_modifier(vk: VIRTUAL_KEY) -> bool {
    is_shift(vk)
        || matches!(
            vk,
            VK_CONTROL
                | VK_LCONTROL
                | VK_RCONTROL
                | VK_MENU
                | VK_LMENU
                | VK_RMENU
                | VK_LWIN
                | VK_RWIN
                | VK_CAPITAL
                | VK_NUMLOCK
                | VK_SCROLL
        )
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::UI::Input::KeyboardAndMouse::{VK_F, VK_F5, VK_OEM_MINUS, VK_S};

    const IN_A_WORD: [Option<Step>; 3] = [Some(Step::Typing), Some(Step::Word), Some(Step::List)];

    fn with(predictions: bool) -> Options {
        Options {
            predictions,
            ..Options::default()
        }
    }

    fn convert_mode(predictions: bool) -> Options {
        Options {
            syllable_space: false,
            ..with(predictions)
        }
    }

    fn key(vk: VIRTUAL_KEY) -> Key {
        Key {
            vk,
            ..Key::default()
        }
    }

    fn shifted(vk: VIRTUAL_KEY) -> Key {
        Key {
            shift: true,
            ..key(vk)
        }
    }

    fn ctrl(vk: VIRTUAL_KEY) -> Key {
        Key {
            ctrl: true,
            ..key(vk)
        }
    }

    fn alt(vk: VIRTUAL_KEY) -> Key {
        Key {
            alt: true,
            ..key(vk)
        }
    }

    #[test]
    fn letters_start_and_extend_a_word_in_lowercase() {
        for step in IN_A_WORD.into_iter().chain([None]) {
            assert_eq!(decide(key(VK_A), step, with(true)), Action::Type('a'));
            assert_eq!(decide(key(VK_Z), step, with(true)), Action::Type('z'));
            assert_eq!(decide(shifted(VK_A), step, with(true)), Action::Type('a'));
        }
    }

    #[test]
    fn an_apostrophe_only_goes_into_a_word() {
        assert_eq!(decide(key(VK_OEM_7), None, with(true)), Action::Pass);
        assert_eq!(decide(shifted(VK_OEM_7), None, with(true)), Action::Pass);
        for step in IN_A_WORD {
            assert_eq!(decide(key(VK_OEM_7), step, with(true)), Action::Type('\''));
            assert_eq!(
                decide(shifted(VK_OEM_7), step, with(true)),
                Action::InsertThenPass
            );
        }
    }

    #[test]
    fn full_stop_and_comma_go_to_the_engine() {
        for step in IN_A_WORD.into_iter().chain([None]) {
            assert_eq!(
                decide(key(VK_OEM_PERIOD), step, with(true)),
                Action::Type('.')
            );
            assert_eq!(
                decide(key(VK_OEM_COMMA), step, with(true)),
                Action::Type(',')
            );
        }
        assert_eq!(
            decide(shifted(VK_OEM_PERIOD), None, with(true)),
            Action::Pass
        );
        assert_eq!(
            decide(shifted(VK_OEM_PERIOD), Some(Step::Word), with(true)),
            Action::InsertThenPass
        );
    }

    #[test]
    fn esc_and_backspace_act_on_the_word_in_every_step() {
        for (vk, action) in [(VK_ESCAPE, Action::Escape), (VK_BACK, Action::Backspace)] {
            for step in IN_A_WORD {
                assert_eq!(decide(key(vk), step, with(true)), action, "{vk:?} {step:?}");
                assert_eq!(
                    decide(shifted(vk), step, with(false)),
                    action,
                    "{vk:?} {step:?}"
                );
            }
            assert_eq!(decide(key(vk), None, with(true)), Action::Pass, "{vk:?}");
        }
    }

    #[test]
    fn enter_inserts_word_one_and_shift_enter_the_latin() {
        let typing = Some(Step::Typing);
        let convert = convert_mode(true);
        assert_eq!(decide(key(VK_RETURN), typing, with(true)), Action::Accept);
        assert_eq!(
            decide(shifted(VK_RETURN), typing, with(false)),
            Action::AcceptLatin
        );
        assert_eq!(decide(key(VK_RETURN), typing, convert), Action::AcceptLatin);
        assert_eq!(
            decide(shifted(VK_RETURN), typing, convert),
            Action::AcceptLatin
        );
        for step in [Some(Step::Word), Some(Step::List)] {
            for options in [with(true), with(false), convert] {
                assert_eq!(decide(key(VK_RETURN), step, options), Action::Accept);
                assert_eq!(decide(shifted(VK_RETURN), step, options), Action::Accept);
            }
        }
        assert_eq!(decide(key(VK_RETURN), None, with(true)), Action::Pass);
        assert_eq!(decide(key(VK_RETURN), None, convert), Action::Pass);
    }

    #[test]
    fn space_is_a_syllable_break_while_typing() {
        let typing = Some(Step::Typing);
        for predictions in [true, false] {
            let options = with(predictions);
            assert_eq!(decide(key(VK_SPACE), typing, options), Action::Type(' '));
            assert_eq!(
                decide(shifted(VK_SPACE), typing, options),
                Action::Type(' ')
            );
            assert_eq!(
                decide(key(VK_SPACE), Some(Step::Word), options),
                Action::Next
            );
            assert_eq!(
                decide(key(VK_SPACE), Some(Step::List), options),
                Action::Next
            );
            assert_eq!(
                decide(shifted(VK_SPACE), Some(Step::List), options),
                Action::Previous
            );
            assert_eq!(decide(key(VK_SPACE), None, options), Action::Pass);
            assert_eq!(
                decide(ctrl(VK_SPACE), typing, options),
                Action::InsertThenPass
            );
        }
        assert_eq!(decide(key(VK_TAB), typing, with(true)), Action::Focus);
        assert_eq!(decide(key(VK_DOWN), typing, with(false)), Action::Convert);
    }

    #[test]
    fn in_convert_mode_space_shows_word_one_then_opens_the_list_then_steps() {
        let typing = Some(Step::Typing);
        let word = Some(Step::Word);
        let list = Some(Step::List);
        for predictions in [true, false] {
            let with = convert_mode;
            assert_eq!(
                decide(key(VK_SPACE), typing, with(predictions)),
                Action::Convert
            );
            assert_eq!(
                decide(shifted(VK_SPACE), typing, with(predictions)),
                Action::Convert
            );
            assert_eq!(decide(key(VK_SPACE), word, with(predictions)), Action::Next);
            assert_eq!(
                decide(shifted(VK_SPACE), word, with(predictions)),
                Action::Next
            );
            assert_eq!(decide(key(VK_DOWN), word, with(predictions)), Action::Next);
            assert_eq!(
                decide(key(VK_UP), word, with(predictions)),
                Action::Previous
            );
            assert_eq!(
                decide(key(VK_TAB), word, with(predictions)),
                Action::InsertThenPass
            );
            for k in [key(VK_SPACE), key(VK_DOWN), key(VK_TAB)] {
                assert_eq!(decide(k, list, with(predictions)), Action::Next, "{k:?}");
            }
            for k in [shifted(VK_SPACE), key(VK_UP), shifted(VK_TAB)] {
                assert_eq!(
                    decide(k, list, with(predictions)),
                    Action::Previous,
                    "{k:?}"
                );
            }
            assert_eq!(decide(key(VK_SPACE), None, with(predictions)), Action::Pass);
        }
    }

    #[test]
    fn tab_and_the_arrows_enter_the_prediction_list() {
        let typing = Some(Step::Typing);
        for k in [key(VK_TAB), shifted(VK_TAB), key(VK_DOWN), key(VK_UP)] {
            assert_eq!(decide(k, typing, with(true)), Action::Focus, "{k:?}");
            assert_eq!(decide(k, None, with(true)), Action::Pass, "{k:?}");
        }
        assert_eq!(decide(key(VK_DOWN), typing, with(false)), Action::Convert);
        assert_eq!(decide(key(VK_UP), typing, with(false)), Action::Convert);
        assert_eq!(
            decide(key(VK_TAB), typing, with(false)),
            Action::InsertThenPass
        );
        assert_eq!(
            decide(shifted(VK_TAB), typing, with(false)),
            Action::InsertThenPass
        );
    }

    #[test]
    fn digits_pick_only_while_the_list_is_open() {
        for predictions in [true, false] {
            assert_eq!(
                decide(key(VK_1), Some(Step::List), with(predictions)),
                Action::Pick(1)
            );
            assert_eq!(
                decide(key(VK_9), Some(Step::List), with(predictions)),
                Action::Pick(9)
            );
            for step in [Some(Step::Typing), Some(Step::Word)] {
                assert_eq!(
                    decide(key(VK_1), step, with(predictions)),
                    Action::InsertThenPass
                );
            }
            assert_eq!(decide(key(VK_1), None, with(predictions)), Action::Pass);
        }
    }

    #[test]
    fn latin_punctuation_types_full_stop_and_comma_as_they_are() {
        let latin = Options {
            myanmar_punctuation: false,
            ..Options::default()
        };
        for vk in [VK_OEM_PERIOD, VK_OEM_COMMA] {
            assert_eq!(decide(key(vk), None, latin), Action::Pass, "{vk:?}");
            for step in IN_A_WORD {
                assert_eq!(decide(key(vk), step, latin), Action::InsertThenPass);
            }
        }
        assert_eq!(
            decide(key(VK_OEM_7), Some(Step::Word), latin),
            Action::Type('\'')
        );
    }

    #[test]
    fn myanmar_digits_are_typed_when_set() {
        let myanmar = Options {
            myanmar_digits: true,
            ..Options::default()
        };
        assert_eq!(decide(key(VK_0), None, myanmar), Action::Digit('၀'));
        assert_eq!(decide(key(VK_9), None, myanmar), Action::Digit('၉'));
        assert_eq!(
            decide(key(VIRTUAL_KEY(VK_NUMPAD0.0 + 5)), None, myanmar),
            Action::Digit('၅')
        );
        for step in [Some(Step::Typing), Some(Step::Word)] {
            assert_eq!(decide(key(VK_1), step, myanmar), Action::Digit('၁'));
        }
        let list = Some(Step::List);
        assert_eq!(decide(key(VK_1), list, myanmar), Action::Pick(1));
        assert_eq!(decide(key(VK_0), list, myanmar), Action::Digit('၀'));
        assert_eq!(decide(shifted(VK_1), None, myanmar), Action::Pass);
        assert_eq!(decide(ctrl(VK_1), None, myanmar), Action::Pass);
        assert_eq!(
            decide(ctrl(VK_1), Some(Step::Typing), myanmar),
            Action::InsertThenPass
        );

        let latin = Options::default();
        assert_eq!(decide(key(VK_0), None, latin), Action::Pass);
        assert_eq!(decide(key(VK_NUMPAD9), None, latin), Action::Pass);
        assert_eq!(
            decide(key(VK_0), Some(Step::Typing), latin),
            Action::InsertThenPass
        );
    }

    #[test]
    fn the_cursor_cannot_leave_the_word() {
        for vk in [
            VK_LEFT, VK_RIGHT, VK_HOME, VK_END, VK_DELETE, VK_PRIOR, VK_NEXT, VK_INSERT,
        ] {
            for step in IN_A_WORD {
                assert_eq!(decide(key(vk), step, with(true)), Action::Eat, "{vk:?}");
            }
            assert_eq!(decide(key(vk), None, with(true)), Action::Pass, "{vk:?}");
        }
    }

    #[test]
    fn shortcuts_and_other_keys_insert_what_is_shown_first() {
        for k in [
            ctrl(VK_S),
            alt(VK_F),
            ctrl(VK_SPACE),
            ctrl(VK_TAB),
            key(VK_F5),
            key(VK_0),
            key(VK_OEM_MINUS),
            shifted(VK_1),
        ] {
            for predictions in [true, false] {
                for step in IN_A_WORD {
                    assert_eq!(
                        decide(k, step, with(predictions)),
                        Action::InsertThenPass,
                        "{k:?} {step:?}"
                    );
                }
                assert_eq!(decide(k, None, with(predictions)), Action::Pass, "{k:?}");
            }
        }
    }

    #[test]
    fn modifier_keys_always_pass() {
        for vk in [
            VK_SHIFT, VK_LSHIFT, VK_CONTROL, VK_RMENU, VK_LWIN, VK_CAPITAL,
        ] {
            for step in IN_A_WORD.into_iter().chain([None]) {
                assert_eq!(decide(key(vk), step, with(true)), Action::Pass, "{vk:?}");
                assert_eq!(decide(ctrl(vk), step, with(true)), Action::Pass, "{vk:?}");
            }
        }
    }

    #[test]
    fn digits_pick_from_the_page_of_the_selection() {
        assert_eq!(pick_index(0, 1, 20), Some(0));
        assert_eq!(pick_index(0, 9, 20), Some(8));
        assert_eq!(pick_index(8, 1, 20), Some(0));
        assert_eq!(pick_index(9, 1, 20), Some(9));
        assert_eq!(pick_index(12, 3, 20), Some(11));
        assert_eq!(pick_index(18, 2, 20), Some(19));
        assert_eq!(pick_index(18, 3, 20), None);
        assert_eq!(pick_index(0, 1, 0), None);
        assert_eq!(pick_index(0, 0, 20), None);
        assert_eq!(pick_index(0, 10, 20), None);
    }

    #[test]
    fn stepping_through_the_list_wraps_around() {
        assert_eq!(step_index(0, 3, true), 1);
        assert_eq!(step_index(1, 3, true), 2);
        assert_eq!(step_index(2, 3, true), 0);
        assert_eq!(step_index(0, 3, false), 2);
        assert_eq!(step_index(2, 3, false), 1);
        assert_eq!(step_index(0, 1, true), 0);
        assert_eq!(step_index(0, 1, false), 0);
        assert_eq!(step_index(0, 0, true), 0);
        assert_eq!(step_index(0, 0, false), 0);
        assert_eq!(step_index(7, 3, true), 0);
        assert_eq!(step_index(7, 3, false), 2);
    }

    #[test]
    fn a_shift_tap_toggles() {
        let mut tap = ShiftTap::default();
        tap.key_down(key(VK_SHIFT));
        tap.key_down(shifted(VK_SHIFT));
        assert!(tap.key_up(key(VK_SHIFT)));
        assert!(!tap.key_up(key(VK_SHIFT)));
    }

    #[test]
    fn shift_used_with_another_key_does_not_toggle() {
        let mut tap = ShiftTap::default();
        tap.key_down(key(VK_SHIFT));
        tap.key_down(shifted(VK_A));
        assert!(!tap.key_up(shifted(VK_A)));
        assert!(!tap.key_up(key(VK_SHIFT)));

        tap.key_down(key(VK_CONTROL));
        tap.key_down(ctrl(VK_SHIFT));
        assert!(!tap.key_up(ctrl(VK_SHIFT)));

        tap.key_down(key(VK_SHIFT));
        tap.key_down(shifted(VK_CONTROL));
        assert!(!tap.key_up(key(VK_SHIFT)));

        tap.key_down(key(VK_RSHIFT));
        assert!(tap.key_up(key(VK_RSHIFT)));
    }
}
