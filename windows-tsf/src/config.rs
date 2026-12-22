use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::keys::Options;

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Toggle {
    #[default]
    Shift,
    None,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Punctuation {
    #[default]
    Myanmar,
    Latin,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Digits {
    #[default]
    Latin,
    Myanmar,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Space {
    #[default]
    Syllable,
    Convert,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Config {
    pub dict_path: Option<PathBuf>,
    pub toggle: Toggle,
    pub predictions: bool,
    pub punctuation: Punctuation,
    pub digits: Digits,
    pub space: Space,
}

impl Default for Config {
    fn default() -> Config {
        Config {
            dict_path: None,
            toggle: Toggle::default(),
            predictions: true,
            punctuation: Punctuation::default(),
            digits: Digits::default(),
            space: Space::default(),
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ConfigFile {
    #[serde(default)]
    dict_path: Option<PathBuf>,
    #[serde(default)]
    toggle: Toggle,
    #[serde(default = "on")]
    predictions: bool,
    #[serde(default)]
    punctuation: Punctuation,
    #[serde(default)]
    digits: Digits,
    #[serde(default)]
    space: Space,
}

fn on() -> bool {
    true
}

impl Config {
    pub fn load(path: &Path) -> Result<Config, String> {
        match fs::read_to_string(path) {
            Ok(text) => Config::parse(&text).map_err(|e| format!("{}: {e}", path.display())),
            Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(Config::default()),
            Err(err) => Err(format!("{}: {err}", path.display())),
        }
    }

    pub fn parse(text: &str) -> Result<Config, String> {
        let text = text.strip_prefix('\u{feff}').unwrap_or(text);
        let file: ConfigFile = toml::from_str(text).map_err(|e| e.to_string())?;
        if let Some(dict_path) = &file.dict_path {
            if !dict_path.is_absolute() {
                return Err(format!(
                    "dict_path must be an absolute path: {}",
                    dict_path.display()
                ));
            }
            if dict_path
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("tsv"))
            {
                return Err(
                    "dict_path must be a folder made by engine-cli build-dict, not a .tsv file"
                        .to_string(),
                );
            }
        }
        Ok(Config {
            dict_path: file.dict_path,
            toggle: file.toggle,
            predictions: file.predictions,
            punctuation: file.punctuation,
            digits: file.digits,
            space: file.space,
        })
    }

    pub fn dictionary(&self, installed: impl FnOnce() -> Option<PathBuf>) -> Option<PathBuf> {
        self.dict_path
            .clone()
            .or_else(|| installed().filter(|path| path.is_absolute()))
    }

    pub fn options(&self) -> Options {
        Options {
            predictions: self.predictions,
            myanmar_punctuation: self.punctuation == Punctuation::Myanmar,
            myanmar_digits: self.digits == Digits::Myanmar,
            syllable_space: self.space == Space::Syllable,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_empty_file_gives_the_defaults() {
        assert_eq!(
            Config::parse("").unwrap(),
            Config {
                dict_path: None,
                toggle: Toggle::Shift,
                predictions: true,
                punctuation: Punctuation::Myanmar,
                digits: Digits::Latin,
                space: Space::Syllable,
            }
        );
        assert_eq!(Config::default().options(), Options::default());
    }

    #[test]
    fn punctuation_and_digits_can_be_set() {
        let config = Config::parse("punctuation = \"latin\"\ndigits = \"myanmar\"\n").unwrap();
        assert_eq!(config.punctuation, Punctuation::Latin);
        assert_eq!(config.digits, Digits::Myanmar);
        assert_eq!(
            config.options(),
            Options {
                predictions: true,
                myanmar_punctuation: false,
                myanmar_digits: true,
                syllable_space: true,
            }
        );
        for text in [r#"digits = "arabic""#, r#"punctuation = "none""#] {
            let err = Config::parse(text).unwrap_err();
            assert!(err.contains("unknown variant"), "{text}: {err}");
        }
    }

    #[test]
    fn space_can_convert_as_in_the_japanese_ime() {
        let config = Config::parse("space = \"convert\"\n").unwrap();
        assert_eq!(config.space, Space::Convert);
        assert!(!config.options().syllable_space);
        assert!(
            Config::parse("space = \"syllable\"")
                .unwrap()
                .options()
                .syllable_space
        );
        let err = Config::parse(r#"space = "break""#).unwrap_err();
        assert!(err.contains("unknown variant"), "{err}");
    }

    #[test]
    fn the_prediction_list_can_be_turned_off() {
        assert!(!Config::parse("predictions = false").unwrap().predictions);
        assert!(Config::parse("predictions = true").unwrap().predictions);
        let err = Config::parse(r#"predictions = "no""#).unwrap_err();
        assert!(err.contains("predictions"), "{err}");
    }

    #[test]
    fn windows_paths_are_written_in_single_quotes() {
        let config = Config::parse(
            r#"
dict_path = 'C:\Project\Myanglish\data\dict-2edb0d7d7dfa'
toggle = "none"
"#,
        )
        .unwrap();
        assert_eq!(
            config.dict_path.as_deref(),
            Some(Path::new(r"C:\Project\Myanglish\data\dict-2edb0d7d7dfa"))
        );
        assert_eq!(config.toggle, Toggle::None);
    }

    #[test]
    fn the_installed_dictionary_is_used_without_a_dict_path() {
        let installed = || Some(PathBuf::from(r"C:\Program Files\Myanglish\dict-1"));
        let config = Config::default();
        assert_eq!(config.dictionary(installed), installed());
        assert_eq!(config.dictionary(|| None), None);
        assert_eq!(config.dictionary(|| Some(PathBuf::from("dict-1"))), None);
        let config = Config::parse(r"dict_path = 'C:\data\dict-2'").unwrap();
        assert_eq!(
            config.dictionary(installed).as_deref(),
            Some(Path::new(r"C:\data\dict-2"))
        );
    }

    #[test]
    fn a_byte_order_mark_is_allowed() {
        assert_eq!(
            Config::parse("\u{feff}toggle = \"shift\"\n")
                .unwrap()
                .toggle,
            Toggle::Shift
        );
    }

    #[test]
    fn mistakes_are_reported() {
        for (text, expected) in [
            (r"dict = 'C:\data\dict-1'", "unknown field"),
            (r#"toggle = "ctrl""#, "unknown variant"),
            (r"dict_path = 'data\dict-1'", "absolute"),
            (r"dict_path = 'C:\data\dict.tsv'", ".tsv"),
        ] {
            let err = Config::parse(text).unwrap_err();
            assert!(err.contains(expected), "{text}: {err}");
        }
        assert!(Config::parse(r#"dict_path = "C:\data\dict-1""#).is_err());
    }

    #[test]
    fn a_missing_file_gives_the_defaults() {
        let dir = std::env::temp_dir().join(format!("myanglish-tsf-config-{}", std::process::id()));
        let path = dir.join("config.toml");
        assert_eq!(Config::load(&path).unwrap(), Config::default());

        fs::create_dir_all(&dir).unwrap();
        fs::write(&path, "toggle = \"none\"\n").unwrap();
        assert_eq!(Config::load(&path).unwrap().toggle, Toggle::None);
        fs::write(&path, "toggle = 1\n").unwrap();
        let err = Config::load(&path).unwrap_err();
        assert!(err.starts_with(&path.display().to_string()), "{err}");
        fs::remove_dir_all(&dir).unwrap();
    }
}
