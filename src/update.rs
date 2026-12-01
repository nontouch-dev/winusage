//! Update check. Once a day the widget process asks GitHub for the latest
//! release of the repository named in Cargo.toml (`repository`) and keeps the
//! answer in `%APPDATA%\WinUsage\update.json`. When that release is newer
//! than this build, the widget shows a one-time tray notification and an
//! "Update to …" menu item, and the settings window shows a banner.
//!
//! Nothing is downloaded or installed: "Update" opens the release page.
//! Without a `repository` in Cargo.toml there is no check at all.

use std::path::PathBuf;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::settings::{APP_DIR, Settings};

/// Version of this build.
pub const CURRENT: &str = env!("CARGO_PKG_VERSION");
/// Ask GitHub at most this often (unauthenticated requests are limited to
/// 60 per hour per IP address).
const CHECK_EVERY: Duration = Duration::from_secs(24 * 3600);
/// How often the background thread wakes to see whether a check is due.
const WAKE_EVERY: Duration = Duration::from_secs(3600);
/// After a version shows up in winget-pkgs, wait this long before offering
/// it to WinGet installs: the winget source is republished some time after
/// the merge, and until then `winget upgrade` finds nothing.
const WINGET_PUBLISH_DELAY: Duration = Duration::from_secs(6 * 3600);

/// The newest release found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Release {
    /// Tag without a leading "v", e.g. "0.2.0".
    pub version: String,
    /// Release page on github.com.
    pub url: String,
}

/// What `update.json` remembers between runs and shares with the settings
/// window process.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct State {
    /// `owner/repo` the answer belongs to (ignored when it no longer matches).
    pub repo: String,
    /// Unix seconds of the last successful check.
    pub checked_at: u64,
    /// Latest release version, empty when the repository has no release.
    pub latest: String,
    pub url: String,
    /// Version the tray notification was already shown for.
    pub notified: String,
    /// Newest version found in winget-pkgs. WinGet installs are offered a
    /// release only once it is there.
    pub winget: String,
    /// Unix seconds when `winget` was first seen in winget-pkgs.
    pub winget_seen_at: u64,
}

fn path() -> Option<PathBuf> {
    Some(crate::paths::roaming_app_data()?.join(APP_DIR).join("update.json"))
}

impl State {
    pub fn load() -> Self {
        path()
            .and_then(|p| std::fs::read_to_string(p).ok())
            .and_then(|text| serde_json::from_str(text.trim_start_matches('\u{feff}')).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) {
        let Some(path) = path() else { return };
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Ok(text) = serde_json::to_string_pretty(self) {
            let tmp = path.with_extension("json.tmp");
            if std::fs::write(&tmp, text).is_ok() {
                let _ = std::fs::rename(&tmp, &path);
            }
        }
    }

    pub fn modified() -> Option<SystemTime> {
        std::fs::metadata(path()?).ok()?.modified().ok()
    }

    /// The remembered release, when it belongs to `repo` and is newer than
    /// this build.
    /// For a WinGet install (`winget`) the release must also have been in
    /// winget-pkgs for `WINGET_PUBLISH_DELAY` at `now` (Unix seconds).
    pub fn newer_release_for(&self, repo: &str, winget: bool, now: u64) -> Option<Release> {
        let published = || {
            let ready = self.winget_seen_at.saturating_add(WINGET_PUBLISH_DELAY.as_secs());
            self.winget == self.latest && (now >= ready || self.winget_seen_at > now) // clock went back
        };
        (self.repo == repo && is_newer(&self.latest, CURRENT) && (!winget || published()))
            .then(|| Release { version: self.latest.clone(), url: self.url.clone() })
    }
}

/// `owner/repo` from "owner/repo" or "https://github.com/owner/repo[.git][/]".
pub fn parse_repo(text: &str) -> Option<String> {
    let text = text.trim();
    let rest = text
        .strip_prefix("https://github.com/")
        .or_else(|| text.strip_prefix("http://github.com/"))
        .unwrap_or(text);
    let rest = rest.trim_end_matches('/');
    let rest = rest.strip_suffix(".git").unwrap_or(rest);
    let mut parts = rest.split('/');
    let (owner, name) = (parts.next()?, parts.next()?);
    let valid = |s: &str| !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c));
    (parts.next().is_none() && valid(owner) && valid(name)).then(|| format!("{owner}/{name}"))
}

/// Repository to check: Cargo.toml's `repository`. Debug builds also take
/// `WINUSAGE_UPDATE_REPO` (for trying the check against another project).
pub fn repo() -> Option<String> {
    #[cfg(debug_assertions)]
    if let Some(repo) = std::env::var("WINUSAGE_UPDATE_REPO").ok().and_then(|r| parse_repo(&r)) {
        return Some(repo);
    }
    parse_repo(env!("CARGO_PKG_REPOSITORY"))
}

