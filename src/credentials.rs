//! Claude Code OAuth credentials: locate, read, and refresh through the CLI.
//! Adapted from Claude Code Usage Monitor (MIT), see THIRD_PARTY.md.
//!
//! This program never writes the credential file. When the token has expired
//! it asks the Claude CLI to refresh it (`claude -p .`) and reads the file again.

use std::io::Read;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crate::usage::FetchError;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const VERSION_TIMEOUT: Duration = Duration::from_secs(10);
const REFRESH_TIMEOUT: Duration = Duration::from_secs(30);

#[derive(Clone, Debug, PartialEq)]
pub struct Credentials {
    pub access_token: String,
    /// Epoch milliseconds.
    pub expires_at: Option<i64>,
}

impl Credentials {
    pub fn is_expired(&self) -> bool {
        self.expires_at.is_some_and(|expires_at| now_ms() >= expires_at)
    }
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as i64
}

/// `%CLAUDE_CONFIG_DIR%\.credentials.json`, else `~\.claude\.credentials.json`.
pub fn credential_path() -> Option<PathBuf> {
    if let Some(dir) = std::env::var_os("CLAUDE_CONFIG_DIR").filter(|v| !v.is_empty()) {
        let dir = PathBuf::from(dir);
        let dir = if dir.is_relative() {
            std::env::current_dir().ok()?.join(dir)
        } else {
            dir
        };
        return Some(dir.join(".credentials.json"));
    }
    Some(crate::paths::home_dir()?.join(".claude").join(".credentials.json"))
}

pub fn parse_credentials(content: &str) -> Option<Credentials> {
    let json: serde_json::Value = serde_json::from_str(content).ok()?;
    let oauth = json.get("claudeAiOauth")?;
    Some(Credentials {
        access_token: oauth
            .get("accessToken")?
            .as_str()
            .filter(|token| !token.trim().is_empty())?
            .to_string(),
        expires_at: oauth.get("expiresAt").and_then(serde_json::Value::as_i64),
    })
}

pub fn read_credentials(path: &Path) -> Option<Credentials> {
    parse_credentials(&std::fs::read_to_string(path).ok()?)
}

/// A valid (non-expired) access token, refreshing through the CLI if needed.
pub fn valid_token() -> Result<String, FetchError> {
    let path = credential_path().ok_or(FetchError::NoCredentials)?;
    let credentials = read_credentials(&path).ok_or(FetchError::NoCredentials)?;
    if !credentials.is_expired() {
        return Ok(credentials.access_token);
    }
    // The CLI only owns this exact filename; leave custom files alone.
    if path.file_name().is_some_and(|n| n == ".credentials.json") {
        if let Some(dir) = path.parent() {
            refresh_with_cli(dir);
        }
    }
    read_credentials(&path)
        .filter(|c| !c.is_expired())
        .map(|c| c.access_token)
        .ok_or(FetchError::TokenExpired)
}

fn resolve_claude_path() -> String {
    for name in ["claude.cmd", "claude"] {
        if let Ok(output) = Command::new("where.exe")
            .arg(name)
            .creation_flags(CREATE_NO_WINDOW)
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()
        {
            if output.status.success() {
                let stdout = String::from_utf8_lossy(&output.stdout);
                if let Some(path) = stdout.lines().next().map(str::trim).filter(|p| !p.is_empty()) {
                    return path.to_string();
                }
            }
        }
    }
    "claude.cmd".to_string()
}

fn claude_command(path: &str, config_dir: &Path, args: &[&str]) -> Command {
    let mut command = if path.to_ascii_lowercase().ends_with(".cmd") {
        let mut command = Command::new("cmd.exe");
        command.args(["/d", "/c", path]);
        command
    } else {
        Command::new(path)
    };
    command
        .args(args)
        .env("CLAUDE_CONFIG_DIR", config_dir)
        .env_remove("CLAUDECODE")
        .env_remove("CLAUDE_CODE_ENTRYPOINT")
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    command
}

fn refresh_with_cli(config_dir: &Path) -> bool {
    let claude = resolve_claude_path();
    let Some(version) = read_version(&mut claude_command(&claude, config_dir, &["--version"]))
    else {
        return false;
    };
    let mut refresh = claude_command(&claude, config_dir, &["-p", "."]);
    if version >= (2, 0, 63) {
        refresh.arg("--no-session-persistence");
    }
    let Ok(mut child) = refresh.spawn() else {
        return false;
    };
    wait_for(&mut child, REFRESH_TIMEOUT).is_some_and(|status| status.success())
}

/// Parse `2.1.3 (Claude Code)` style output (last matching line wins).
pub fn parse_version(output: &str) -> Option<(u64, u64, u64)> {
    output.lines().rev().find_map(|line| {
        let line = line.trim();
        let line = line.strip_suffix(" (Claude Code)").unwrap_or(line);
        let core = line.split(['-', '+']).next()?;
        let mut parts = core.split('.').map(str::parse::<u64>);
        let version = (parts.next()?.ok()?, parts.next()?.ok()?, parts.next()?.ok()?);
        parts.next().is_none().then_some(version)
    })
}

fn read_version(command: &mut Command) -> Option<(u64, u64, u64)> {
    let start = Instant::now();
    let mut child = command.stdout(Stdio::piped()).spawn().ok()?;
    let stdout = child.stdout.take()?;
    let (sender, receiver) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut output = String::new();
        let result = stdout.take(64 * 1024).read_to_string(&mut output);
        let _ = sender.send(result.ok().map(|_| output));
    });
    if !wait_for(&mut child, VERSION_TIMEOUT)?.success() {
        return None;
    }
    let output = receiver
        .recv_timeout(VERSION_TIMEOUT.saturating_sub(start.elapsed()))
        .ok()??;
    parse_version(&output)
}

fn wait_for(child: &mut Child, timeout: Duration) -> Option<ExitStatus> {
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return Some(status),
            Ok(None) if start.elapsed() < timeout => std::thread::sleep(Duration::from_millis(50)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_cli_credentials() {
        let c = parse_credentials(
            r#"{"claudeAiOauth":{"accessToken":"sk-ant-oat01-x","refreshToken":"r","expiresAt":1800000000000}}"#,
        )
        .unwrap();
        assert_eq!(c.access_token, "sk-ant-oat01-x");
        assert_eq!(c.expires_at, Some(1_800_000_000_000));
    }

    #[test]
    fn rejects_missing_or_blank_token() {
        assert!(parse_credentials(r#"{"claudeAiOauth":{"accessToken":"  "}}"#).is_none());
        assert!(parse_credentials(r#"{"other":{}}"#).is_none());
        assert!(parse_credentials("nope").is_none());
    }

    #[test]
    fn missing_expiry_never_expires() {
        let c = Credentials { access_token: "t".into(), expires_at: None };
        assert!(!c.is_expired());
        let old = Credentials { access_token: "t".into(), expires_at: Some(1) };
        assert!(old.is_expired());
    }

    #[test]
    fn version_parser() {
        assert_eq!(parse_version("2.0.63 (Claude Code)\r\n"), Some((2, 0, 63)));
        assert_eq!(parse_version("banner\n2.1.7\n"), Some((2, 1, 7)));
        assert_eq!(parse_version("3.0.0-beta.1"), Some((3, 0, 0)));
        assert_eq!(parse_version("hello"), None);
    }
}
