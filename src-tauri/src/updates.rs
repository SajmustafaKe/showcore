//! Asks GitHub whether a newer release than this one is out. It only reads the latest release's tag;
//! nothing is downloaded or installed, and the user is sent to the release page to do that.
// shortcut: no automatic install (that needs a signing key); add tauri-plugin-updater once builds are signed.

use serde::Serialize;
use std::time::Duration;

const LATEST: &str = "https://api.github.com/repos/SajmustafaKe/showcore/releases/latest";
pub const RELEASE_PAGE: &str = "https://github.com/SajmustafaKe/showcore/releases/latest";

#[derive(Serialize, Debug, PartialEq)]
pub struct Update {
    pub current: String,
    pub latest: String,
    pub newer: bool,
}

/// "v0.1.10" or "0.2.0-rc1" as numbers; `None` when it is not a version.
fn parts(version: &str) -> Option<Vec<u64>> {
    let core = version
        .trim()
        .trim_start_matches('v')
        .split(['-', '+'])
        .next()?;
    core.split('.').map(|n| n.parse().ok()).collect()
}

/// Whether `latest` is a higher version than `current`. A tag that is not a version is never newer.
pub fn is_newer(latest: &str, current: &str) -> bool {
    match (parts(latest), parts(current)) {
        (Some(l), Some(c)) => l > c,
        _ => false,
    }
}

pub fn check() -> Result<Update, String> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(10)))
        .build()
        .into();
    let body = agent
        .get(LATEST)
        .header("User-Agent", "showcore")
        .header("Accept", "application/vnd.github+json")
        .call()
        .map_err(|e| format!("could not reach GitHub: {e}"))?
        .body_mut()
        .read_to_string()
        .map_err(|e| e.to_string())?;
    let json: serde_json::Value = serde_json::from_str(&body).map_err(|e| e.to_string())?;
    let latest = json["tag_name"]
        .as_str()
        .ok_or("no release found")?
        .trim_start_matches('v')
        .to_string();
    let current = env!("CARGO_PKG_VERSION").to_string();
    Ok(Update {
        newer: is_newer(&latest, &current),
        current,
        latest,
    })
}

/// Opens the release page in the default browser.
pub fn open_release_page() -> Result<(), String> {
    let mut cmd = if cfg!(target_os = "macos") {
        std::process::Command::new("open")
    } else if cfg!(windows) {
        let mut c = std::process::Command::new("cmd");
        c.args(["/C", "start", ""]);
        c
    } else {
        std::process::Command::new("xdg-open")
    };
    cmd.arg(RELEASE_PAGE)
        .spawn()
        .map(|_| ())
        .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_numbers_not_text_and_ignores_anything_that_is_not_a_version() {
        assert!(is_newer("0.1.10", "0.1.9"));
        assert!(is_newer("v0.2.0", "0.1.9"));
        assert!(is_newer("1.0.0", "0.9.9"));
        assert!(!is_newer("0.1.1", "0.1.1"));
        assert!(!is_newer("0.1.0", "0.1.1"));
        assert!(is_newer("0.2.0-rc1", "0.1.1")); // the number before the dash counts
        assert!(!is_newer("nightly", "0.1.1"));
    }
}
