# Claude Taskbar Usage — new lightweight taskbar widget (Rust)

> This is the original v1 plan, from when the project was a Claude-only widget called Claude
> Taskbar Usage. It has since been renamed WinUsage and grown to several providers, a settings
> window, hover cards and an update check; see the [README](../README.md) for what it does now.
> The mockups mentioned below are not part of this repository.

## Context

The user runs CodeZeno/Claude-Code-Usage-Monitor v2.25.3 to watch Claude Code usage in the
Windows taskbar, but the widget now floats above the taskbar and gets in the way. The user
wants a new, small program that ONLY shows Claude usage embedded inside the taskbar, styled
after their mockup `claude-usage/my-idea/index.html`. Other providers are out of scope for now.
The cloned repo `claude-usage/Claude-Code-Usage-Monitor` (MIT) is the reference.

**Why the old one floats (found in reference code):** it has an auto-eject fallback that turns
the docked widget into a topmost popup at `taskbar.top - h - 6` when the widget is clipped by
the taskbar or overlaps taskbar buttons (`src/window.rs:720-771`, `src/window/positioning.rs:1118-1142`,
`message_loop.rs:656-765`). The Classic theme surface is 46 px tall
(`src/themes/classic-usage-widget.json:24`) but this machine's taskbar is only **38 px**, so it is
always "clipped" and ejected; once a floating placement is saved (`"nest": "floating"` in the
user's settings) it is reused every start. The new app therefore sizes itself to the taskbar and
has **no floating mode at all**.

Machine facts (checked): Windows 11 build 26300, taskbar bottom, **auto-hide on**, icons centered
(`TaskbarAl=1`), Widgets button off, taskbar 38 px at 96 DPI, 2 monitors (DISPLAY2 = primary
1920x1080 with `Shell_TrayWnd`; DISPLAY1 = 1920x1200 below it with `Shell_SecondaryTrayWnd`,
whose `Start` child sits at x=0..48), dark mode, Rust 1.99 installed,
`~/.claude/.credentials.json` exists.

## Decisions (from the user)

- **Rust**, new project; borrow proven logic from the reference (MIT — keep its notice in a
  `THIRD_PARTY.md`).
- Auto-hide: widget is a real child of the taskbar, so it **hides and slides with it**. Never floats.
- Position: **far left** of the taskbar (as in the mockup).
- Monitor: **user picks** which taskbar from the menu; saved by device name.
- v1 extras: **right-click menu** and **system tray icon**. (No hover tooltip, no color thresholds.)

## My calls (correct me)

- Default refresh 5 min (the user's current setting); menu presets 1 / 5 / 15 / 60 min.
- If the left side has no free room (buttons reach the left edge), the widget **hides** rather than
  overlapping buttons or floating; the tray tooltip still shows usage.
- Left-click on the widget does nothing; right-click opens the menu.
- Text follows the mockup (Arial 10 px, scaled by DPI); light taskbar gets dark text.
- Expired token is refreshed the same way as the reference: run `claude -p .` (a 1-token request).

## Scope

In: Claude 5-hour + 7-day usage and reset countdown, embedded rendering, tray icon, context menu
(Refresh now, Update interval, Display, Start with Windows, Exit), settings file, dark/light,
per-monitor DPI, Explorer-restart recovery.

Out (later): other providers, multiple Claude accounts, model-scoped limits (Fable/Opus), extra-usage
credits, Claude desktop-app token cache (DPAPI + AES-GCM), WSL credentials, `/v1/messages` header-probe
fallback, hover tooltip, themes, drag-to-move, auto-updater, installer.

## Project layout

New project folder (git init); this plan is copied to `docs/design.md` there.

```
Cargo.toml        edition 2024; deps: windows 0.62, ureq 3 (native-tls, json), serde, serde_json,
                  image (webp, png); build-dep winresource. Release profile opt-level "z", lto, strip.
build.rs          embed app.manifest + .ico (generated from claude-icon.webp)
app.manifest      PerMonitorV2 DPI; supportedOS Win8/8.1/10 (required for layered CHILD windows)
assets/claude-icon.webp
src/main.rs       single-instance mutex, flags (--once, --render-png <out>), start UI
src/credentials.rs  credential path + parse; CLI refresh
src/usage.rs      HTTP fetch + JSON parse -> Usage { session, weekly: Option<Window{pct, resets_at}> }
src/time.rs       ISO-8601 parser, short duration formatter
src/poller.rs     worker thread: interval, backoff, Retry-After; PostMessage(WM_APP_USAGE)
src/render.rs     Direct2D DC render target + DirectWrite -> 32bpp premultiplied DIB
src/taskbar.rs    find taskbars, map to monitors, embed child, compute left slot
src/occupancy.rs  UI Automation thread measuring taskbar buttons (collision)
src/app.rs        hidden controller window, widget window, timers, message handling
src/tray.rs       Shell_NotifyIcon
src/menu.rs       popup menu
src/settings.rs   %APPDATA%\ClaudeTaskbarUsage\settings.json
src/startup.rs    HKCU\Software\Microsoft\Windows\CurrentVersion\Run, quoted exe path
```

## Behaviour details

### Data (port from reference `src/poller/claude.rs`)
- Credential file: `%CLAUDE_CONFIG_DIR%\.credentials.json` if set, else
  `<FOLDERID_Profile>\.claude\.credentials.json` (`claude.rs:775-792`, `known_folders.rs:19-21`).
  Read `claudeAiOauth.accessToken` (required) and `claudeAiOauth.expiresAt` (epoch ms, optional)
  (`claude.rs:731-743`). Never write this file.
- Request: `GET https://api.anthropic.com/api/oauth/usage`, headers
  `Authorization: Bearer <token>`, `anthropic-beta: oauth-2025-04-20`; ureq agent with
  native-tls + `RootCerts::PlatformVerifier`, 30 s global timeout, `http_status_as_error(false)`
  (`poller.rs:371-390`, `claude.rs:228-260`).
- Parse `five_hour` / `seven_day` = `{utilization: f64 0-100, resets_at: ISO-8601 | null}`;
  if absent use unscoped `limits[]` entries with `kind` `session` / `weekly_all`
  (`claude.rs:289-328`). Port the ISO parser (`poller.rs:429-545`). Test with the reference fixture
  `src/poller/fixtures/claude.json`.
- Expired token (`now_ms >= expiresAt`): refresh via CLI, then re-read the file
  (`claude.rs:526-659`, `claude/cli.rs:9-81`): find `claude.cmd` then `claude` with `where.exe`;
  `claude --version` (10 s); `claude -p .` (+ `--no-session-persistence` if >= 2.0.63), 30 s timeout,
  env `CLAUDE_CONFIG_DIR` = credential folder, remove `CLAUDECODE` and `CLAUDE_CODE_ENTRYPOINT`,
  `CREATE_NO_WINDOW`, stdio null; `.cmd` run through `cmd.exe /d /c`.

### Polling
- Worker thread; results posted to the controller window.
- 401/403/no credentials: pause; each tick resume only if the credential file's modified time
  changed; manual Refresh always tries. Tray tooltip shows the reason.
- 429/5xx/network: keep last values (drawn dimmed); retry after 30 s x 2^(n-1), capped at the
  interval; honour `Retry-After` (seconds or HTTP date, max 15 min; 429 without it = 60 s)
  — simplified from `retry_after.rs`.
- When a `resets_at` passes, poll again after 5 s.
- Redraw the countdown when its displayed unit changes (at least every 60 s).
- Duration text: port `format_duration_short` (`theme_engine/theme_expression.rs:584-628`):
  >=10 d whole days; 1-10 d half-steps (`1.5d`); 10 h-1 d whole hours; 1-10 h half-steps; minutes;
  seconds; `now`. Port its boundary tests (`theme_engine/tests.rs:492-584`).

### Look (from `my-idea/index.html`; logical px x DPI/96)
- Widget height = taskbar thickness - 2 x 3 px; vertically centered. Width computed from content.
- Claude icon: square, full widget height, corner radius 5 px (webp decoded with `image`,
  resized with Lanczos3 per DPI, clipped by a rounded-rect geometry).
- Gap 10 px, then two rows spaced evenly: label `5h` / `7d`, gap 5 px, bar 100 x 6 px fully rounded,
  gap 5 px, text `NN% • 2h` (integer percent).
- Colors: text `rgba(241,241,241,0.6)`, track `rgba(241,241,241,0.1)`, fill `rgb(215,118,85)`.
  Light taskbar (`HKCU\...\Themes\Personalize\SystemUsesLightTheme = 1`, re-read on
  `WM_SETTINGCHANGE`): text `rgba(0,0,0,0.6)`, track `rgba(0,0,0,0.1)`.
- No data yet: empty bars, `--%`. Stale/error: last values at half opacity.
- Rendering: `ID2D1Factory::CreateDCRenderTarget` (B8G8R8A8, `D2D1_ALPHA_MODE_PREMULTIPLIED`),
  `BindDC` to a memory DC holding a 32bpp top-down DIB; grayscale text antialiasing (ClearType
  does not work on alpha). Pixels with alpha 0 are set to alpha 1 so the whole rect takes clicks
  (`positioning.rs:209-219`). Present with `UpdateLayeredWindow(..., AC_SRC_ALPHA, ULW_ALPHA)`.
- `--render-png <file>` renders sample data (fixture) to PNG for comparing with the mockup.

### Taskbar embedding (port from reference)
- Windows:
  - Controller: hidden top-level `WS_POPUP`, `WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE`; receives
    `TaskbarCreated` (`RegisterWindowMessageW`), `WM_SETTINGCHANGE`, `WM_DISPLAYCHANGE`, tray
    callbacks, timers (`window.rs:2475-2495`, `1443-1449`).
  - Widget: `WS_EX_TOOLWINDOW | WS_EX_LAYERED | WS_EX_NOACTIVATE`, created as popup then embedded.
- Find taskbars: `EnumWindows` + class `Shell_TrayWnd` / `Shell_SecondaryTrayWnd`; rect from
  `GetWindowRect` (not `SHAppBarMessage`, can deadlock) (`native_interop.rs:155-188`, `288-295`).
  Map taskbar to monitor by overlap, or nearest monitor when auto-hidden off-screen
  (`native_interop.rs:194-258`). Monitor saved by GDI device name (`\\.\DISPLAY1`).
  Missing saved monitor: use the primary taskbar.
- Embed (`native_interop.rs:320-365`): style `(style & !WS_POPUP) | WS_CHILD | WS_CLIPSIBLINGS`,
  ex-style `(ex | TOOLWINDOW | NOACTIVATE) & !TOPMOST`; skip if already parented with same styles;
  `SetParent`; then toggle `WS_EX_LAYERED` off/on (Win11 fix for the surface ending up under the
  taskbar's composition visual); `SetWindowPos(HWND_TOP, ..., SWP_FRAMECHANGED)`. Keep at top
  sibling (`GetTopWindow(parent) == hwnd`, `positioning.rs:254-278`). Position in taskbar client
  coords via `MapWindowPoints`; only call `SetWindowPos` when rect/z-order differs (v2.24.1 fix
  for mouse-pointer flicker).
- Widget proc: `WM_NCHITTEST -> HTCLIENT`, `WM_MOUSEACTIVATE -> MA_NOACTIVATE`,
  `WM_ERASEBKGND -> 1`, return 0 for `WM_CONTEXTMENU`/`WM_MOUSEWHEEL` (don't forward to Explorer),
  right-button-up -> post to controller to show menu (`message_loop.rs:49-65`).
- Left slot: x = taskbar left + 8 px. Occupancy thread (port `taskbar_collision.rs`): COM MTA,
  `CUIAutomation8` -> `IUIAutomation2`, connection timeout 500 ms, transaction 1000 ms; every 2 s
  `ElementFromHandle(taskbar)` + `FindAllBuildCache(TreeScope_Descendants)` caching bounding rect,
  control type, process id, class name; occupied = Button/SplitButton/CheckBox/RadioButton/ListItem/
  TabItem/MenuItem/Edit not from our process; ignore samples older than 6 s. If occupied controls
  touch the left edge (e.g. left-aligned taskbar with Start at 0..48), place the widget after the
  contiguous run starting at the left edge + 8 px; if it then overlaps anything or the tray, hide.
- Auto-hide: nothing special — the child slides with its parent. Skip occupancy decisions while
  the taskbar is not fully on-screen (`taskbar_collision.rs:290-310`), keep last geometry.
- Fullscreen apps: child shares the taskbar's visibility; nothing to do.
- Recovery: controller timer every 2 s checks: widget `IsWindow`, parent is the chosen taskbar,
  taskbar rect/DPI unchanged; otherwise re-find and re-embed. On `TaskbarCreated`: re-add tray icon,
  recreate widget if destroyed, re-embed (`lifecycle.rs:130-319`). On widget `WM_DESTROY` by
  Explorer: schedule recreation via the controller (`lifecycle.rs:183-198`).
- DPI: process PerMonitorV2; scale = `GetDpiForWindow(taskbar)`/96; handle `WM_DPICHANGED`.

### Tray + menu
- Tray (port `tray_icon.rs`): `NIF_ICON | NIF_MESSAGE | NIF_TIP`, identified by hWnd + uID (no `NIF_GUID`: a GUID is bound to one exe path, which breaks when debug and release builds or a moved exe register it);
  `NIM_MODIFY` falling back to `NIM_ADD`; `NIM_DELETE` on exit. Tooltip
  `Claude · 5h 7% · 7d 12%` or the error text. Callback re-posted before handling (Explorer can
  call back re-entrantly, `lifecycle.rs:108-118`).
- Left-click tray: show/hide widget (persisted). Right-click tray or widget: menu via
  `CreatePopupMenu`/`AppendMenuW`, `SetForegroundWindow`, `TrackPopupMenu(TPM_RIGHTBUTTON |
  TPM_RETURNCMD)`, then `PostMessage(WM_NULL)`:
  Refresh now / Update interval > 1, 5, 15, 60 min / Display > one entry per taskbar
  ("Display 2 (primary)") / Show widget (check) / Start with Windows (check) / Exit.

### Settings
`%APPDATA%\ClaudeTaskbarUsage\settings.json`: `monitor_device`, `poll_interval_ms`, `widget_visible`.
Unknown/invalid values fall back to defaults. Start-with-Windows state lives only in the registry.

## Implementation order

1. Scaffold project, manifest, icon, git init, copy design doc + MIT notice.
2. `time.rs` + `usage.rs` parsing with unit tests (fixture, ISO, duration boundaries).
3. `credentials.rs` + HTTP fetch + CLI refresh; `--once` prints current usage to the console.
4. `render.rs` + `--render-png`; compare with mockup.
5. Controller/widget windows + `taskbar.rs` embedding on the primary taskbar.
6. Tray, menu, settings, startup, monitor selection.
7. `occupancy.rs` collision handling; recovery timer and `TaskbarCreated`.
8. Release build and manual checks below.

## Verification

1. `cargo test` — parsers and formatter.
2. `cargo run -- --once` — percentages and reset times match https://claude.ai/settings/usage.
3. `cargo run -- --render-png out.png` — visually matches the mockup.
4. Exit the old monitor (and turn off its "Start with Windows"), run the release exe:
   - widget sits inside the primary taskbar at the far left, 5h/7d values correct;
   - taskbar auto-hides -> widget hides with it; reveal -> back, never floating;
   - menu Display -> DISPLAY1 moves it to the secondary taskbar without overlapping its Start button;
   - restart Explorer (`Stop-Process -Name explorer`) -> tray icon and widget come back;
   - toggle Start with Windows -> HKCU Run entry added/removed; Exit removes the tray icon;
   - switch Windows to light mode -> text turns dark.
5. Screenshot with computer-use to compare against the mockup.
