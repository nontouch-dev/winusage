//! GitHub Copilot: a GitHub login (environment token, Copilot CLI or GitHub
//! CLI in Windows Credential Manager) + `api.github.com/copilot_internal/user`,
//! the endpoint Copilot's own editors read. One premium-request pool per month.

use serde_json::Value;

use super::{env, iso, number, wincred, window};
use crate::usage::{FetchError, Usage, agent, json, read_body};

const USER_URL: &str = "https://api.github.com/copilot_internal/user";
const TOKEN_ENV: [&str; 3] = ["COPILOT_GITHUB_TOKEN", "GH_TOKEN", "GITHUB_TOKEN"];
const PREMIUM: &str = "premium_interactions";

/// Logins to try, most specific first, without duplicates.
fn tokens() -> Vec<String> {
    let mut list: Vec<String> = TOKEN_ENV.iter().filter_map(|name| env(name)).collect();

    // Copilot CLI: `https://github.com:<login>.copilot-cli` (newer) or
    // `copilot-cli/https://github.com:<login>` (older); newest first.
    let mut copilot: Vec<_> = wincred::enumerate("https://github.com:")
        .into_iter()
        .filter(|c| c.target.ends_with(".copilot-cli"))
        .chain(wincred::enumerate("copilot-cli/https://github.com:"))
        .collect();
    copilot.sort_by_key(|c| std::cmp::Reverse(c.last_written));

    // GitHub CLI: the active account (`gh:github.com:`) first.
    let mut gh = wincred::enumerate("gh:github.com:");
    gh.sort_by_key(|c| (c.target != "gh:github.com:", std::cmp::Reverse(c.last_written)));

    for stored in copilot.into_iter().chain(gh) {
        list.push(stored.secret.trim().to_string());
    }
    let mut unique = Vec::new();
    for token in list {
        // Header-safe tokens only, no duplicates.
        if !token.is_empty() && token.bytes().all(|b| b.is_ascii_graphic()) && !unique.contains(&token) {
            unique.push(token);
        }
    }
    unique
}

pub fn fetch() -> Result<Usage, FetchError> {
    let candidates = tokens();
    if candidates.is_empty() {
        return Err(FetchError::NoCredentials);
    }
    let mut last = FetchError::NoCredentials;
    for token in candidates {
        let result = read_body(
            agent()
                .get(USER_URL)
                .header("Authorization", &format!("token {token}"))
                .header("Accept", "application/json")
                .header("User-Agent", concat!("WinUsage/", env!("CARGO_PKG_VERSION")))
                .call(),
        );
        match result {
            Ok(body) => return parse(&json(&body)?).ok_or(FetchError::UnexpectedResponse),
            // Another stored login may hold the Copilot seat; 404 = no Copilot here.
            Err(e @ (FetchError::Auth(_) | FetchError::Http(404))) => last = e,
            Err(e) => return Err(e),
        }
    }
    Err(match last {
        FetchError::Http(404) => FetchError::Auth(404),
        other => other,
    })
}

fn used_percent(snapshot: &Value) -> Option<f64> {
    if snapshot.get("unlimited").and_then(Value::as_bool) == Some(true) {
        return Some(0.0);
    }
    if let Some(remaining) = number(snapshot.get("percent_remaining")) {
        return Some(100.0 - remaining);
    }
    let total = number(snapshot.get("entitlement")).filter(|t| *t > 0.0)?;
    let left = number(snapshot.get("remaining"))?;
    Some((total - left) / total * 100.0)
}

pub fn parse(response: &Value) -> Option<Usage> {
    // Quotas reset at midnight UTC on the given day.
    let resets_at = iso(response.get("quota_reset_date_utc").and_then(Value::as_str))
        .or_else(|| {
            let date = response.get("quota_reset_date").or_else(|| response.get("limited_user_reset_date"))?.as_str()?;
            iso(Some(&format!("{}T00:00:00Z", date.trim())))
        });
    let percent = response
        .get("quota_snapshots")
        .and_then(|s| s.get(PREMIUM))
        .and_then(used_percent)
        .or_else(|| {
            // Copilot Free without snapshots: what is left of the chat allowance.
            let total = number(response.pointer("/monthly_quotas/chat")).filter(|t| *t > 0.0)?;
            let left = number(response.pointer("/limited_user_quotas/chat"))?;
            Some((total - left) / total * 100.0)
        })?;
    Some(Usage {
        weekly: Some(window(percent, resets_at)),
        weekly_label: Some("30d".into()),
        ..Usage::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_fixture() {
        let value: Value = serde_json::from_str(include_str!("../../assets/fixtures/copilot.json")).unwrap();
        let usage = parse(&value).unwrap();
        assert!(usage.session.is_none());
        let weekly = usage.weekly.unwrap();
        assert_eq!(weekly.percent, 25.0);
        assert!(weekly.resets_at.is_some());
        assert_eq!(usage.weekly_label.as_deref(), Some("30d"));
    }

    #[test]
    fn free_plan_uses_chat_allowance() {
        let value = serde_json::json!({
            "limited_user_reset_date": "2026-12-01",
            "monthly_quotas": {"chat": 50},
            "limited_user_quotas": {"chat": 40}
        });
        assert_eq!(parse(&value).unwrap().weekly.unwrap().percent, 20.0);
    }
}
