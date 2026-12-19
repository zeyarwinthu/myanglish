const ASAT: char = '\u{103A}';
const DOT_BELOW: char = '\u{1037}';
const YA: char = '\u{101A}';
const WA: char = '\u{101D}';

pub fn is_consonant(c: char) -> bool {
    ('\u{1000}'..='\u{1021}').contains(&c)
}

pub fn is_medial(c: char) -> bool {
    ('\u{103B}'..='\u{103E}').contains(&c)
}

pub fn is_myanmar_letter(c: char) -> bool {
    matches!(c, '\u{1000}'..='\u{103F}' | '\u{104C}'..='\u{104F}' | '\u{1050}'..='\u{109F}')
}

pub fn to_myanmar_digits(text: &str) -> String {
    text.chars()
        .map(|c| match c.to_digit(10) {
            Some(digit) if c.is_ascii_digit() => char::from_u32(0x1040 + digit).unwrap_or(c),
            _ => c,
        })
        .collect()
}

pub fn is_closed_syllable(s: &str) -> bool {
    let chars: Vec<char> = s.chars().collect();
    chars.iter().enumerate().skip(1).any(|(i, &c)| {
        is_consonant(c)
            && !matches!(c, YA | WA)
            && chars
                .get(i + 1..)
                .and_then(|rest| rest.iter().find(|&&r| r != DOT_BELOW))
                == Some(&ASAT)
    })
}

pub fn sort_medials(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut run: Vec<char> = Vec::new();
    for c in s.chars() {
        if is_medial(c) {
            run.push(c);
        } else {
            run.sort_unstable();
            out.extend(run.drain(..));
            out.push(c);
        }
    }
    run.sort_unstable();
    out.extend(run.drain(..));
    out
}

fn is_base(c: char) -> bool {
    ('\u{1000}'..='\u{102A}').contains(&c)
        || c == '\u{103F}'
        || ('\u{1040}'..='\u{104F}').contains(&c)
}

fn mark_rank(c: char) -> Option<u8> {
    match c {
        '\u{103B}' => Some(1),
        '\u{103C}' => Some(2),
        '\u{103D}' => Some(3),
        '\u{103E}' => Some(4),
        '\u{1031}' => Some(5),
        '\u{102D}' | '\u{102E}' | '\u{1032}' => Some(6),
        '\u{102F}' | '\u{1030}' => Some(7),
        '\u{102B}' | '\u{102C}' => Some(8),
        '\u{1036}' => Some(9),
        '\u{1037}' => Some(10),
        '\u{103A}' | '\u{1039}' => Some(11),
        '\u{1038}' => Some(12),
        _ => None,
    }
}

pub fn is_storage_order(s: &str) -> bool {
    let mut last: Option<u8> = None;
    let mut prev: Option<char> = None;
    for c in s.chars() {
        if c.is_ascii() {
            last = None;
        } else if is_base(c) || (c == ASAT && prev.is_some_and(is_consonant)) {
            last = Some(0);
        } else if c == DOT_BELOW && prev == Some(ASAT) {
            return false;
        } else {
            let Some(rank) = mark_rank(c) else {
                return false;
            };
            match last {
                Some(before) if rank >= before => last = Some(rank),
                _ => return false,
            }
        }
        prev = Some(c);
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_digits_and_finds_letters() {
        assert_eq!(to_myanmar_digits("lar 2025!"), "lar ၂၀၂၅!");
        assert_eq!(to_myanmar_digits("၁၂"), "၁၂");
        assert!(is_myanmar_letter('က'));
        assert!(is_myanmar_letter('ာ'));
        assert!(!is_myanmar_letter('၁'));
        assert!(!is_myanmar_letter('။'));
        assert!(!is_myanmar_letter('a'));
    }

    #[test]
    fn finds_closed_syllables() {
        for closed in ["မင်", "မင်း", "မင့်", "ချစ်"] {
            assert!(is_closed_syllable(closed), "{closed}");
        }
        for open in ["မီ", "ဂ", "ကျော်", "ဘယ်", "စဝ်", "င", "", "်"]
        {
            assert!(!is_closed_syllable(open), "{open}");
        }
    }

    #[test]
    fn medials_are_sorted_into_storage_order() {
        assert_eq!(sort_medials("မှွန်"), "မွှန်");
        assert_eq!(sort_medials("ကျွ"), "ကျွ");
    }

    #[test]
    fn storage_order_accepts_correct_text() {
        for s in [
            "မင်္ဂလာပါ",
            "ကျောင်း",
            "ရွှေ",
            "ကြည့်",
            "စောင့်",
            "လုံး",
            "ကျွန်ုပ်",
            "ယောက်ျား",
            "abc 123",
        ] {
            assert!(is_storage_order(s), "{s}");
        }
    }

    #[test]
    fn storage_order_rejects_wrong_text() {
        assert!(!is_storage_order("\u{1031}\u{1000}"));
        assert!(!is_storage_order("\u{1000}\u{102C}\u{1031}"));
        assert!(!is_storage_order("\u{1000}\u{103A}\u{1037}"));
        assert!(!is_storage_order("\u{1000}\u{103E}\u{103B}"));
        assert!(!is_storage_order("\u{1000}\u{1060}"));
    }
}
