//! Keeps passwords and API keys in the macOS Keychain (Windows Credential Manager on Windows) instead of the settings files in the data folder.
//! A settings file holds everything else; its secret field is read (so an older file still works) but
//! never written. The first load after an update moves a secret still in a file into the Keychain.
// shortcut: Linux has no secret store wired in, so there a secret is kept in memory for the session and asked
// for again next time; add keyring's linux-native / sync-secret-service feature to fix.

use serde::{Serialize, de::DeserializeOwned};
use std::{collections::HashMap, path::PathBuf, sync::Mutex};

const SERVICE: &str = "dev.showcore.app";

/// Secrets read or written this run; the Keychain is asked once per name, so a permission prompt can
/// only appear at start-up, not in the middle of a service.
static CACHE: Mutex<Option<HashMap<String, String>>> = Mutex::new(None);

#[cfg(all(not(test), any(target_os = "macos", windows)))]
fn stored(name: &str) -> Result<String, String> {
    match keyring::Entry::new(SERVICE, name)
        .map_err(|e| e.to_string())?
        .get_password()
    {
        Err(keyring::Error::NoEntry) => Ok(String::new()),
        other => other.map_err(|e| e.to_string()),
    }
}
#[cfg(all(not(test), any(target_os = "macos", windows)))]
fn store(name: &str, value: &str) -> Result<(), String> {
    let entry = keyring::Entry::new(SERVICE, name).map_err(|e| e.to_string())?;
    match value {
        "" => match entry.delete_credential() {
            Err(keyring::Error::NoEntry) => Ok(()),
            other => other.map_err(|e| e.to_string()),
        },
        v => entry.set_password(v).map_err(|e| e.to_string()),
    }
}
// Tests and other systems: no Keychain, so the cache is the only store.
#[cfg(any(test, not(any(target_os = "macos", windows))))]
fn stored(_: &str) -> Result<String, String> {
    Ok(String::new())
}
#[cfg(any(test, not(any(target_os = "macos", windows))))]
fn store(_: &str, _: &str) -> Result<(), String> {
    Ok(())
}

fn get(name: &str) -> String {
    let mut cache = CACHE.lock().unwrap();
    cache
        .get_or_insert_default()
        .entry(name.to_string())
        .or_insert_with(|| stored(&format!("{SERVICE}.{name}")).unwrap_or_default())
        .clone()
}

fn set(name: &str, value: &str) -> Result<(), String> {
    store(&format!("{SERVICE}.{name}"), value)
        .map_err(|e| format!("Could not save to the Keychain: {e}"))?;
    CACHE
        .lock()
        .unwrap()
        .get_or_insert_default()
        .insert(name.to_string(), value.to_string());
    Ok(())
}

/// A secret that outlives a run (the phone remote's link), made on first use.
pub fn keep(name: &str, make: impl FnOnce() -> Result<String, String>) -> Result<String, String> {
    let have = get(name);
    if !have.is_empty() {
        return Ok(have);
    }
    let made = make()?;
    set(name, &made)?;
    Ok(made)
}

/// Throws a kept secret away; the next `keep` makes a new one.
pub fn forget(name: &str) -> Result<(), String> {
    set(name, "")
}

fn write(path: &std::path::Path, config: &impl Serialize) -> Result<(), String> {
    std::fs::write(
        path,
        serde_json::to_string(config).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600));
    }
    Ok(())
}

/// Reads a settings file and fills `secret(&mut config)` from the Keychain entry `name`.
/// A secret found in the file itself is an older version's: it moves to the Keychain and the file is rewritten without it.
pub fn load<T: Default + Serialize + DeserializeOwned>(
    path: Result<PathBuf, String>,
    name: &str,
    secret: fn(&mut T) -> &mut String,
) -> T {
    let path = path.ok();
    let mut c: T = path
        .as_ref()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();
    let field = secret(&mut c);
    if field.is_empty() {
        *field = get(name);
    } else if set(name, field).is_ok()
        && let Some(path) = &path
    {
        let _ = write(path, &c);
    }
    c
}

/// Writes a settings file without its secret and puts the secret in the Keychain.
pub fn save<T: Serialize>(
    path: Result<PathBuf, String>,
    config: &T,
    name: &str,
    secret: &str,
) -> Result<(), String> {
    set(name, secret)?;
    write(&path?, config)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde::Deserialize;

    #[derive(Serialize, Deserialize, Default)]
    #[serde(default)]
    struct C {
        host: String,
        #[serde(skip_serializing)]
        key: String,
    }

    #[test]
    fn a_kept_secret_is_the_same_until_forgotten() {
        let first = keep("t-keep", || Ok("one".into())).unwrap();
        assert_eq!(keep("t-keep", || Ok("two".into())).unwrap(), first);
        forget("t-keep").unwrap();
        assert_eq!(keep("t-keep", || Ok("two".into())).unwrap(), "two");
    }

    #[test]
    fn a_saved_secret_never_reaches_the_file_and_an_old_file_is_cleaned_on_load() {
        let dir = std::env::temp_dir().join(format!("showcore-secrets-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("c.json");

        let c = C {
            host: "h".into(),
            key: "sekrit".into(),
        };
        save(Ok(file.clone()), &c, "t-save", &c.key).unwrap();
        assert!(!std::fs::read_to_string(&file).unwrap().contains("sekrit"));
        assert_eq!(
            load::<C>(Ok(file.clone()), "t-save", |c| &mut c.key).key,
            "sekrit"
        );

        std::fs::write(&file, r#"{"host":"old","key":"legacy"}"#).unwrap();
        let loaded = load::<C>(Ok(file.clone()), "t-legacy", |c| &mut c.key);
        assert_eq!(
            (loaded.host.as_str(), loaded.key.as_str()),
            ("old", "legacy")
        );
        assert!(!std::fs::read_to_string(&file).unwrap().contains("legacy"));
        assert_eq!(
            load::<C>(Ok(file), "t-legacy", |c| &mut c.key).key,
            "legacy"
        );
        let _ = std::fs::remove_dir_all(dir);
    }
}
