use std::path::{Path, PathBuf};

pub struct Paths {
    root: PathBuf,
}

impl Paths {
    pub fn from_env() -> Option<Paths> {
        let base = PathBuf::from(std::env::var_os("LOCALAPPDATA")?);
        if !base.is_absolute() {
            return None;
        }
        Some(Paths::under(&base))
    }

    pub fn under(local_app_data: &Path) -> Paths {
        Paths {
            root: local_app_data.join("Myanglish"),
        }
    }

    pub fn logs(&self) -> PathBuf {
        self.root.join("logs")
    }

    pub fn disabled_switch(&self) -> PathBuf {
        self.root.join("disabled")
    }

    pub fn is_disabled(&self) -> bool {
        self.disabled_switch().exists()
    }
}

pub struct RoamingPaths {
    root: PathBuf,
}

impl RoamingPaths {
    pub fn from_env() -> Option<RoamingPaths> {
        let base = PathBuf::from(std::env::var_os("APPDATA")?);
        if !base.is_absolute() {
            return None;
        }
        Some(RoamingPaths::under(&base))
    }

    pub fn under(app_data: &Path) -> RoamingPaths {
        RoamingPaths {
            root: app_data.join("Myanglish"),
        }
    }

    pub fn config(&self) -> PathBuf {
        self.root.join("config.toml")
    }

    pub fn user(&self) -> PathBuf {
        self.root.join("user.tsv")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn everything_lives_under_one_folder() {
        let paths = Paths::under(Path::new(r"C:\Users\a\AppData\Local"));
        assert_eq!(
            paths.logs(),
            Path::new(r"C:\Users\a\AppData\Local\Myanglish\logs")
        );
        assert_eq!(
            paths.disabled_switch(),
            Path::new(r"C:\Users\a\AppData\Local\Myanglish\disabled")
        );
    }

    #[test]
    fn settings_and_learning_roam_with_the_user() {
        let paths = RoamingPaths::under(Path::new(r"C:\Users\a\AppData\Roaming"));
        assert_eq!(
            paths.config(),
            Path::new(r"C:\Users\a\AppData\Roaming\Myanglish\config.toml")
        );
        assert_eq!(
            paths.user(),
            Path::new(r"C:\Users\a\AppData\Roaming\Myanglish\user.tsv")
        );
    }

    #[test]
    fn the_safety_switch_is_a_file_that_exists() {
        let base =
            std::env::temp_dir().join(format!("myanglish-tsf-switch-{}", std::process::id()));
        let paths = Paths::under(&base);
        assert!(!paths.is_disabled());
        fs::create_dir_all(base.join("Myanglish")).unwrap();
        fs::write(paths.disabled_switch(), b"").unwrap();
        assert!(paths.is_disabled());
        fs::remove_dir_all(&base).unwrap();
        assert!(!paths.is_disabled());
    }
}
