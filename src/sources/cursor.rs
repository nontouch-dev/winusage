//! Cursor: the editor's own sign-in (`CURSOR_SESSION_TOKEN`, or the token in
//! `%APPDATA%\Cursor\User\globalStorage\state.vscdb`, which newer builds wrap
//! with Electron safeStorage) + Cursor's dashboard usage endpoints.

use std::path::PathBuf;

use serde_json::Value;

use super::{env, iso, number, oscrypt, sqlite, unix_millis, window};
use crate::usage::{FetchError, Usage, agent, json, read_body};

const CURRENT_PERIOD_URL: &str = "https://api2.cursor.sh/aiserver.v1.DashboardService/GetCurrentPeriodUsage";
const SUMMARY_URL: &str = "https://cursor.com/api/usage-summary";
const TOKEN_KEY: &str = "cursorAuth/accessToken";
const SAFE_STORAGE_PREFIX: &str = "cursor-safe-storage:v1:";

pub fn state_db_path() -> Option<PathBuf> {
    let path = crate::paths::roaming_app_data()?.join("Cursor").join("User").join("globalStorage").join("state.vscdb");
    path.is_file().then_some(path)
}

/// User id from the JWT `sub` claim (`auth0|user_123` -> `user_123`).
fn user_id(jwt: &str) -> Option<String> {
    let payload = oscrypt::base64_decode(jwt.split('.').nth(1)?)?;
    let claims: Value = serde_json::from_slice(&payload).ok()?;
    let sub = claims.get("sub")?.as_str()?;
    Some(sub.rsplit_once('|').map_or(sub, |(_, id)| id).to_string())
}

/// (access token, session cookie value)
fn auth() -> Option<(String, String)> {
    if let Some(token) = env("CURSOR_SESSION_TOKEN") {
        let token = token.strip_prefix("WorkosCursorSessionToken=").unwrap_or(&token).trim().to_string();
        let cookie = token.replace("::", "%3A%3A");
        let access = cookie.split_once("%3A%3A").map_or(token.clone(), |(_, t)| t.to_string());
        let cookie = if cookie.contains("%3A%3A") { cookie } else { format!("{}%3A%3A{access}", user_id(&access)?) };
        return Some((access, cookie));
    }
    let path = state_db_path()?;
    let stored = sqlite::read_item_via_copy(&path, TOKEN_KEY)?;
    let stored = stored.trim().trim_matches('"').to_string();
    let access = match stored.strip_prefix(SAFE_STORAGE_PREFIX) {
        Some(encrypted) => {
            let local_state = crate::paths::roaming_app_data()?.join("Cursor").join("Local State");
            let key = oscrypt::local_state_key(&local_state)?;
            String::from_utf8(oscrypt::decrypt(encrypted, &key)?).ok()?
        }
        None => stored,
    };
    let cookie = format!("{}%3A%3A{access}", user_id(&access)?);
    Some((access, cookie))
}

pub fn fetch() -> Result<Usage, FetchError> {
    let (access, cookie) = auth().ok_or(FetchError::NoCredentials)?;
    let current = read_body(
        agent()
            .post(CURRENT_PERIOD_URL)
            .header("Authorization", &format!("Bearer {access}"))
            .header("Content-Type", "application/json")
            .header("User-Agent", "Mozilla/5.0")
            .send_json(serde_json::json!({})),
    )
    .and_then(|body| parse_current_period(&json(&body)?).ok_or(FetchError::UnexpectedResponse));
    match current {
        Ok(usage) => Ok(usage),
        Err(e) if e.is_auth() => Err(e),
        // Fall back to the web dashboard summary.
        Err(_) => {
            let body = read_body(
                agent()
                    .get(SUMMARY_URL)
                    .header("Cookie", &format!("WorkosCursorSessionToken={cookie}"))
                    .header("User-Agent", "Mozilla/5.0")
                    .call(),
            )?;
            parse_summary(&json(&body)?).ok_or(FetchError::UnexpectedResponse)
        }
    }
}

fn from_plan(plan: &Value, resets_at: Option<std::time::SystemTime>, period: Option<String>) -> Option<Usage> {
    let included = number(plan.get("autoPercentUsed")).or_else(|| number(plan.get("totalPercentUsed")));
    let api = number(plan.get("apiPercentUsed"));
    (included.is_some() || api.is_some()).then(|| Usage {
        session: included.map(|p| window(p, resets_at)),
        session_label: period,
        weekly: api.map(|p| window(p, resets_at)),
        weekly_label: Some("API".into()),
    })
}

pub fn parse_current_period(response: &Value) -> Option<Usage> {
    if response.get("enabled").and_then(Value::as_bool) == Some(false) {
        return None;
    }
    let plan = response.get("planUsage").or_else(|| response.get("plan")).or_else(|| response.pointer("/individualUsage/plan"))?;
    let start = number(response.get("billingCycleStart")).map(|n| n as i64);
    let end = number(response.get("billingCycleEnd")).map(|n| n as i64);
    let period = match (start, end) {
        (Some(s), Some(e)) if e > s => super::duration_label((e - s) / 1000),
        _ => None,
    };
    from_plan(plan, end.and_then(unix_millis), period)
}

pub fn parse_summary(response: &Value) -> Option<Usage> {
    let plan = response.pointer("/individualUsage/plan")?;
    from_plan(plan, iso(response.get("billingCycleEnd").and_then(Value::as_str)), None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_fixture() {
        let value: Value = serde_json::from_str(include_str!("../../assets/fixtures/cursor.json")).unwrap();
        let usage = parse_current_period(&value).unwrap();
        assert!((usage.session.unwrap().percent - 7.08).abs() < 1e-9);
        assert_eq!(usage.session_label.as_deref(), Some("7d"));
        assert_eq!(usage.weekly.unwrap().percent, 0.0);
        assert_eq!(usage.weekly_label.as_deref(), Some("API"));
    }

    #[test]
    fn user_id_from_jwt() {
        // header.payload.signature with payload {"sub":"auth0|user_42"}
        let payload = "eyJzdWIiOiJhdXRoMHx1c2VyXzQyIn0";
        assert_eq!(user_id(&format!("x.{payload}.y")).as_deref(), Some("user_42"));
    }
}
