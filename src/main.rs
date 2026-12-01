#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod card;
mod credentials;
mod ipc;
mod occupancy;
mod paths;
mod poller;
mod providers;
mod render;
mod settings;
mod settings_window;
mod sources;
mod system;
mod taskbar;
mod time;
mod tray;
mod update;
mod usage;
mod winget;

use std::time::SystemTime;

fn attach_parent_console() {
    #[cfg(not(debug_assertions))]
    // SAFETY: AttachConsole has no memory-safety preconditions; failure (no
    // parent console) just leaves stdout unattached.
    unsafe {
        let _ = windows::Win32::System::Console::AttachConsole(
            windows::Win32::System::Console::ATTACH_PARENT_PROCESS,
        );
    }
}

/// `--once [provider ...] [--report <file>]`: fetch usage once and print it
/// (default: the providers enabled in settings, or `--once all`).
///
/// `--report` writes the lines to a file instead. cmd.exe does not hand its
/// pipes or redirections to a GUI-subsystem program, so `check.cmd` uses this.
fn run_once(args: &[String]) -> i32 {
    let report = args.iter().position(|a| a == "--report").and_then(|i| args.get(i + 1));
    if report.is_none() {
        attach_parent_console();
    }
    let requested: Vec<&str> = args
        .iter()
        .skip_while(|a| *a != "--once")
        .skip(1)
        .take_while(|a| !a.starts_with("--"))
        .map(String::as_str)
        .collect();
    let ids: Vec<&'static str> = if requested.contains(&"all") {
        providers::PROVIDERS.iter().map(|p| p.id).collect()
    } else if requested.is_empty() {
        settings::Settings::load().enabled_providers()
    } else {
        providers::PROVIDERS.iter().map(|p| p.id).filter(|id| requested.contains(id)).collect()
    };
    let now = SystemTime::now();
    let mut failures = 0;
    let mut lines = Vec::new();
    for id in ids {
        let Some(provider) = providers::get(id) else { continue };
        match sources::fetch(id) {
            Ok(u) => {
                let rows: Vec<String> = render::block_rows(provider, Some(&u))
                    .into_iter()
                    .map(|(label, w)| match w {
                        Some(w) => {
                            let reset = w
                                .resets_at
                                .map(|at| time::format_duration_long(time::seconds_until(at, now)))
                                .unwrap_or_else(|| "-".into());
                            format!("{label} {:.0}% (resets in {reset})", w.percent)
                        }
                        None => format!("{label} --"),
                    })
                    .collect();
                lines.push(format!("{}: {}", provider.name, rows.join(", ")));
            }
            Err(e) => {
                failures += 1;
                lines.push(format!("{}: {} ({e:?})", provider.name, e.message(provider.name)));
            }
        }
        if report.is_none() {
            println!("{}", lines.last().map_or("", String::as_str));
        }
    }
    if let Some(path) = report {
        let text: String = lines.iter().map(|l| format!("{l}\r\n")).collect();
        if std::fs::write(path, text).is_err() {
            return 2;
        }
    }
    i32::from(failures > 0)
}