/// "v1.2.3", "1.2", "1.2.3-beta" -> [1, 2, 3] / [1, 2] / [1, 2, 3].
pub fn parse_version(text: &str) -> Option<Vec<u64>> {
    let text = text.trim();
    let text = text.strip_prefix(['v', 'V']).unwrap_or(text);
    let core = text.split(['-', '+']).next()?;
    core.split('.').map(|part| part.parse().ok()).collect::<Option<Vec<u64>>>().filter(|v| !v.is_empty())
}

/// True when `latest` is a higher version than `current` (1.0 == 1.0.0).
pub fn is_newer(latest: &str, current: &str) -> bool {
    let (Some(a), Some(b)) = (parse_version(latest), parse_version(current)) else { return false };
    let len = a.len().max(b.len());
    let pad = |v: &[u64]| (0..len).map(|i| v.get(i).copied().unwrap_or(0)).collect::<Vec<_>>();
    pad(&a) > pad(&b)
}

/// The release in a `releases/latest` response. Only github.com pages are
/// accepted as the link; anything else falls back to the repository's
/// releases page.
pub fn parse_release(body: &str, repo: &str) -> Option<Release> {
    let value: serde_json::Value = serde_json::from_str(body).ok()?;
    if value["draft"].as_bool() == Some(true) || value["prerelease"].as_bool() == Some(true) {
        return None;
    }
    let tag = value["tag_name"].as_str()?.trim();
    // Shown in the menu and the banner: only short, version-like tags.
    if tag.len() > 32 {
        return None;
    }
    parse_version(tag)?;
    let version = tag.strip_prefix(['v', 'V']).unwrap_or(tag).to_string();
    let url = value["html_url"]
        .as_str()
        .filter(|u| u.starts_with(&format!("https://github.com/{repo}/")))
        .map_or_else(|| format!("https://github.com/{repo}/releases/latest"), str::to_string);
    Some(Release { version, url })
}

/// Ask GitHub for the latest release. `Ok(None)`: the repository has no
/// (stable) release yet.
pub fn fetch_latest(repo: &str) -> Result<Option<Release>, String> {
    let url = format!("https://api.github.com/repos/{repo}/releases/latest");
    let mut response = crate::usage::agent()
        .get(&url)
        .header("User-Agent", &format!("WinUsage/{CURRENT}"))
        .header("Accept", "application/vnd.github+json")
        .header("X-GitHub-Api-Version", "2022-11-28")
        .call()
        .map_err(|e| e.to_string())?;
    let status = response.status().as_u16();
    if status == 404 {
        return Ok(None);
    }
    if !(200..300).contains(&status) {
        return Err(format!("HTTP {status}"));
    }
    let body = response.body_mut().read_to_string().map_err(|e| e.to_string())?;
    parse_release(&body, repo).map(Some).ok_or_else(|| "unexpected response".to_string())
}

/// The release to offer: checks are on, and update.json holds a newer
/// release for this build's repository.
pub fn pending(settings: &Settings) -> Option<Release> {
    if !settings.check_updates {
        return None;
    }
    State::load().newer_release_for(&repo()?, crate::winget::installed_exe().is_some(), unix_now())
}

/// WinGet installs: remember when winget-pkgs has the latest release, so it
/// can be offered. Asks GitHub only between a release and its WinGet merge.
fn confirm_winget(repo: &str) {
    if crate::winget::installed_exe().is_none() {
        return;
    }
    let mut state = State::load();
    if state.repo != repo || !is_newer(&state.latest, CURRENT) || state.winget == state.latest {
        return;
    }
    if crate::winget::has_manifest(&state.latest) == Ok(true) {
        state.winget = state.latest.clone();
        // A faked install (debug) skips the publish delay.
        state.winget_seen_at = if crate::winget::fake() { 0 } else { unix_now() };
        state.save();
    }
}

fn unix_now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// Background thread: check when due (and the user has not switched checks
/// off), then post `msg` to `controller` so it can offer the update.
pub fn spawn(controller: isize, msg: u32) {
    let Some(repo) = repo() else { return };
    std::thread::spawn(move || {
        loop {
            if Settings::load().check_updates {
                let state = State::load();
                let now = unix_now();
                let due = state.repo != repo
                    || now.saturating_sub(state.checked_at) >= CHECK_EVERY.as_secs()
                    || state.checked_at > now; // clock went back
                if due && let Ok(found) = fetch_latest(&repo) {
                    let (latest, url) = found.map(|r| (r.version, r.url)).unwrap_or_default();
                    let same = state.repo == repo;
                    let notified = if same { state.notified } else { String::new() };
                    let (winget, winget_seen_at) = if same { (state.winget, state.winget_seen_at) } else { (String::new(), 0) };
                    State { repo: repo.clone(), checked_at: now, latest, url, notified, winget, winget_seen_at }.save();
                }
                confirm_winget(&repo);
                post(controller, msg);
            }
            std::thread::sleep(WAKE_EVERY);
        }
    });
}

