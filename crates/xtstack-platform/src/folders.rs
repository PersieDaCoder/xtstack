use std::ffi::OsString;
use std::path::PathBuf;

const ID: &str = if cfg!(windows) { "XTStack" } else { "xtstack" };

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

    pub fn from_env(var: impl Fn(&str) -> Option<OsString>) -> Option<Self> {
        let home = home_from(&var)?;
        let env = |name: &str| var(name).filter(|v| !v.is_empty()).map(PathBuf::from);
        let root = env("RUNE_DIRS_ROOT");
        let (config, data) = if let Some(root) = root {
            (root.join("config").join(ID), root.join("data").join(ID))
        } else if cfg!(target_os = "macos") {
            (home.join(".config").join(ID), home.join(".config").join(ID))
        } else if cfg!(windows) {
            let roaming = env("APPDATA").unwrap_or_else(|| home.join("AppData").join("Roaming"));
            let local = env("LOCALAPPDATA").unwrap_or_else(|| home.join("AppData").join("Local"));
            (roaming.join(ID), local.join(ID))
        } else {
            let config = env("XDG_CONFIG_HOME").unwrap_or_else(|| home.join(".config"));
            let data = env("XDG_DATA_HOME").unwrap_or_else(|| home.join(".local").join("share"));
            (config.join(ID), data.join(ID))
        };
        Some(Self { config, data, old_pats: home.join(".config").join("xp-kb").join("ado-credentials.json") })
    }
}

fn home_from(var: impl Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    let key = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
    var(key)
        .or_else(|| {
            if cfg!(windows) {
                var("HOMEDRIVE").zip(var("HOMEPATH")).map(|(d, p)| {
                    let mut path = PathBuf::from(d);
                    path.push(p);
                    path.into_os_string()
                })
            } else {
                None
            }
        })
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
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
        let root = std::env::temp_dir().join("xtstack-root");
        let home = std::env::temp_dir().join("xtstack-home");
        let key = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
        let folders = found(&[(key, home.to_str().unwrap()), ("RUNE_DIRS_ROOT", root.to_str().unwrap())]).unwrap();
        assert!(folders.config.starts_with(&root) && folders.data.starts_with(&root));
        assert!(folders.old_pats.starts_with(&home));
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn macos_keeps_its_folder() {
        let folders = found(&[("HOME", "/Users/a")]).unwrap();
        assert_eq!(folders.config, PathBuf::from("/Users/a/.config/xtstack"));
        assert_eq!(folders.data, folders.config);
        assert_eq!(folders.old_pats, PathBuf::from("/Users/a/.config/xp-kb/ado-credentials.json"));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn linux_follows_xdg() {
        let plain = found(&[("HOME", "/home/a")]).unwrap();
        assert_eq!(plain.config, PathBuf::from("/home/a/.config/xtstack"));
        assert_eq!(plain.data, PathBuf::from("/home/a/.local/share/xtstack"));
        let moved = found(&[("HOME", "/home/a"), ("XDG_CONFIG_HOME", "/c"), ("XDG_DATA_HOME", "/d")]).unwrap();
        assert_eq!((moved.config, moved.data), (PathBuf::from("/c/xtstack"), PathBuf::from("/d/xtstack")));
    }

    #[cfg(windows)]
    #[test]
    fn windows_uses_app_data() {
        let folders = found(&[
            ("USERPROFILE", r"C:\Users\a"),
            ("APPDATA", r"C:\Users\a\AppData\Roaming"),
            ("LOCALAPPDATA", r"C:\Users\a\AppData\Local"),
        ])
        .unwrap();
        assert_eq!(folders.config, PathBuf::from(r"C:\Users\a\AppData\Roaming\XTStack"));
        assert_eq!(folders.data, PathBuf::from(r"C:\Users\a\AppData\Local\XTStack"));
    }
}