/// `--render-png <file> [--scale 1.5] [--light] [--tile] [--all] [--compact 0-3]`: draw the
/// enabled providers (or all with `--all`) with sample data on a
/// taskbar-coloured strip 38 logical px tall. Uses settings.json's colours
/// and appearance. `--card <provider> [--th]` draws that provider's hover
/// card instead.
fn run_render_png(args: &[String]) -> i32 {
    attach_parent_console();
    let value_after = |flag: &str| {
        args.iter().position(|a| a == flag).and_then(|i| args.get(i + 1)).cloned()
    };
    let Some(out) = value_after("--render-png") else {
        eprintln!("usage: --render-png <file.png> [--scale <n>] [--light] [--tile] [--all] [--compact 0-3] [--card <provider> [--th]]");
        return 2;
    };
    let scale: f32 = value_after("--scale").and_then(|s| s.parse().ok()).unwrap_or(1.0);
    let dark = !args.iter().any(|a| a == "--light");
    let saved = settings::Settings::load();
    let mut look = saved.appearance.clone();
    if args.iter().any(|a| a == "--tile") {
        look.icon_style = settings::IconStyle::Tile;
    }
    let compact: u8 = value_after("--compact").and_then(|c| c.parse().ok()).unwrap_or(0);
    let ids: Vec<&'static str> = if args.iter().any(|a| a == "--all") {
        providers::PROVIDERS.iter().map(|p| p.id).collect()
    } else {
        saved.enabled_providers()
    };

    let now = SystemTime::now();
    let hours = |h: u64| Some(now + std::time::Duration::from_secs(h * 3600));
    let samples: Vec<usage::Usage> = ids
        .iter()
        .enumerate()
        .map(|(i, id)| {
            let provider = providers::get(id).expect("known provider");
            let pct = |base: f64| (base + 13.0 * i as f64) % 100.0;
            let first = provider.rows.first().copied().unwrap_or("5h");
            let last = provider.rows.last().copied().unwrap_or("7d");
            usage::Usage {
                session: (provider.rows.len() > 1).then(|| usage::LimitWindow { percent: pct(7.0), resets_at: hours(2) }),
                weekly: Some(usage::LimitWindow { percent: pct(42.0), resets_at: hours(96) }),
                session_label: Some(first.into()),
                weekly_label: Some(last.into()),
            }
        })
        .collect();
    let blocks = ids
        .iter()
        .zip(&samples)
        .map(|(id, sample)| render::Block {
            provider: providers::get(id).expect("known provider"),
            usage: Some(sample),
            stale: false,
            color: saved.color(id),
        })
        .collect();
    if let Some(card_id) = value_after("--card") {
        let Some(index) = ids.iter().position(|id| *id == card_id) else {
            eprintln!("--card: {card_id} is not enabled (try --all)");
            return 2;
        };
        let provider = providers::get(ids[index]).expect("known provider");
        let state = card::CardState {
            provider,
            usage: Some(&samples[index]),
            color: saved.color(provider.id),
            dark,
            now,
            updated: Some(now - std::time::Duration::from_secs(150)),
            error: None,
            thai: args.iter().any(|a| a == "--th"),
        };
        let frame = match render::Renderer::new().and_then(|r| r.render_card(&state, scale)) {
            Ok(frame) => frame,
            Err(e) => {
                eprintln!("render failed: {e}");
                return 1;
            }
        };
        let background = if dark { [0x40, 0x48, 0x58] } else { [0xc8, 0xd0, 0xdc] };
        let pad = (16.0 * scale) as u32;
        return match render::save_preview_png(&frame, background, pad, pad, out.as_ref()) {
            Ok(()) => {
                println!("wrote {out} ({}x{})", frame.width, frame.height);
                0
            }
            Err(e) => {
                eprintln!("save failed: {e}");
                1
            }
        };
    }
    let taskbar = (38.0 * scale).round() as i32;
    let margin = (3.0 * scale).round() as i32;
    let result = render::Renderer::new().and_then(|r| {
        r.render(&render::WidgetState { blocks, now, dark, look: &look, compact }, taskbar - 2 * margin, scale)
    });
    let frame = match result {
        Ok(frame) => frame,
        Err(e) => {
            eprintln!("render failed: {e}");
            return 1;
        }
    };
    let background = if dark { [0x1c, 0x1d, 0x1f] } else { [0xee, 0xee, 0xee] };
    match render::save_preview_png(&frame, background, (12.0 * scale) as u32, margin as u32, out.as_ref()) {
        Ok(()) => {
            println!("wrote {out} ({}x{})", frame.width, frame.height);
            0
        }
        Err(e) => {
            eprintln!("save failed: {e}");
            1
        }
    }
}

/// `--check-update [owner/repo]`: ask GitHub for the latest release of this
/// build's repository (or the one given) and print it. Saves nothing.
fn run_check_update(args: &[String]) -> i32 {
    attach_parent_console();
    let given = args.iter().skip_while(|a| *a != "--check-update").nth(1).filter(|a| !a.starts_with("--"));
    let repo = match given {
        Some(text) => update::parse_repo(text),
        None => update::repo(),
    };
    let Some(repo) = repo else {
        eprintln!("no repository: set `repository` in Cargo.toml or pass owner/repo");
        return 2;
    };
    match update::fetch_latest(&repo) {
        Ok(Some(release)) => {
            let verdict = if update::is_newer(&release.version, update::CURRENT) { "update available" } else { "up to date" };
            println!("{repo}: latest {} ({}), this build {}: {verdict}", release.version, release.url, update::CURRENT);
            0
        }
        Ok(None) => {
            println!("{repo}: no release yet");
            0
        }
        Err(e) => {
            eprintln!("{repo}: {e}");
            1
        }
    }
}

/// `--dump-taskbars`: print taskbars, their monitors and measured controls.
fn run_dump_taskbars() -> i32 {
    attach_parent_console();
    for bar in taskbar::taskbars() {
        let r = bar.rect;
        println!(
            "{} hwnd={:?} rect=[{},{},{},{}] scale={} shown={} tray={:?}",
            bar.label(),
            bar.hwnd.0,
            r.left,
            r.top,
            r.right,
            r.bottom,
            bar.scale(),
            bar.fully_shown(),
            bar.tray_rect().map(|t| (t.left, t.right)),
        );
    }
    let shared: occupancy::Shared = std::sync::Arc::new(std::sync::Mutex::new(None));
    for bar in taskbar::taskbars() {
        occupancy::TARGET.store(bar.hwnd.0 as isize, std::sync::atomic::Ordering::Relaxed);
        *shared.lock().unwrap_or_else(|e| e.into_inner()) = None;
        occupancy::spawn_once_for_debug(&shared, &bar);
        match shared.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
            Some(s) => {
                let rel = |r: &windows::Win32::Foundation::RECT| (r.left - s.bounds.left, r.right - s.bounds.left);
                println!("  {}: occupied={:?}", bar.label(), s.occupied.iter().map(rel).collect::<Vec<_>>());
                println!("  {}: tray={:?}", bar.label(), s.tray.iter().map(rel).collect::<Vec<_>>());
            }
            None => println!("  {}: no sample (hidden or UIA unavailable)", bar.label()),
        }
    }
    0
}

