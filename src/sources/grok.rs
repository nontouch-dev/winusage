//! Grok Build (xAI): the session the Grok CLI stores in `~/.grok/auth.json`
//! (or `%GROK_HOME%`) + the billing endpoint behind the CLI's `/usage` panel.
//! One shared allowance per billing period.

use std::path::PathBuf;

use serde_json::Value;

use super::{env, env_dir, iso, number, read_json_file, window};
use crate::usage::{FetchError, Usage, agent, json, read_body};

const BILLING_URL: &str = "https://cli-chat-proxy.grok.com/v1/billing?format=credits";

pub fn auth_path() -> Option<PathBuf> {
    match env_dir("GROK_HOME") {
        Some(home) => Some(home.join("auth.json")),
        None => Some(crate::paths::home_dir()?.join(".grok").join("auth.json")),
    }
}

/// xAI sign-in entries only (not identity-provider tokens or API keys);
/// the one that expires last wins.
fn session() -> Option<(String, String)> {
    let entries = read_json_file(&auth_path()?)?;
    entries
        .as_object()?
        .iter()
        .filter(|(scope, _)| {
            *scope == "https://accounts.x.ai/sign-in"
                || scope.strip_prefix("https://auth.x.ai::").is_some_and(|client| !client.is_empty())
        })
        .filter_map(|(_, entry)| {
            let key = entry.get("key")?.as_str()?.trim().to_string();
            (!key.is_empty()).then(|| {
                let user = entry.get("user_id").and_then(Value::as_str).unwrap_or_default().trim().to_string();
                let expires = iso(entry.get("expires_at").and_then(Value::as_str));
                (expires, key, user)
            })
        })
        .max_by_key(|(expires, _, _)| *expires)
        .map(|(_, key, user)| (key, user))
}

pub fn fetch() -> Result<Usage, FetchError> {
    let (token, user) = session().ok_or(FetchError::NoCredentials)?;
    let version = env("GROK_CLIENT_VERSION").unwrap_or_else(|| "1.0.0".into());
    let mut request = agent()
        .get(BILLING_URL)
        .header("Authorization", &format!("Bearer {token}"))
        .header("X-XAI-Token-Auth", "xai-grok-cli")
        .header("x-grok-client-mode", "cli")
        .header("x-grok-client-version", &version);
    if !user.is_empty() {
        request = request.header("x-userid", &user);
    }
    // Expired sessions are refreshed by `grok login` / the CLI itself.
    let body = read_body(request.call())?;
    parse(&json(&body)?).ok_or(FetchError::UnexpectedResponse)
}

pub fn parse(response: &Value) -> Option<Usage> {
    let config = response.get("config")?;
    let period = config.get("currentPeriod");
    let resets_at = iso(period.and_then(|p| p.get("end")).and_then(Value::as_str));
    let percent = number(config.get("creditUsagePercent")).or(resets_at.map(|_| 0.0))?;
    let monthly = period
        .and_then(|p| p.get("type"))
        .and_then(Value::as_str)
        .is_some_and(|t| t.to_ascii_lowercase().contains("monthly"));
    Some(Usage {
        weekly: Some(window(percent, resets_at)),
        weekly_label: Some(if monthly { "30d" } else { "7d" }.into()),
        ..Usage::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_fixture() {
        let value: Value = serde_json::from_str(include_str!("../../assets/fixtures/grok.json")).unwrap();
        let usage = parse(&value).unwrap();
        let weekly = usage.weekly.unwrap();
        assert_eq!(weekly.percent, 48.0);
        assert!(weekly.resets_at.is_some(), "period end with microseconds and +00:00 parses");
        assert_eq!(usage.weekly_label.as_deref(), Some("7d"));
    }
}
