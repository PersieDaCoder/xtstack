use std::ffi::OsString;
use std::path::PathBuf;

use rune::dirs::{AppDirs, home_from};

const ID: &str = if cfg!(windows) { "ADO Hub" } else { "ado-hub" };

#[derive(Debug, PartialEq, Eq)]
pub struct Folders {
    pub config: PathBuf,
    pub data: PathBuf,
    pub old_pats: PathBuf,
}

impl Folders {
    pub fn find() -> Option<Self> {
        Self::from_env(|name| std::env::var_os(name))
    }

    fn from_env(var: impl Fn(&str) -> Option<OsString>) -> Option<Self> {
        let dirs = AppDirs::from_env(ID, &var)?;
        let home = home_from(&var)?;
        let (config, data) = if dirs.is_rooted() {
            (dirs.config().to_owned(), dirs.data().to_owned())
        } else if cfg!(target_os = "macos") {
            (home.join(".config").join(ID), home.join(".config").join(ID))
        } else if cfg!(windows) {
            (dirs.config().to_owned(), dirs.state().to_owned())
        } else {
            (dirs.config().to_owned(), dirs.data().to_owned())
        };
        Some(Self { config, data, old_pats: home.join(".config").join("xp-kb").join("ado-credentials.json") })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(vars: &[(&str, &str)]) -> Option<Folders> {
        Folders::from_env(|name| vars.iter().find(|(key, _)| *key == name).map(|(_, value)| value.into()))
    }

    #[test]
    fn no_home_is_no_folder() {
        assert_eq!(found(&[]), None);
    }

    #[test]
    fn a_root_moves_what_the_app_writes() {
        let root = std::env::temp_dir().join("ado-hub-root");
        let home = std::env::temp_dir().join("ado-hub-home");
        let key = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
        let folders = found(&[(key, home.to_str().unwrap()), ("RUNE_DIRS_ROOT", root.to_str().unwrap())]).unwrap();
        assert!(folders.config.starts_with(&root) && folders.data.starts_with(&root));
        assert!(folders.old_pats.starts_with(&home));
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn macos_keeps_its_folder() {
        let folders = found(&[("HOME", "/Users/a")]).unwrap();
        assert_eq!(folders.config, PathBuf::from("/Users/a/.config/ado-hub"));
        assert_eq!(folders.data, folders.config);
        assert_eq!(folders.old_pats, PathBuf::from("/Users/a/.config/xp-kb/ado-credentials.json"));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn linux_follows_xdg() {
        let plain = found(&[("HOME", "/home/a")]).unwrap();
        assert_eq!(plain.config, PathBuf::from("/home/a/.config/ado-hub"));
        assert_eq!(plain.data, PathBuf::from("/home/a/.local/share/ado-hub"));
        let moved = found(&[("HOME", "/home/a"), ("XDG_CONFIG_HOME", "/c"), ("XDG_DATA_HOME", "/d")]).unwrap();
        assert_eq!((moved.config, moved.data), (PathBuf::from("/c/ado-hub"), PathBuf::from("/d/ado-hub")));
    }

    #[cfg(windows)]
    #[test]
    fn windows_uses_app_data() {
        let folders = found(&[("USERPROFILE", r"C:\Users\a"), ("APPDATA", r"C:\Users\a\AppData\Roaming"), ("LOCALAPPDATA", r"C:\Users\a\AppData\Local")]).unwrap();
        assert_eq!(folders.config, PathBuf::from(r"C:\Users\a\AppData\Roaming\ADO Hub"));
        assert_eq!(folders.data, PathBuf::from(r"C:\Users\a\AppData\Local\ADO Hub"));
    }
}