/// Delete `dir` with everything in it. `Ok(false)`: it was not there.
fn remove_dir_if_present(dir: &std::path::Path) -> std::io::Result<bool> {
    match std::fs::remove_dir_all(dir) {
        Ok(()) => Ok(true),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e),
    }
}

/// `--cleanup`: remove what `winget uninstall` (or deleting the folder)
/// leaves behind: the "Start with Windows" entry and `%APPDATA%\WinUsage`.
/// Closes a running WinUsage first. Other apps' sign-ins are never touched.
fn run_cleanup() -> i32 {
    attach_parent_console();
    let mut anything = false;
    // Up to 5 s for `still` to turn false.
    let wait_until_gone = |still: fn() -> bool| {
        for _ in 0..50 {
            if !still() {
                return true;
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        !still()
    };
    // Settings first: with unsaved changes it stays open (and could write
    // settings.json again, or keep the exe busy for winget uninstall).
    if ipc::settings_window_open() {
        ipc::close_settings_window();
        if !wait_until_gone(ipc::settings_window_open) {
            eprintln!("The settings window is still open (unsaved changes?). Close it, then run --cleanup again.");
            return 1;
        }
    }
    if ipc::widget_running() {
        ipc::notify_widget(ipc::Notice::Exit);
        if !wait_until_gone(ipc::widget_running) {
            eprintln!("WinUsage is still running. Exit it from its tray icon, then run --cleanup again.");
            return 1;
        }
        println!("Closed the running WinUsage.");
        anything = true;
    }
    if system::remove_startup_entry() {
        println!("Removed the Start with Windows entry.");
        anything = true;
    }
    let mut code = 0;
    if let Some(dir) = paths::roaming_app_data().map(|p| p.join(settings::APP_DIR)) {
        match remove_dir_if_present(&dir) {
            Ok(true) => {
                println!("Removed {}", dir.display());
                anything = true;
            }
            Ok(false) => {}
            Err(e) => {
                eprintln!(
                    "Could not remove {}: {e}\nClose any window showing that folder and run --cleanup again, or delete the folder by hand.",
                    dir.display()
                );
                code = 1;
            }
        }
    }
    if !anything && code == 0 {
        println!("Nothing to remove.");
    }
    code
}

fn already_running() -> bool {
    use windows::Win32::Foundation::{ERROR_ALREADY_EXISTS, GetLastError};
    use windows::Win32::System::Threading::CreateMutexW;
    // SAFETY: named mutex creation; the handle is intentionally kept for the
    // process lifetime.
    unsafe {
        let handle = CreateMutexW(None, true, ipc::INSTANCE_MUTEX);
        handle.is_ok() && GetLastError() == ERROR_ALREADY_EXISTS
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "--version") {
        attach_parent_console();
        println!("WinUsage {}", update::CURRENT);
        return;
    }
    if args.iter().any(|a| a == "--once") {
        std::process::exit(run_once(&args));
    }
    if args.iter().any(|a| a == "--render-png") {
        std::process::exit(run_render_png(&args));
    }
    if args.iter().any(|a| a == "--dump-taskbars") {
        std::process::exit(run_dump_taskbars());
    }
    if args.iter().any(|a| a == "--check-update") {
        std::process::exit(run_check_update(&args));
    }
    // Before the settings migration below, which would recreate the folder.
    if args.iter().any(|a| a == "--cleanup") {
        std::process::exit(run_cleanup());
    }
    // First run after the rename: bring over settings from the old folder.
    settings::migrate_legacy();
    if args.iter().any(|a| a == "--settings") {
        std::process::exit(settings_window::run());
    }
    if already_running() {
        return;
    }
    system::migrate_legacy_startup();
    system::repair_startup();
    std::process::exit(app::run());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn removes_app_dir_once() {
        let dir = std::env::temp_dir().join(format!("winusage-cleanup-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("settings.json"), "{}").unwrap();
        assert!(remove_dir_if_present(&dir).unwrap());
        assert!(!dir.exists());
        assert!(!remove_dir_if_present(&dir).unwrap());
    }
}
