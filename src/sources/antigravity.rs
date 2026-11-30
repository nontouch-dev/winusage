//! Google Antigravity: the sign-in Antigravity keeps in Windows Credential
//! Manager (`gemini:antigravity`) + its Cloud Code quota endpoints.
//!
//! Unlike Claude Code Usage Monitor, this does not refresh the Google token
//! itself (that would mean extracting Antigravity's OAuth client secret from
//! its installed files). When the stored token has expired the provider
//! reports a login error until Antigravity runs and refreshes it.

use serde_json::Value;

use super::{iso, number, wincred, window};
use crate::usage::{FetchError, LimitWindow, Usage, agent, json, read_body};

const CREDENTIAL_TARGET: &str = "gemini:antigravity";
const ENDPOINTS: [&str; 2] = ["https://daily-cloudcode-pa.googleapis.com", "https://cloudcode-pa.googleapis.com"];
const USER_AGENT: &str = "antigravity/cli/1.4.0";

fn token() -> Result<String, FetchError> {
    let stored = wincred::read(CREDENTIAL_TARGET).ok_or(FetchError::NoCredentials)?;
    let value: Value = serde_json::from_str(&stored).map_err(|_| FetchError::NoCredentials)?;
    let token = value.pointer("/token/access_token").and_then(Value::as_str).unwrap_or_default().trim();
    if token.is_empty() {
        return Err(FetchError::NoCredentials);
    }
    let expired = iso(value.pointer("/token/expiry").and_then(Value::as_str))
        .is_some_and(|expiry| expiry <= std::time::SystemTime::now());
    if expired { Err(FetchError::TokenExpired) } else { Ok(token.to_string()) }
}

fn post(base: &str, method: &str, token: &str, body: Value) -> Result<Value, FetchError> {
    let body = read_body(
        agent()
            .post(&format!("{base}/v1internal:{method}"))
            .header("Authorization", &format!("Bearer {token}"))
            .header("Content-Type", "application/json")
            .header("User-Agent", USER_AGENT)
            .send_json(body),
    )?;
    json(&body)
}

fn fetch_from(base: &str, token: &str) -> Result<Usage, FetchError> {
    let load = post(base, "loadCodeAssist", token, serde_json::json!({"metadata": {"ideType": "ANTIGRAVITY"}}))?;
    let project = load.get("cloudaicompanionProject").and_then(Value::as_str).filter(|p| !p.is_empty());
    if let Some(project) = project {
        if let Ok(summary) = post(base, "retrieveUserQuotaSummary", token, serde_json::json!({"project": project})) {
            if let Some(usage) = parse_summary(&summary) {
                return Ok(usage);
            }
        }
    }
    let body = project.map_or_else(|| serde_json::json!({}), |p| serde_json::json!({"project": p}));
    let models = post(base, "fetchAvailableModels", token, body)?;
    parse_models(&models).ok_or(FetchError::UnexpectedResponse)
}

pub fn fetch() -> Result<Usage, FetchError> {
    let token = token()?;
    let mut last = FetchError::UnexpectedResponse;
    for base in ENDPOINTS {
        match fetch_from(base, &token) {
            Ok(usage) => return Ok(usage),
            Err(e) if e.is_auth() => return Err(e),
            Err(e) => last = e,
        }
    }
    Err(last)
}

fn bucket_window(bucket: &Value) -> Option<LimitWindow> {
    let remaining = number(bucket.get("remainingFraction"))?.clamp(0.0, 1.0);
    Some(window((1.0 - remaining) * 100.0, iso(bucket.get("resetTime").and_then(Value::as_str))))
}

fn usage_from_group(group: &Value) -> Option<Usage> {
    let mut usage = Usage::default();
    for bucket in group.get("buckets")?.as_array()? {
        match bucket.get("window").and_then(Value::as_str).map(str::to_ascii_lowercase).as_deref() {
            Some("5h") => usage.session = bucket_window(bucket),
            Some("weekly") => usage.weekly = bucket_window(bucket),
            _ => {}
        }
    }
    (usage.session.is_some() || usage.weekly.is_some()).then_some(usage)
}

/// The Gemini pool (Antigravity's own models); otherwise the only group.
pub fn parse_summary(response: &Value) -> Option<Usage> {
    let groups = response.get("groups")?.as_array()?;
    let is_gemini = |g: &&Value| {
        g.get("displayName").and_then(Value::as_str).is_some_and(|n| n.to_ascii_lowercase().contains("gemini"))
    };
    groups
        .iter()
        .find(is_gemini)
        .and_then(usage_from_group)
        .or_else(|| (groups.len() == 1).then(|| usage_from_group(&groups[0])).flatten())
}

/// Older fallback: the most-used Gemini model quota as the session row.
pub fn parse_models(response: &Value) -> Option<Usage> {
    let best = response
        .get("models")?
        .as_object()?
        .iter()
        .filter(|(name, _)| name.starts_with("gemini"))
        .filter_map(|(_, info)| bucket_window(info.get("quotaInfo")?))
        .max_by(|a, b| a.percent.total_cmp(&b.percent))?;
    Some(Usage { session: Some(best), ..Usage::default() })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_fixture() {
        let value: Value = serde_json::from_str(include_str!("../../assets/fixtures/antigravity.json")).unwrap();
        let usage = parse_summary(&value).unwrap();
        assert!((usage.session.unwrap().percent - 20.0).abs() < 1e-9);
        assert!((usage.weekly.unwrap().percent - 45.0).abs() < 1e-9);
    }

    #[test]
    fn models_fallback() {
        let value = serde_json::json!({"models": {
            "gemini-a": {"quotaInfo": {"remainingFraction": 0.9}},
            "gemini-b": {"quotaInfo": {"remainingFraction": 0.4, "resetTime": "2027-01-15T12:00:00Z"}},
            "claude-x": {"quotaInfo": {"remainingFraction": 0.0}}
        }});
        let usage = parse_models(&value).unwrap();
        assert!((usage.session.unwrap().percent - 60.0).abs() < 1e-9);
    }
}
