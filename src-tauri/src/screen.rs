//! Screen share: the main display as a JPEG, taken with macOS `screencapture`. Callers within 250 ms
//! share one capture, so the preview, the output and any browser screens cost one grab between them.

use std::{
    sync::Mutex,
    time::{Duration, Instant},
};

static LAST: Mutex<Option<(Instant, Vec<u8>)>> = Mutex::new(None);

pub fn capture() -> Result<Vec<u8>, String> {
    // Held across the capture on purpose: concurrent callers wait and then reuse it.
    let mut last = LAST.lock().unwrap();
    if let Some((at, jpg)) = last.as_ref()
        && at.elapsed() < Duration::from_millis(250)
    {
        return Ok(jpg.clone());
    }
    if !cfg!(target_os = "macos") {
        return Err("screen share needs macOS".into());
    }
    let path = std::env::temp_dir().join(format!("showcore-screen-{}.jpg", std::process::id()));
    let status = std::process::Command::new("/usr/sbin/screencapture")
        .args(["-x", "-m", "-t", "jpg"])
        .arg(&path)
        .status()
        .map_err(|e| e.to_string())?;
    let jpg = std::fs::read(&path).ok().filter(|b| !b.is_empty());
    let _ = std::fs::remove_file(&path);
    let jpg = jpg.filter(|_| status.success()).ok_or(
        "could not capture the screen: allow showcore under System Settings > Privacy > Screen Recording",
    )?;
    *last = Some((Instant::now(), jpg.clone()));
    Ok(jpg)
}
