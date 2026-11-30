//! Claude usage request and response parsing.
//! Adapted from Claude Code Usage Monitor (MIT), see THIRD_PARTY.md.

use std::sync::OnceLock;
use std::time::{Duration, SystemTime};

use serde_json::Value;

use crate::time::parse_iso8601;

const USAGE_URL: &str = "https://api.anthropic.com/api/oauth/usage";

/// One usage window (5-hour session or 7-day week).
#[derive(Clone, Debug, PartialEq)]
pub struct LimitWindow {
    /// 0-100 (may exceed 100 when over the limit).
    pub percent: f64,
    pub resets_at: Option<SystemTime>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Usage {
    /// Short window (Claude's 5 hours). Shown as the first row.
    pub session: Option<LimitWindow>,
    /// Long window (7 days, a month, a billing period). Second row.
    pub weekly: Option<LimitWindow>,
    /// Row labels when they differ from the provider's defaults (e.g. "30d").
    pub session_label: Option<String>,
    pub weekly_label: Option<String>,
}

impl Usage {
    /// Earliest reset time that is still in the future relative to nothing in
    /// particular; callers compare against `now` themselves.
    pub fn reset_times(&self) -> impl Iterator<Item = SystemTime> + '_ {
        [&self.session, &self.weekly]
            .into_iter()
            .filter_map(|w| w.as_ref().and_then(|w| w.resets_at))
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum FetchError {
    /// No credential file, or it has no access token.
    NoCredentials,
    /// Token expired and the Claude CLI could not refresh it.
    TokenExpired,
    /// 401 / 403: the login was rejected.
    Auth(u16),
    /// 429 or 5xx; retry later. `retry_after` comes from the response header.
    Transient { status: u16, retry_after: Option<Duration> },
    /// Any other HTTP status.
    Http(u16),
    Network(String),
    UnexpectedResponse,
}

impl FetchError {
    pub fn is_auth(&self) -> bool {
        matches!(self, Self::NoCredentials | Self::TokenExpired | Self::Auth(_))
    }

    /// Short explanation for the tray tooltip, naming the provider.
    pub fn message(&self, provider: &str) -> String {
        match self {
            Self::NoCredentials => format!("Not signed in to {provider}"),
            Self::TokenExpired => format!("{provider} login expired: sign in again"),
            Self::Auth(code) => format!("{provider} rejected the login (HTTP {code})"),
            Self::Transient { status: 429, .. } => "Rate limited, retrying later".into(),
            Self::Transient { status, .. } => format!("Server error (HTTP {status}), retrying"),
            Self::Http(code) => format!("Unexpected HTTP {code} from usage endpoint"),
            Self::Network(_) => "Network error, retrying".into(),
            Self::UnexpectedResponse => "Unexpected usage response".into(),
        }
    }
}

pub fn agent() -> &'static ureq::Agent {
    static AGENT: OnceLock<ureq::Agent> = OnceLock::new();
    AGENT.get_or_init(|| {
        let tls = ureq::tls::TlsConfig::builder()
            .provider(ureq::tls::TlsProvider::NativeTls)
            .root_certs(ureq::tls::RootCerts::PlatformVerifier)
            .build();
        ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(30)))
            .tls_config(tls)
            .http_status_as_error(false)
            .build()
            .into()
    })
}

/// Body of a successful response; failures classified for the poller
/// (401/403 = login problem, 429/5xx = retry later, honouring Retry-After).
pub fn read_body(result: Result<ureq::http::Response<ureq::Body>, ureq::Error>) -> Result<String, FetchError> {
    let mut response = result.map_err(|e| FetchError::Network(e.to_string()))?;

    let status = response.status().as_u16();
    if !(200..300).contains(&status) {
        let retry_after = response
            .headers()
            .get("retry-after")
            .and_then(|v| v.to_str().ok())
            .and_then(|v| parse_retry_after(v, SystemTime::now()));
        return Err(match status {
            401 | 403 => FetchError::Auth(status),
            429 => FetchError::Transient { status, retry_after },
            s if s >= 500 => FetchError::Transient { status, retry_after },
            s => FetchError::Http(s),
        });
    }

    response.body_mut().read_to_string().map_err(|e| FetchError::Network(e.to_string()))
}

/// Parse a JSON body, or report an unexpected response.
pub fn json(body: &str) -> Result<Value, FetchError> {
    serde_json::from_str(body).map_err(|_| FetchError::UnexpectedResponse)
}

/// GET the Claude usage endpoint with an OAuth access token.
pub fn fetch(token: &str) -> Result<Usage, FetchError> {
    let body = read_body(
        agent()
            .get(USAGE_URL)
            .header("Authorization", &format!("Bearer {token}"))
            .header("anthropic-beta", "oauth-2025-04-20")
            .call(),
    )?;
    parse_usage(&body).ok_or(FetchError::UnexpectedResponse)
}

