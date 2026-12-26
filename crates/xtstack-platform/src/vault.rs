use xtstack_core::accounts::Vault;
use xtstack_core::credentials::Secret;

pub const STORE_HINT: &str = if cfg!(target_os = "linux") {
    "no Secret Service is running. Install and start GNOME Keyring or KWallet, then try again"
} else {
    "this system has no credential store"
};

const SERVICE: &str = "dev.xtstack.pat";

pub struct Keychain;

impl Keychain {
    fn entry(service: &str, name: &str) -> Result<keyring::Entry, String> {
        keyring::Entry::new(service, name).map_err(store_error)
    }

    fn read_entry(service: &str, name: &str) -> Result<Option<Secret>, String> {
        let entry = Self::entry(service, name)?;
        match entry.get_secret() {
            Ok(bytes) => secret_text(bytes).map(Some),
            Err(keyring::Error::NoEntry) => legacy::read(service, name),
            Err(error) => Err(store_error(error)),
        }
    }

    fn write_entry(service: &str, name: &str, secret: &Secret) -> Result<(), String> {
        let entry = Self::entry(service, name)?;
        entry.set_secret(secret.expose().as_bytes()).map_err(store_error)?;
        legacy::mark(&entry, service, name);
        Ok(())
    }

    fn delete_entry(service: &str, name: &str) -> Result<(), String> {
        let entry = Self::entry(service, name)?;
        match entry.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => {}
            Err(error) => return Err(store_error(error)),
        }
        legacy::delete(service, name);
        Ok(())
    }
}

fn secret_text(bytes: Vec<u8>) -> Result<Secret, String> {
    String::from_utf8(bytes).map(Secret::new).map_err(|_| "the saved PAT is not text".to_owned())
}

impl Vault for Keychain {
    fn read(&self, name: &str) -> Result<Option<Secret>, String> {
        Self::read_entry(SERVICE, name)
    }

    fn write(&self, name: &str, secret: &Secret) -> Result<(), String> {
        Self::write_entry(SERVICE, name, secret)
    }

    fn delete(&self, name: &str) -> Result<(), String> {
        Self::delete_entry(SERVICE, name)
    }
}

pub fn store_error(error: keyring::Error) -> String {
    match error {
        keyring::Error::PlatformFailure(_) | keyring::Error::NoStorageAccess(_) => STORE_HINT.to_owned(),
        other => other.to_string(),
    }
}

pub fn keychain_smoke() -> Result<(), String> {
    const SERVICE: &str = "dev.xtstack.smoke";
    const ACCOUNT: &str = "dummy";
    const DUMMY: &[u8] = b"dummy-not-a-token";
    let entry = keyring::Entry::new(SERVICE, ACCOUNT).map_err(store_error)?;
    entry.set_secret(DUMMY).map_err(store_error)?;
    println!("write ok");
    let read = entry.get_secret().map_err(store_error);
    let same = read.as_ref().is_ok_and(|secret| secret == DUMMY);
    println!("read {}", if same { "ok" } else { "fail" });
    let gone = match entry.delete_credential() {
        Ok(()) => true,
        Err(keyring::Error::NoEntry) => false,
        Err(error) => return Err(store_error(error)),
    };
    println!("delete {}", if gone { "ok" } else { "fail" });
    let left = match entry.get_secret() {
        Ok(_) => false,
        Err(keyring::Error::NoEntry) => true,
        Err(error) => return Err(store_error(error)),
    };
    println!("read after delete {}", if left { "ok, nothing left" } else { "fail" });
    read?;
    if same && gone && left { Ok(()) } else { Err("a step did not return the expected value".into()) }
}

#[cfg(target_os = "linux")]
mod legacy {
    use std::collections::HashMap;

    use secret_service::EncryptionType;
    use secret_service::blocking::SecretService;

    use super::{Secret, secret_text};

    const SCHEMA: &str = "dev.rune.Credential";

    fn find(service: &str, name: &str) -> Option<Vec<u8>> {
        let ss = SecretService::connect(EncryptionType::Plain).ok()?;
        let attrs = HashMap::from([("xdg:schema", SCHEMA), ("service", service), ("account", name)]);
        let found = ss.search_items(attrs).ok()?;
        let item = found.unlocked.into_iter().next().or_else(|| found.locked.into_iter().next())?;
        if item.is_locked().unwrap_or(false) {
            item.unlock().ok()?;
        }
        item.get_secret().ok()
    }

    pub fn read(service: &str, name: &str) -> Result<Option<Secret>, String> {
        let Some(bytes) = find(service, name) else { return Ok(None) };
        secret_text(bytes).map(Some)
    }

    /// Keeps the Rune-compatible attributes on new items so the desktop app can read them.
    pub fn mark(entry: &keyring::Entry, _service: &str, name: &str) {
        let attrs = HashMap::from([("xdg:schema", SCHEMA), ("account", name)]);
        let _ = entry.update_attributes(&attrs);
    }

    pub fn delete(service: &str, name: &str) {
        let Ok(ss) = SecretService::connect(EncryptionType::Plain) else { return };
        let attrs = HashMap::from([("xdg:schema", SCHEMA), ("service", service), ("account", name)]);
        if let Ok(found) = ss.search_items(attrs) {
            for item in found.unlocked.into_iter().chain(found.locked.into_iter()) {
                let _ = item.delete();
            }
        }
    }

}

#[cfg(target_os = "windows")]
mod legacy {
    use std::fmt::Write as _;

    use super::{Secret, secret_text};

    fn target_name(service: &str, account: &str) -> String {
        let mut hasher = blake3::Hasher::new();
        hasher.update(b"rune:credentials:account:v1\0");
        hasher.update(&(service.len() as u64).to_le_bytes());
        hasher.update(service.as_bytes());
        hasher.update(&(account.len() as u64).to_le_bytes());
        hasher.update(account.as_bytes());
        let hex = hasher.finalize().to_hex();
        let tag = &hex.as_str()[..32];
        let mut out = String::from("rune:acct:");
        write!(out, "{}:{service}:{account}#{tag}", service.len()).ok();
        out
    }

    fn old_entry(service: &str, name: &str) -> Option<keyring::Entry> {
        keyring::Entry::new_with_target(&target_name(service, name), service, name).ok()
    }

    pub fn read(service: &str, name: &str) -> Result<Option<Secret>, String> {
        let Some(entry) = old_entry(service, name) else { return Ok(None) };
        match entry.get_secret() {
            Ok(bytes) => secret_text(bytes).map(Some),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(error) => Err(super::store_error(error)),
        }
    }

    pub fn mark(_entry: &keyring::Entry, _service: &str, _name: &str) {}

    pub fn delete(service: &str, name: &str) {
        if let Some(entry) = old_entry(service, name) {
            let _ = entry.delete_credential();
        }
    }

}

#[cfg(not(any(target_os = "linux", target_os = "windows")))]
mod legacy {
    use super::Secret;

    pub fn read(_service: &str, _name: &str) -> Result<Option<Secret>, String> {
        Ok(None)
    }

    pub fn mark(_entry: &keyring::Entry, _service: &str, _name: &str) {}

    pub fn delete(_service: &str, _name: &str) {}
}
