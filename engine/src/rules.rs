use std::collections::HashMap;
use std::path::Path;

use serde::Deserialize;

use crate::error::{EngineError, read_file};
use crate::spec::Spec;

pub const VARIANT_RULES_FILE: &str = "variant-rules.toml";

#[derive(Clone, Copy, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Scoring {
    pub lambda: f64,
    pub fallback_penalty: f64,
    pub raw_letter_penalty: f64,
    pub user_weight: f64,
    pub pair_weight: f64,
    pub syllable_weight: f64,
    pub vowel_start_penalty: f64,
    pub prefix_penalty: f64,
    #[serde(default)]
    pub(crate) piece_penalty: f64,
    #[serde(default)]
    pub(crate) fallback_share: f64,
    #[serde(default)]
    pub(crate) own_key_margin: f64,
    #[serde(default)]
    pub(crate) spoken_key_penalty: f64,
    #[serde(default)]
    pub(crate) end_weight: f64,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
enum Scope {
    Onset,
    Rime,
    Syllable,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RuleDef {
    scope: Scope,
    variants: Vec<String>,
    #[serde(default)]
    canonical: Option<String>,
    penalty: f64,
    #[serde(default, rename = "note")]
    _note: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RulesFile {
    scoring: Scoring,
    #[serde(default)]
    rule: Vec<RuleDef>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Alt {
    pub key: String,
    pub penalty: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SyllableAlt {
    pub onset: String,
    pub rime: String,
    pub penalty: f64,
}

#[derive(Debug)]
pub struct Variants {
    pub scoring: Scoring,
    onsets: HashMap<String, Vec<Alt>>,
    rimes: HashMap<String, Vec<Alt>>,
    syllables: HashMap<String, Vec<SyllableAlt>>,
}

impl Variants {
    pub fn load(spec_dir: &Path, spec: &Spec) -> Result<Variants, EngineError> {
        let path = spec_dir.join(VARIANT_RULES_FILE);
        let text = read_file(&path)?;
        Variants::parse(&text, spec).map_err(|message| EngineError::Rules { path, message })
    }

    pub fn parse(text: &str, spec: &Spec) -> Result<Variants, String> {
        let file: RulesFile = toml::from_str(text).map_err(|e| e.to_string())?;
        check_scoring(&file.scoring)?;
        let mut variants = Variants {
            scoring: file.scoring,
            onsets: HashMap::new(),
            rimes: HashMap::new(),
            syllables: HashMap::new(),
        };
        for key in spec.onset_keys() {
            add_alt(&mut variants.onsets, key, key, 0.0);
        }
        for key in spec.rime_keys() {
            add_alt(&mut variants.rimes, key, key, 0.0);
        }
        for (index, rule) in file.rule.iter().enumerate() {
            variants
                .add_rule(rule, spec)
                .map_err(|message| format!("rule {}: {}", index + 1, message))?;
        }
        variants.add_wa_hswe_onsets(spec);
        Ok(variants)
    }

    fn add_rule(&mut self, rule: &RuleDef, spec: &Spec) -> Result<(), String> {
        if !rule.penalty.is_finite() || rule.penalty < 0.0 {
            return Err("penalty must be 0 or more".to_string());
        }
        for v in rule.variants.iter().chain(rule.canonical.iter()) {
            if v.is_empty() || !v.chars().all(|c| c.is_ascii_lowercase()) {
                return Err(format!("{v:?} must be lowercase a-z"));
            }
        }
        let is_canonical = |key: &str| match rule.scope {
            Scope::Onset => spec.is_onset(key),
            Scope::Rime => spec.is_rime(key),
            Scope::Syllable => !spec.split_syllable(key).is_empty(),
        };
        let mut pairs: Vec<(&str, &str)> = Vec::new();
        match &rule.canonical {
            Some(canonical) => {
                if !is_canonical(canonical) {
                    return Err(format!("{canonical:?} is not a canonical key"));
                }
                if rule.variants.is_empty() {
                    return Err("needs at least one variant".to_string());
                }
                for typed in &rule.variants {
                    if typed != canonical {
                        pairs.push((typed, canonical));
                    }
                }
            }
            None => {
                if rule.variants.len() < 2 {
                    return Err("needs at least two variants".to_string());
                }
                if !rule.variants.iter().any(|v| is_canonical(v)) {
                    return Err("no variant is a canonical key".to_string());
                }
                for typed in &rule.variants {
                    for target in &rule.variants {
                        if typed != target && is_canonical(target) {
                            pairs.push((typed, target));
                        }
                    }
                }
            }
        }
        for (typed, target) in pairs {
            match rule.scope {
                Scope::Onset => add_alt(&mut self.onsets, typed, target, rule.penalty),
                Scope::Rime => add_alt(&mut self.rimes, typed, target, rule.penalty),
                Scope::Syllable => {
                    for (onset, rime) in spec.split_syllable(target) {
                        add_syllable_alt(&mut self.syllables, typed, onset, rime, rule.penalty);
                    }
                }
            }
        }
        Ok(())
    }

    fn add_wa_hswe_onsets(&mut self, spec: &Spec) {
        let mut extra: Vec<(String, String, f64)> = Vec::new();
        for (typed, alts) in &self.onsets {
            if typed.is_empty() || typed.ends_with('w') {
                continue;
            }
            for alt in alts {
                if alt.key.is_empty() || alt.key.ends_with('w') {
                    continue;
                }
                let key = format!("{}w", alt.key);
                if spec.is_onset(&key) {
                    extra.push((format!("{typed}w"), key, alt.penalty));
                }
            }
        }
        for (typed, key, penalty) in extra {
            add_alt(&mut self.onsets, &typed, &key, penalty);
        }
    }

    pub fn onset(&self, typed: &str) -> &[Alt] {
        self.onsets.get(typed).map(Vec::as_slice).unwrap_or(&[])
    }

    pub fn rime(&self, typed: &str) -> &[Alt] {
        self.rimes.get(typed).map(Vec::as_slice).unwrap_or(&[])
    }

    pub fn syllable(&self, typed: &str) -> &[SyllableAlt] {
        self.syllables.get(typed).map(Vec::as_slice).unwrap_or(&[])
    }

    pub fn max_onset_len(&self) -> usize {
        self.onsets.keys().map(String::len).max().unwrap_or(0)
    }

    pub fn max_rime_len(&self) -> usize {
        self.rimes.keys().map(String::len).max().unwrap_or(0)
    }

    pub fn max_syllable_len(&self) -> usize {
        self.syllables.keys().map(String::len).max().unwrap_or(0)
    }
}

fn check_scoring(scoring: &Scoring) -> Result<(), String> {
    let values = [
        ("lambda", scoring.lambda),
        ("fallback_penalty", scoring.fallback_penalty),
        ("raw_letter_penalty", scoring.raw_letter_penalty),
        ("user_weight", scoring.user_weight),
        ("pair_weight", scoring.pair_weight),
        ("syllable_weight", scoring.syllable_weight),
        ("vowel_start_penalty", scoring.vowel_start_penalty),
        ("prefix_penalty", scoring.prefix_penalty),
        ("piece_penalty", scoring.piece_penalty),
        ("fallback_share", scoring.fallback_share),
        ("own_key_margin", scoring.own_key_margin),
        ("spoken_key_penalty", scoring.spoken_key_penalty),
        ("end_weight", scoring.end_weight),
    ];
    for (name, value) in values {
        if !value.is_finite() || value < 0.0 {
            return Err(format!("scoring.{name} must be 0 or more"));
        }
    }
    if scoring.pair_weight >= 1.0 {
        return Err("scoring.pair_weight must be below 1".to_string());
    }
    Ok(())
}

fn add_alt(map: &mut HashMap<String, Vec<Alt>>, typed: &str, key: &str, penalty: f64) {
    let alts = map.entry(typed.to_string()).or_default();
    if let Some(alt) = alts.iter_mut().find(|a| a.key == key) {
        alt.penalty = alt.penalty.min(penalty);
    } else {
        alts.push(Alt {
            key: key.to_string(),
            penalty,
        });
    }
}

fn add_syllable_alt(
    map: &mut HashMap<String, Vec<SyllableAlt>>,
    typed: &str,
    onset: String,
    rime: String,
    penalty: f64,
) {
    let alts = map.entry(typed.to_string()).or_default();
    if let Some(alt) = alts.iter_mut().find(|a| a.onset == onset && a.rime == rime) {
        alt.penalty = alt.penalty.min(penalty);
    } else {
        alts.push(SyllableAlt {
            onset,
            rime,
            penalty,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SPEC: &str = "\
## Consonants
| Myanmar | Key |
| --- | --- |
| က | k |
| ဂ | g |
| တ | t |
| ပ | p |
| ဘ | b |
| ရ | y |

## Medials
| Myanmar | Key |
| --- | --- |
| ကျ | ky |
| ချ | ch |

## Rimes
| Myanmar | Key |
| --- | --- |
| ◌ | a |
| ◌ာ | ar |
| ◌ယ် | al |
";

    const RULES: &str = "\
[scoring]
lambda = 1.0
fallback_penalty = 10.0
raw_letter_penalty = 20.0
user_weight = 1.0
pair_weight = 0.5
syllable_weight = 1.0
vowel_start_penalty = 2.0
prefix_penalty = 2.0

[[rule]]
scope = \"onset\"
variants = [\"ky\", \"ch\"]
penalty = 1.0

[[rule]]
scope = \"onset\"
canonical = \"y\"
variants = [\"r\"]
penalty = 0.5

[[rule]]
scope = \"rime\"
variants = [\"ar\", \"a\"]
penalty = 0.5

[[rule]]
scope = \"syllable\"
canonical = \"tal\"
variants = [\"de\"]
penalty = 0.2
note = \"particle\"
";

    fn load() -> Variants {
        let spec = Spec::parse(SPEC).unwrap();
        Variants::parse(RULES, &spec).unwrap()
    }

    #[test]
    fn canonical_keys_map_to_themselves() {
        let v = load();
        assert_eq!(
            v.onset("k"),
            &[Alt {
                key: "k".into(),
                penalty: 0.0
            }]
        );
        assert_eq!(
            v.rime("al"),
            &[Alt {
                key: "al".into(),
                penalty: 0.0
            }]
        );
    }

    #[test]
    fn symmetric_and_one_way_rules() {
        let v = load();
        assert!(v.onset("ky").contains(&Alt {
            key: "ch".into(),
            penalty: 1.0
        }));
        assert!(v.onset("ch").contains(&Alt {
            key: "ky".into(),
            penalty: 1.0
        }));
        assert_eq!(
            v.onset("r"),
            &[Alt {
                key: "y".into(),
                penalty: 0.5
            }]
        );
        assert!(v.onset("y").iter().all(|a| a.key != "r"));
        assert!(v.rime("a").contains(&Alt {
            key: "ar".into(),
            penalty: 0.5
        }));
    }

    #[test]
    fn syllable_rules_split_into_onset_and_rime() {
        let v = load();
        assert_eq!(
            v.syllable("de"),
            &[SyllableAlt {
                onset: "t".into(),
                rime: "al".into(),
                penalty: 0.2
            }]
        );
    }

    #[test]
    fn wa_hswe_forms_follow_onset_rules() {
        let v = load();
        assert!(v.onset("kw").contains(&Alt {
            key: "kw".into(),
            penalty: 0.0
        }));
        assert!(v.onset("rw").contains(&Alt {
            key: "yw".into(),
            penalty: 0.5
        }));
    }

    #[test]
    fn rejects_bad_rules() {
        let spec = Spec::parse(SPEC).unwrap();
        let unknown = RULES.replace("canonical = \"y\"", "canonical = \"q\"");
        assert!(
            Variants::parse(&unknown, &spec)
                .unwrap_err()
                .starts_with("rule 2")
        );
        let negative = RULES.replace("penalty = 0.5", "penalty = -1.0");
        assert!(Variants::parse(&negative, &spec).is_err());
        let typo = RULES.replace("variants = [\"r\"]", "variant = [\"r\"]");
        assert!(Variants::parse(&typo, &spec).is_err());
        let all_pairs = RULES.replace("pair_weight = 0.5", "pair_weight = 1.0");
        assert!(Variants::parse(&all_pairs, &spec).is_err());
        let negative_piece = RULES.replace(
            "prefix_penalty = 2.0",
            "prefix_penalty = 2.0\npiece_penalty = -1.0",
        );
        assert!(Variants::parse(&negative_piece, &spec).is_err());
    }

    #[test]
    fn weights_missing_from_older_rules_are_off() {
        let v = load();
        assert_eq!(v.scoring.piece_penalty, 0.0);
        assert_eq!(v.scoring.fallback_share, 0.0);
        assert_eq!(v.scoring.own_key_margin, 0.0);
        assert_eq!(v.scoring.end_weight, 0.0);
        let spec = Spec::parse(SPEC).unwrap();
        let newer = RULES.replace(
            "prefix_penalty = 2.0",
            "prefix_penalty = 2.0\npiece_penalty = 0.5\nfallback_share = 0.5\nown_key_margin = 4.0\nend_weight = 0.3",
        );
        let v = Variants::parse(&newer, &spec).unwrap();
        assert_eq!(v.scoring.piece_penalty, 0.5);
        assert_eq!(v.scoring.fallback_share, 0.5);
        assert_eq!(v.scoring.own_key_margin, 4.0);
        assert_eq!(v.scoring.end_weight, 0.3);
    }
}