/// `Retry-After` is either delta-seconds or an HTTP date.
pub fn parse_retry_after(value: &str, now: SystemTime) -> Option<Duration> {
    let value = value.trim();
    if let Ok(secs) = value.parse::<u64>() {
        return Some(Duration::from_secs(secs));
    }
    let at = httpdate::parse_http_date(value).ok()?;
    Some(at.duration_since(now).unwrap_or(Duration::ZERO))
}

fn window_from(value: &Value, percent_key: &str) -> Option<LimitWindow> {
    let percent = value
        .get(percent_key)
        .or_else(|| value.get("utilization"))
        .and_then(Value::as_f64)
        .filter(|p| p.is_finite() && *p >= 0.0)?;
    let resets_at = value
        .get("resets_at")
        .and_then(Value::as_str)
        .and_then(parse_iso8601);
    Some(LimitWindow { percent, resets_at })
}

/// Parse a usage response body. Returns `None` when neither window is present.
pub fn parse_usage(body: &str) -> Option<Usage> {
    let json: Value = serde_json::from_str(body).ok()?;
    let mut usage = Usage {
        session: json.get("five_hour").and_then(|v| window_from(v, "utilization")),
        weekly: json.get("seven_day").and_then(|v| window_from(v, "utilization")),
        ..Usage::default()
    };

    // Newer responses may only carry the `limits` array. Model-scoped entries
    // never replace the all-model session/weekly values.
    if let Some(limits) = json.get("limits").and_then(Value::as_array) {
        for limit in limits {
            let unscoped = limit.get("scope").is_none_or(Value::is_null);
            if !unscoped {
                continue;
            }
            match limit.get("kind").and_then(Value::as_str) {
                Some("session") if usage.session.is_none() => {
                    usage.session = window_from(limit, "percent")
                }
                Some("weekly_all") if usage.weekly.is_none() => {
                    usage.weekly = window_from(limit, "percent")
                }
                _ => {}
            }
        }
    }

    (usage.session.is_some() || usage.weekly.is_some()).then_some(usage)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = include_str!("../assets/fixtures/claude.json");

    #[test]
    fn parses_reference_fixture() {
        let usage = parse_usage(SAMPLE).expect("fixture parses");
        assert_eq!(usage.session.as_ref().unwrap().percent, 42.0);
        assert_eq!(usage.weekly.as_ref().unwrap().percent, 63.0);
        assert_eq!(
            usage.session.unwrap().resets_at,
            parse_iso8601("2027-01-15T10:15:00Z")
        );
        assert_eq!(
            usage.weekly.unwrap().resets_at,
            parse_iso8601("2027-01-18T12:00:00Z")
        );
    }

    #[test]
    fn falls_back_to_unscoped_limits() {
        let body = r#"{
            "five_hour": null,
            "limits": [
                {"kind": "weekly_scoped", "percent": 18, "scope": {"model": {"display_name": "Fable"}}},
                {"kind": "session", "percent": 7, "resets_at": "2027-01-15T10:15:00Z"},
                {"kind": "weekly_all", "utilization": 12.5, "resets_at": null}
            ]
        }"#;
        let usage = parse_usage(body).unwrap();
        assert_eq!(usage.session.unwrap().percent, 7.0);
        let weekly = usage.weekly.unwrap();
        assert_eq!(weekly.percent, 12.5);
        assert_eq!(weekly.resets_at, None);
    }

    #[test]
    fn null_reset_is_allowed() {
        let body = r#"{"five_hour": {"utilization": 0.0, "resets_at": null}}"#;
        let usage = parse_usage(body).unwrap();
        assert_eq!(usage.session.unwrap().resets_at, None);
        assert!(usage.weekly.is_none());
    }

    #[test]
    fn rejects_empty_or_invalid() {
        assert!(parse_usage("{}").is_none());
        assert!(parse_usage("not json").is_none());
        assert!(parse_usage(r#"{"five_hour": {"utilization": "x"}}"#).is_none());
    }

    #[test]
    fn retry_after_seconds_and_date() {
        let now = httpdate::parse_http_date("Wed, 21 Oct 2026 07:28:00 GMT").unwrap();
        assert_eq!(parse_retry_after("120", now), Some(Duration::from_secs(120)));
        assert_eq!(
            parse_retry_after("Wed, 21 Oct 2026 07:29:30 GMT", now),
            Some(Duration::from_secs(90))
        );
        assert_eq!(
            parse_retry_after("Wed, 21 Oct 2026 07:00:00 GMT", now),
            Some(Duration::ZERO)
        );
        assert_eq!(parse_retry_after("soon", now), None);
    }
}
