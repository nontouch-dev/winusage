//! OpenCode Go: a workspace id + console session cookie (environment
//! variables or `%APPDATA%\opencode-go\config.json`) + the console JSON API.

use std::path::PathBuf;

use serde_json::Value;

use super::{env, iso, number, read_json_file, window};
use crate::usage::{FetchError, LimitWindow, Usage, agent, json, read_body};

const STATUS_URL: &str = "https://opencode.ai/console/api/go/status";
const BROWSER_UA: &str =
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0 Safari/537.36";

pub fn config_path() -> Option<PathBuf> {
    match env("OPENCODE_GO_CONFIG_FILE") {
        Some(file) => Some(PathBuf::from(file)),
        None => Some(crate::paths::roaming_app_data()?.join("opencode-go").join("config.json")),
    }
}

fn credentials() -> Option<(String, String)> {
    if let (Some(workspace), Some(cookie)) = (env("OPENCODE_GO_WORKSPACE_ID"), env("OPENCODE_GO_AUTH_COOKIE")) {
        return Some((workspace, cookie));
    }
    let config = read_json_file(&config_path()?)?;
    let pick = |names: &[&str]| {
        names
            .iter()
            .find_map(|n| config.get(*n).and_then(Value::as_str))
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
    };
    Some((pick(&["workspaceId", "workspaceID", "workspace_id"])?, pick(&["authCookie", "cookie", "auth_cookie"])?))
}

/// Accept a full Cookie header or a bare value (`st_...` = console session).
fn cookie_header(cookie: &str) -> String {
    let named = cookie.split(';').any(|part| {
        let part = part.trim_start();
        part.starts_with("auth=") || part.starts_with("__Host-console_session=")
    });
    if named {
        cookie.to_string()
    } else if cookie.starts_with("st_") {
        format!("__Host-console_session={cookie}")
    } else {
        format!("auth={cookie}")
    }
}

pub fn fetch() -> Result<Usage, FetchError> {
    let (workspace, cookie) = credentials().ok_or(FetchError::NoCredentials)?;
    if !workspace.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
        || cookie.bytes().any(|b| b == b'\r' || b == b'\n')
    {
        return Err(FetchError::NoCredentials);
    }
    let body = read_body(
        agent()
            .get(STATUS_URL)
            .header("Accept", "application/json")
            .header("x-org-id", &workspace)
            .header("Cookie", &cookie_header(&cookie))
            .header("User-Agent", BROWSER_UA)
            .call(),
    )?;
    parse(&json(&body)?).ok_or(FetchError::UnexpectedResponse)
}

/// Meter amounts are microcents serialised as strings (JavaScript BigInts).
fn meter(value: Option<&Value>, resets_at: Option<&str>) -> Option<LimitWindow> {
    let value = value?;
    let limit = number(value.get("limitMicroCents")).filter(|l| *l > 0.0)?;
    let used = number(value.get("usedMicroCents"))?;
    let resets = iso(resets_at.or_else(|| value.get("resetsAt").and_then(Value::as_str)));
    Some(window(used / limit * 100.0, resets))
}

pub fn parse(response: &Value) -> Option<Usage> {
    let access = response.get("access")?;
    let meters = access.get("meters")?;
    let session = meter(meters.get("fiveHour"), None);
    let week = meter(meters.get("week"), None);
    let month = meter(meters.get("month"), access.get("endsAt").and_then(Value::as_str));
    // Show whichever long allowance is closer to running out.
    let (weekly, label) = match (week, month) {
        (Some(w), Some(m)) if m.percent > w.percent => (Some(m), "30d"),
        (Some(w), _) => (Some(w), "7d"),
        (None, Some(m)) => (Some(m), "30d"),
        (None, None) => (None, "7d"),
    };
    (session.is_some() || weekly.is_some()).then(|| Usage {
        session,
        weekly,
        weekly_label: Some(label.into()),
        ..Usage::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_fixture() {
        let value: Value = serde_json::from_str(include_str!("../../assets/fixtures/opencode.json")).unwrap();
        let usage = parse(&value).unwrap();
        assert_eq!(usage.session.unwrap().percent, 12.5);
        // week 45% < month 60%, so the month is shown.
        assert_eq!(usage.weekly.unwrap().percent, 60.0);
        assert_eq!(usage.weekly_label.as_deref(), Some("30d"));
    }

    #[test]
    fn cookie_forms() {
        assert_eq!(cookie_header("st_abc"), "__Host-console_session=st_abc");
        assert_eq!(cookie_header("abc"), "auth=abc");
        assert_eq!(cookie_header("auth=x; other=y"), "auth=x; other=y");
    }
}
