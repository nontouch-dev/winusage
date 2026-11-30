//! Background polling thread: fetches usage on an interval, backs off on
//! errors, pauses on login problems until the credential file changes.

use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::{Duration, Instant, SystemTime};

use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;

use crate::sources;
use crate::usage::{FetchError, Usage};

const RETRY_BASE: Duration = Duration::from_secs(30);
const RATE_LIMIT_DEFAULT: Duration = Duration::from_secs(60);
const RETRY_AFTER_MAX: Duration = Duration::from_secs(15 * 60);
const AFTER_RESET: Duration = Duration::from_secs(5);
const AUTH_RECHECK: Duration = Duration::from_secs(30);
const AUTH_RETRY_BLIND: Duration = Duration::from_secs(15 * 60);

pub enum Command {
    RefreshNow,
    SetInterval(Duration),
}

pub type PollResult = Result<Usage, FetchError>;

pub struct Poller {
    commands: Sender<Command>,
    pub results: Receiver<PollResult>,
}

impl Poller {
    pub fn send(&self, command: Command) {
        let _ = self.commands.send(command);
    }
}

/// Delay before the next poll after a failure (`attempt` starts at 1).
pub fn retry_delay(error: &FetchError, attempt: u32, interval: Duration) -> Duration {
    let backoff = RETRY_BASE
        .saturating_mul(1u32 << attempt.saturating_sub(1).min(16))
        .min(interval);
    match error {
        FetchError::Transient { status, retry_after } => {
            let floor = match retry_after {
                Some(after) => (*after).min(RETRY_AFTER_MAX),
                None if *status == 429 => RATE_LIMIT_DEFAULT,
                None => Duration::ZERO,
            };
            backoff.max(floor)
        }
        FetchError::Network(_) => backoff,
        _ => interval,
    }
}

/// Delay before the next poll after a success: the interval, or shortly
/// after the next reset so the bar drops back to zero promptly.
pub fn success_delay(usage: &Usage, interval: Duration, now: SystemTime) -> Duration {
    usage
        .reset_times()
        .filter_map(|at| at.duration_since(now).ok())
        .map(|d| d + AFTER_RESET)
        .fold(interval, Duration::min)
}

/// Start polling one provider. Dropping the `Poller` stops the thread.
pub fn spawn(provider: &'static str, notify_hwnd: isize, notify_msg: u32, interval: Duration) -> Poller {
    let (cmd_tx, cmd_rx) = channel::<Command>();
    let (res_tx, res_rx) = channel::<PollResult>();
    std::thread::spawn(move || run(provider, cmd_rx, res_tx, notify_hwnd, notify_msg, interval));
    Poller { commands: cmd_tx, results: res_rx }
}

fn run(
    provider: &'static str,
    commands: Receiver<Command>,
    results: Sender<PollResult>,
    hwnd: isize,
    msg: u32,
    mut interval: Duration,
) {
    let mut next = Instant::now();
    let mut attempt: u32 = 0;
    // When login failed: (when, the credential signature at that moment).
    let mut auth_paused: Option<(Instant, Option<SystemTime>)> = None;

    loop {
        let wait = next.saturating_duration_since(Instant::now());
        let forced = match commands.recv_timeout(wait) {
            Ok(Command::RefreshNow) => true,
            Ok(Command::SetInterval(d)) => {
                interval = d;
                if auth_paused.is_none() && attempt == 0 {
                    next = Instant::now() + interval;
                }
                continue;
            }
            Err(RecvTimeoutError::Timeout) => false,
            Err(RecvTimeoutError::Disconnected) => return,
        };

        if let Some((since, signature)) = &auth_paused {
            // Retry when the sign-in changed; logins without a file signature
            // (Credential Manager) are retried every AUTH_RETRY_BLIND.
            let changed = match signature {
                Some(_) => sources::credential_signature(provider) != *signature,
                None => since.elapsed() >= AUTH_RETRY_BLIND,
            };
            if !forced && !changed {
                next = Instant::now() + AUTH_RECHECK;
                continue;
            }
        }

        let result = sources::fetch(provider);
        let now = Instant::now();
        match &result {
            Ok(u) => {
                attempt = 0;
                auth_paused = None;
                next = now + success_delay(u, interval, SystemTime::now());
            }
            Err(e) if e.is_auth() => {
                attempt = 0;
                auth_paused = Some((now, sources::credential_signature(provider)));
                next = now + AUTH_RECHECK;
            }
            Err(e) => {
                attempt = attempt.saturating_add(1);
                next = now + retry_delay(e, attempt, interval);
            }
        }
        if results.send(result).is_err() {
            return;
        }
        // SAFETY: posting to a window owned by the UI thread; failure is harmless.
        unsafe {
            let _ = PostMessageW(Some(HWND(hwnd as *mut _)), msg, WPARAM(0), LPARAM(0));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::usage::LimitWindow;

    const FIVE_MIN: Duration = Duration::from_secs(300);

    #[test]
    fn backoff_doubles_and_caps_at_interval() {
        let e = FetchError::Network("x".into());
        assert_eq!(retry_delay(&e, 1, FIVE_MIN), Duration::from_secs(30));
        assert_eq!(retry_delay(&e, 2, FIVE_MIN), Duration::from_secs(60));
        assert_eq!(retry_delay(&e, 4, FIVE_MIN), Duration::from_secs(240));
        assert_eq!(retry_delay(&e, 9, FIVE_MIN), FIVE_MIN);
    }

    #[test]
    fn retry_after_is_honoured_and_capped() {
        let limited = FetchError::Transient { status: 429, retry_after: None };
        assert_eq!(retry_delay(&limited, 1, FIVE_MIN), Duration::from_secs(60));
        let told = FetchError::Transient { status: 503, retry_after: Some(Duration::from_secs(200)) };
        assert_eq!(retry_delay(&told, 1, FIVE_MIN), Duration::from_secs(200));
        let huge = FetchError::Transient { status: 429, retry_after: Some(Duration::from_secs(9999)) };
        assert_eq!(retry_delay(&huge, 1, FIVE_MIN), RETRY_AFTER_MAX);
    }

    #[test]
    fn polls_soon_after_an_upcoming_reset() {
        let now = SystemTime::now();
        let usage = Usage {
            session: Some(LimitWindow { percent: 50.0, resets_at: Some(now + Duration::from_secs(60)) }),
            weekly: Some(LimitWindow { percent: 5.0, resets_at: Some(now + Duration::from_secs(86400)) }),
            ..Usage::default()
        };
        assert_eq!(success_delay(&usage, FIVE_MIN, now), Duration::from_secs(65));
        let past = Usage {
            session: Some(LimitWindow { percent: 50.0, resets_at: Some(now - Duration::from_secs(10)) }),
            weekly: None,
            ..Usage::default()
        };
        assert_eq!(success_delay(&past, FIVE_MIN, now), FIVE_MIN);
    }
}
