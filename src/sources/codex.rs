//! Codex (OpenAI): `~/.codex/auth.json` (or `%CODEX_HOME%`) + the ChatGPT
//! backend usage endpoint the Codex CLI uses.

use std::path::PathBuf;

use serde_json::Value;

use super::{duration_label, env_dir, number, read_json_file, unix_seconds, window};
use crate::usage::{FetchError, LimitWindow, Usage, agent, json, read_body};

const USAGE_URL: &str = "https://chatgpt.com/backend-api/wham/usage";
/// Windows at least this long are the weekly allowance, shorter ones the session.
const WEEKLY_THRESHOLD_SECS: i64 = 86_400;

pub fn auth_path() -> Option<PathBuf> {
    match env_dir("CODEX_HOME") {
        Some(home) => Some(home.join("auth.json")),
        None => Some(crate::paths::home_dir()?.join(".codex").join("auth.json")),
    }
}

pub fn fetch() -> Result<Usage, FetchError> {
    let auth = read_json_file(&auth_path().ok_or(FetchError::NoCredentials)?).ok_or(FetchError::NoCredentials)?;
    let tokens = auth.get("tokens").ok_or(FetchError::NoCredentials)?;
    let token = tokens
        .get("access_token")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|t| !t.is_empty())
        .ok_or(FetchError::NoCredentials)?;
    let mut request = agent()
        .get(USAGE_URL)
        .header("Authorization", &format!("Bearer {token}"))
        .header("User-Agent", "codex-cli");
    if let Some(account) = tokens.get("account_id").and_then(Value::as_str).filter(|a| !a.is_empty()) {
        request = request.header("ChatGPT-Account-Id", account);
    }
    // An expired token comes back as 401/403: the Codex CLI refreshes it the
    // next time it runs, and the poller retries when auth.json changes.
    let body = read_body(request.call())?;
    parse(&json(&body)?).ok_or(FetchError::UnexpectedResponse)
}

fn window_of(value: &Value) -> Option<(LimitWindow, Option<i64>)> {
    let percent = number(value.get("used_percent"))?;
    let resets_at = value.get("reset_at").and_then(Value::as_i64).and_then(unix_seconds);
    Some((window(percent, resets_at), value.get("limit_window_seconds").and_then(Value::as_i64)))
}

pub fn parse(response: &Value) -> Option<Usage> {
    let mut usage = Usage::default();
    if let Some(limits) = response.get("rate_limit").filter(|v| !v.is_null()) {
        // Assign by window length, not slot: Codex has sent the weekly window
        // in `primary_window` while the five-hour window was switched off.
        for (slot, default_weekly) in [("primary_window", false), ("secondary_window", true)] {
            let Some((w, seconds)) = limits.get(slot).and_then(window_of) else { continue };
            let weekly = seconds.map_or(default_weekly, |s| s >= WEEKLY_THRESHOLD_SECS);
            let label = seconds.and_then(duration_label);
            if weekly {
                usage.weekly = Some(w);
                usage.weekly_label = label;
            } else {
                usage.session = Some(w);
                usage.session_label = label;
            }
        }
    }
    // Business plans: a monthly spend limit instead of a weekly window.
    if usage.weekly.is_none() {
        if let Some(limit) = response.pointer("/spend_control/individual_limit") {
            if let Some(percent) = number(limit.get("used_percent")) {
                let resets_at = limit.get("reset_at").and_then(Value::as_i64).and_then(unix_seconds);
                usage.weekly = Some(window(percent, resets_at));
                usage.weekly_label = Some("30d".into());
            }
        }
    }
    (usage.session.is_some() || usage.weekly.is_some()).then_some(usage)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_fixture() {
        let value: Value = serde_json::from_str(include_str!("../../assets/fixtures/codex.json")).unwrap();
        let usage = parse(&value).unwrap();
        assert_eq!(usage.session.as_ref().unwrap().percent, 12.0);
        assert_eq!(usage.session_label.as_deref(), Some("5h"));
        assert_eq!(usage.weekly.as_ref().unwrap().percent, 71.0);
        assert_eq!(usage.weekly_label.as_deref(), Some("7d"));
    }

    #[test]
    fn weekly_in_primary_slot_goes_to_weekly() {
        let value = serde_json::json!({"rate_limit": {"primary_window": {"used_percent": 40, "reset_at": 1, "limit_window_seconds": 604800}}});
        let usage = parse(&value).unwrap();
        assert!(usage.session.is_none());
        assert_eq!(usage.weekly.unwrap().percent, 40.0);
    }
}
