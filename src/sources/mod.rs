//! Usage sources, one module per provider. Each `fetch` reads the provider's
//! own sign-in (files, environment, Windows Credential Manager) and asks its
//! official usage endpoint. Nothing here writes another app's credentials.
//!
//! Endpoints and response formats follow Claude Code Usage Monitor (MIT); see
//! THIRD_PARTY.md.

mod antigravity;
mod claude;
mod codex;
mod copilot;
mod cursor;
mod grok;
mod opencode;
mod oscrypt;
mod sqlite;
mod wincred;

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::usage::{FetchError, LimitWindow, Usage};

/// Fetch current usage for a provider id from `providers::PROVIDERS`.
pub fn fetch(id: &str) -> Result<Usage, FetchError> {
    match id {
        "claude" => claude::fetch(),
        "codex" => codex::fetch(),
        "antigravity" => antigravity::fetch(),
        "opencode" => opencode::fetch(),
        "cursor" => cursor::fetch(),
        "grok" => grok::fetch(),
        "copilot" => copilot::fetch(),
        _ => Err(FetchError::NoCredentials),
    }
}

/// Something that changes when the user signs in again (a file's write
/// time), so a poller paused on a login error knows when to try again.
/// `None` when the login lives somewhere without a cheap signature.
pub fn credential_signature(id: &str) -> Option<SystemTime> {
    let path = match id {
        "claude" => crate::credentials::credential_path(),
        "codex" => codex::auth_path(),
        "grok" => grok::auth_path(),
        "cursor" => cursor::state_db_path(),
        "opencode" => opencode::config_path(),
        _ => None,
    }?;
    std::fs::metadata(path).ok()?.modified().ok()
}

// ----- Shared helpers ------------------------------------------------------------

/// Environment variable, trimmed, when set and non-empty.
fn env(name: &str) -> Option<String> {
    std::env::var(name).ok().map(|v| v.trim().to_string()).filter(|v| !v.is_empty())
}

/// A directory from an environment variable (relative paths resolve against
/// the current directory).
fn env_dir(name: &str) -> Option<PathBuf> {
    let value = PathBuf::from(env(name)?);
    if value.is_relative() { Some(std::env::current_dir().ok()?.join(value)) } else { Some(value) }
}

fn read_json_file(path: &Path) -> Option<serde_json::Value> {
    serde_json::from_str(&std::fs::read_to_string(path).ok()?).ok()
}

fn unix_seconds(secs: i64) -> Option<SystemTime> {
    (secs >= 0).then(|| UNIX_EPOCH + Duration::from_secs(secs as u64))
}

fn unix_millis(millis: i64) -> Option<SystemTime> {
    (millis >= 0).then(|| UNIX_EPOCH + Duration::from_millis(millis as u64))
}

fn iso(text: Option<&str>) -> Option<SystemTime> {
    crate::time::parse_iso8601(text?)
}

/// Number that may arrive as a JSON number or a numeric string.
fn number(value: Option<&serde_json::Value>) -> Option<f64> {
    let value = value?;
    value
        .as_f64()
        .or_else(|| value.as_str().and_then(|s| s.trim().parse::<f64>().ok()))
        .filter(|n| n.is_finite())
}

fn window(percent: f64, resets_at: Option<SystemTime>) -> LimitWindow {
    LimitWindow { percent: percent.clamp(0.0, 100.0), resets_at }
}

/// Label for a window length, e.g. 5 hours -> "5h", 7 days -> "7d".
fn duration_label(seconds: i64) -> Option<String> {
    if seconds >= 86_400 {
        Some(format!("{}d", (seconds + 43_200) / 86_400))
    } else if seconds >= 3_600 {
        Some(format!("{}h", (seconds + 1_800) / 3_600))
    } else if seconds >= 60 {
        Some(format!("{}m", seconds / 60))
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels_for_window_lengths() {
        assert_eq!(duration_label(18_000).as_deref(), Some("5h"));
        assert_eq!(duration_label(604_800).as_deref(), Some("7d"));
        assert_eq!(duration_label(2_592_000).as_deref(), Some("30d"));
        assert_eq!(duration_label(30), None);
    }

    #[test]
    fn numbers_from_strings_or_numbers() {
        let v: serde_json::Value = serde_json::json!({"a": 1.5, "b": "2000", "c": "x"});
        assert_eq!(number(v.get("a")), Some(1.5));
        assert_eq!(number(v.get("b")), Some(2000.0));
        assert_eq!(number(v.get("c")), None);
        assert_eq!(number(v.get("missing")), None);
    }
}