fn post(controller: isize, msg: u32) {
    use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
    use windows::Win32::UI::WindowsAndMessaging::PostMessageW;
    // SAFETY: posting to the controller window; fails harmlessly once it is gone.
    unsafe {
        let _ = PostMessageW(Some(HWND(controller as *mut _)), msg, WPARAM(0), LPARAM(0));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repo_from_cargo_or_text() {
        assert_eq!(parse_repo("https://github.com/acme/open-usage").as_deref(), Some("acme/open-usage"));
        assert_eq!(parse_repo("https://github.com/acme/open_usage.git/").as_deref(), Some("acme/open_usage"));
        assert_eq!(parse_repo("acme/tool.rs").as_deref(), Some("acme/tool.rs"));
        assert_eq!(parse_repo(""), None);
        assert_eq!(parse_repo("https://gitlab.com/acme/x"), None);
        assert_eq!(parse_repo("acme/x/y"), None);
        assert_eq!(parse_repo("acme/x?y"), None);
    }

    #[test]
    fn versions_compare_by_number() {
        assert!(is_newer("v0.2.0", "0.1.0"));
        assert!(is_newer("0.10.0", "0.9.9"));
        assert!(is_newer("1.0", "0.99.1"));
        assert!(!is_newer("1.0", "1.0.0"));
        assert!(!is_newer("v0.1.0", "0.1.0"));
        assert!(!is_newer("0.1.0", "0.2.0"));
        assert!(is_newer("1.0.0-beta", "0.9.0"));
        assert!(!is_newer("nightly", "0.1.0"));
        assert_eq!(parse_version("V2.25.3"), Some(vec![2, 25, 3]));
    }

    #[test]
    fn release_from_api_response() {
        let body = r#"{"tag_name":"v0.2.0","html_url":"https://github.com/acme/tool/releases/tag/v0.2.0","draft":false,"prerelease":false}"#;
        assert_eq!(
            parse_release(body, "acme/tool"),
            Some(Release { version: "0.2.0".into(), url: "https://github.com/acme/tool/releases/tag/v0.2.0".into() })
        );
        // Links outside the repository's GitHub pages are never opened.
        let odd = r#"{"tag_name":"0.3.0","html_url":"https://example.com/download"}"#;
        assert_eq!(parse_release(odd, "acme/tool").unwrap().url, "https://github.com/acme/tool/releases/latest");
        assert_eq!(parse_release(r#"{"tag_name":"0.3.0","prerelease":true}"#, "acme/tool"), None);
        assert_eq!(parse_release(r#"{"tag_name":"latest"}"#, "acme/tool"), None);
        assert_eq!(parse_release("not json", "acme/tool"), None);
    }

    #[test]
    fn winget_installs_wait_for_the_manifest() {
        let state = State {
            repo: "acme/tool".into(),
            latest: "99.0.0".into(),
            url: "https://github.com/acme/tool/releases/tag/v99.0.0".into(),
            ..State::default()
        };
        let now = 1_000_000;
        assert!(state.newer_release_for("acme/tool", false, now).is_some());
        assert_eq!(state.newer_release_for("acme/tool", true, now), None);
        // Merged 7 h ago: the winget source has had time to publish it.
        let merged = State { winget: "99.0.0".into(), winget_seen_at: now - 7 * 3600, ..state.clone() };
        assert!(merged.newer_release_for("acme/tool", true, now).is_some());
        // Merged 1 h ago: `winget upgrade` may not find it yet.
        let fresh = State { winget_seen_at: now - 3600, ..merged.clone() };
        assert_eq!(fresh.newer_release_for("acme/tool", true, now), None);
        // Clock went back: offer it rather than wait forever.
        let future = State { winget_seen_at: now + 3600, ..merged };
        assert!(future.newer_release_for("acme/tool", true, now).is_some());
        let older = State { winget: "98.0.0".into(), ..state };
        assert_eq!(older.newer_release_for("acme/tool", true, now), None);
    }

    #[test]
    fn remembered_release_must_match_repo_and_be_newer() {
        let state = State {
            repo: "acme/tool".into(),
            latest: "99.0.0".into(),
            url: "https://github.com/acme/tool/releases/tag/v99.0.0".into(),
            ..State::default()
        };
        assert_eq!(state.newer_release_for("acme/tool", false, 0).map(|r| r.version).as_deref(), Some("99.0.0"));
        assert_eq!(state.newer_release_for("acme/other", false, 0), None);
        let current = State { latest: CURRENT.into(), ..state.clone() };
        assert_eq!(current.newer_release_for("acme/tool", false, 0), None);
        let none = State { latest: String::new(), ..state };
        assert_eq!(none.newer_release_for("acme/tool", false, 0), None);
    }
}
