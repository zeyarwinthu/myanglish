use std::path::PathBuf;

use engine::myanmar::is_storage_order;
use engine::rules::Variants;
use engine::spec::Spec;

fn spec_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../spec")
}

#[test]
fn spec_and_rules_load() {
    let spec = Spec::load(&spec_dir()).unwrap();
    let variants = Variants::load(&spec_dir(), &spec).unwrap();
    assert!(spec.is_onset(""));
    assert!(spec.is_onset("ky"));
    assert!(spec.is_rime("ar"));
    assert!(!variants.onset("j").is_empty());
    assert!(!variants.syllable("de").is_empty());
}

#[test]
fn spec_spellings_are_in_storage_order() {
    let spec = Spec::load(&spec_dir()).unwrap();
    for spelling in spec.all_spellings() {
        assert!(is_storage_order(spelling), "{spelling}");
    }
}

#[test]
fn every_onset_and_rime_composes_in_storage_order() {
    let spec = Spec::load(&spec_dir()).unwrap();
    let rimes: Vec<&str> = spec.rime_keys().collect();
    for onset in spec.onset_keys() {
        for rime in &rimes {
            if let Some(spelling) = spec.compose(onset, rime) {
                assert!(is_storage_order(&spelling), "{onset}+{rime} = {spelling}");
            }
        }
    }
    assert_eq!(spec.compose("dy", "ar").as_deref(), Some("ဒြာ"));
    assert_eq!(spec.compose("y", "aukkyar").as_deref(), Some("ရောက်ျာ"));
    assert_eq!(spec.compose("ky", "unote").as_deref(), Some("ကျွန်ုပ်"));
}

#[test]
fn composes_common_syllables() {
    let spec = Spec::load(&spec_dir()).unwrap();
    let cases = [
        ("p", "ar", "ပါ"),
        ("l", "ar", "လာ"),
        ("m", "in", "မင်"),
        ("ky", "aung", "ကျောင်"),
        ("d", "aw", "ဒေါ"),
        ("", "ein", "အိန်"),
        ("shw", "ay", "ရွှေ"),
        ("thw", "ar", "သွာ"),
    ];
    for (onset, rime, expected) in cases {
        assert_eq!(
            spec.compose(onset, rime).as_deref(),
            Some(expected),
            "{onset}+{rime}"
        );
        assert!(is_storage_order(expected));
    }
    assert_eq!(
        spec.spellings("l", "ar").first().map(String::as_str),
        Some("လာ")
    );
    assert_eq!(
        spec.spellings("sh", "ay").first().map(String::as_str),
        Some("ရှေ့")
    );
}
