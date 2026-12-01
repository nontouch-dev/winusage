# WinUsage

**English** | [ภาษาไทย](README.th.md)

A small Windows 11/10 program that shows your AI coding usage limits **inside the taskbar**:
for each enabled provider, a logo and one or two bars with percentage and time until reset.

- Lives as a real child window of the taskbar: it never floats over other windows, and it
  hides with the taskbar when auto-hide is on.
- Sits at the far left of the taskbar. If buttons occupy the left edge (left-aligned taskbar),
  it moves right past them, and hides when there is no room rather than overlapping anything.
- Several providers sit side by side, each in its own colour. When the free space before the
  taskbar buttons runs out, the widget compacts step by step: first without reset times, then
  with half-length bars, then logo and bars only (the tray tooltip still has every number).
  If even that does not fit it hides and the tooltip says there is not enough room.
- Reads each provider's own sign-in and asks its official usage endpoint. It never writes
  another app's credentials, has no server of its own and sends no telemetry. The only other
  requests are the optional daily update check against GitHub Releases and, for WinGet
  installs while a new release waits to reach WinGet, an hourly look at `microsoft/winget-pkgs`
  on GitHub (see "Updates").

## Install with WinGet

> The WinGet package is in review
> ([microsoft/winget-pkgs#493323](https://github.com/microsoft/winget-pkgs/pull/493323)).
> Until it is merged, use the zip from Releases.

```powershell
winget install nontouch-dev.WinUsage
```

Then open a new terminal (the first install adds `winusage` to PATH) and run `winusage`.
Without WinGet, download `WinUsage-<version>.zip` from
[Releases](https://github.com/nontouch-dev/winusage/releases), extract it to a folder you keep
and run `winusage.exe`.

## Providers

| Provider | Sign-in it reads | Rows |
| --- | --- | --- |
| Claude Code | `%USERPROFILE%\.claude\.credentials.json` (or `%CLAUDE_CONFIG_DIR%`). An expired token is refreshed by running `claude -p .` | 5h, 7d |
| Codex | `%USERPROFILE%\.codex\auth.json` (or `%CODEX_HOME%`), from `codex login` | 5h, 7d |
| Antigravity | Windows Credential Manager `gemini:antigravity`. Open Antigravity if the login expires | 5h, 7d |
| OpenCode Go | `OPENCODE_GO_WORKSPACE_ID` + `OPENCODE_GO_AUTH_COOKIE`, or `%APPDATA%\opencode-go\config.json` (`workspaceId`, `authCookie`) | 5h, 7d or 30d |
| Cursor | `CURSOR_SESSION_TOKEN`, or Cursor's own sign-in in `state.vscdb` | billing period, API |
| Grok Build | `%USERPROFILE%\.grok\auth.json` (or `%GROK_HOME%`), from `grok login` | 7d or 30d |
| GitHub Copilot | `COPILOT_GITHUB_TOKEN` / `GH_TOKEN` / `GITHUB_TOKEN`, the Copilot CLI or `gh auth login` | 30d |

Only Claude Code is on by default; switch others on in the settings window. Hover a
provider there for how it signs in. Endpoints and response formats follow
[Claude Code Usage Monitor](https://github.com/CodeZeno/Claude-Code-Usage-Monitor).

## Build and run

```powershell
cargo build --release
.\target\release\winusage.exe
```

The single `.exe` (about 5 MB) needs nothing else installed.

To build the release zip, double-click `package.cmd` (it runs
`powershell -ExecutionPolicy Bypass -File scripts\package.ps1`).
It builds with the build machine's paths removed (they would show your Windows user name),
refuses to package if the user name is still in the exe, and writes `dist\WinUsage-<version>.zip`
with the exe, `check.cmd` (double-click: one line per provider, safe to screenshot) and a Thai
guide (`packaging\README-TH.txt`). The files sit at the zip root (no version folder), so the
path WinGet installs to, and the Start with Windows entry pointing at it, stay the same from
one version to the next.

## Controls

- **Left-click the tray icon**: open the settings window (or bring it to the front).
- **Right-click the widget or the tray icon**: Settings…, Refresh now, Update interval
  (1/5/15/60 min), Display (which monitor's taskbar), Show widget, Start with Windows, Exit.
- **Hover a provider on the widget**: a card above the taskbar with exact percentages, reset
  date and time, time left, when it last updated, or the last error. Follows the taskbar's
  light/dark theme and the settings language.
- **Hover the tray icon**: each provider's usage and reset times, or why it failed.
- **New version**: see "Updates" below. A notification appears once per version, the menu
  gets "Update to x.y.z…" and Settings shows a blue banner; Update opens the release page.

The tray icon starts in the `^` overflow area; drag it onto the taskbar to keep it visible.

Settings are stored in `%APPDATA%\WinUsage\settings.json`. On first run they are copied from
an earlier build's folder (`%APPDATA%\OpenUsage`, else `%APPDATA%\ClaudeTaskbarUsage`), and the
old folder is left in place. "Start with Windows" adds `WinUsage` under
`HKCU\Software\Microsoft\Windows\CurrentVersion\Run`; an `OpenUsage` or `ClaudeTaskbarUsage`
entry from an earlier build is replaced by it.

## Updates

When `Cargo.toml` names a `repository` on GitHub, the widget asks
`api.github.com/repos/<owner>/<repo>/releases/latest` once a day (the answer is kept in
`%APPDATA%\WinUsage\update.json`). If that release's tag (`v0.2.0` or `0.2.0`) is newer than
the running build, it shows a notification once, adds "Update to 0.2.0…" to the menu, and the
settings window shows a banner. "Check for Updates" in General turns it off. Without a
`repository` the build never checks and the option is hidden.

What Update does depends on how WinUsage was installed:

- **WinGet, per user** (the exe is under
  `%LOCALAPPDATA%\Microsoft\WinGet\Packages\nontouch-dev.WinUsage_*`): a new version is offered
  only once its manifest has been in `microsoft/winget-pkgs` for 6 hours. A GitHub release
  comes days before the WinGet pull request for it is merged, and the winget source is
  republished some time after the merge. While a release waits, the widget asks
  `api.github.com/repos/microsoft/winget-pkgs/contents/manifests/n/nontouch-dev/WinUsage/<version>`
  at most once an hour. Update opens a console window that runs
  `winget upgrade --id nontouch-dev.WinUsage --exact --source winget` once WinUsage has
  exited, then starts WinUsage again. If winget fails, WinUsage starts again with the current
  version and the window says why and waits for a key. From the settings banner, Update first
  needs unsaved appearance changes saved or discarded, then closes Settings. From the tray
  menu, an open Settings window is brought to the front instead, so its banner does it.
- **WinGet, machine scope** (`%ProgramFiles%\WinGet\Packages`): replacing it needs an
  administrator, so Update opens the release page. Run
  `winget upgrade nontouch-dev.WinUsage` in an administrator terminal after exiting WinUsage.
- **Zip**: Update opens the release page; the app downloads and installs nothing itself.

Upgrading from the command line (`winget upgrade`, `winget upgrade --all`, or a front end
such as UniGetUI) cannot replace the exe while WinUsage runs: right-click its icon > Exit first.

At start, a Start with Windows entry whose exe no longer exists (an upgrade from 0.1.0
removed its versioned folder) is pointed at the running exe.

To publish a version: raise `version` in `Cargo.toml`, run `package.cmd`, push a
`v<version>` tag and create a GitHub Release with the zip attached. Drafts and pre-releases
are not offered.

## Uninstall

Run these one at a time. WinUsage is a windowed program, so the terminal does not wait for
it: after the first command, wait until it prints "Removed …" or "Nothing to remove." before
running the second.

```powershell
winusage --cleanup
```

```powershell
winget uninstall nontouch-dev.WinUsage
```

`--cleanup` closes a running WinUsage and removes what uninstalling leaves behind: the Start
with Windows entry and `%APPDATA%\WinUsage` (settings and update state). It prints what it
removed and never touches other apps' sign-ins. If the settings window has unsaved changes,
close it first. For a zip install, run `.\winusage.exe --cleanup` in its folder, then delete
the folder.

## Settings window

`winusage.exe --settings` (what the tray icon opens) is an egui window styled after the
original HTML mockup, with a fixed width and a height that fits its content. It runs as its
own process so the taskbar widget stays small; it saves `settings.json` and posts a
`WinUsage.Notice` message so the widget reloads at once. Confirmations and warnings appear as
a toast at the bottom of the window.

- **General** (saved immediately): update frequency in minutes, Refresh, Start with Windows,
  language of the settings window (English / ไทย), Check for Updates.
- **Provider** (saved immediately): which providers are shown (at least one stays on), the
  colour of each provider's logo and bars, Reset Colors.
- **Appearance** (saved with Apply; Restore puts the defaults back): which display's taskbar,
  Show Icons, Icon Style (Logo or Tile), font size, icon size, icon corner radius, gaps and
  bar size, all in pixels at 100% scaling.

The bottom line shows the running version and, when the build knows its repository, a GitHub
link that opens the project page.

## App icon

Black and white, following the taskbar theme: `assets/icon/app-dark.svg` (white tile, black
bars) on a dark taskbar and `assets/icon/app-light.svg` (black tile, white bars) on a light one. The tray icon switches when Windows changes theme; the light version is also the exe
icon. Both use a 16-unit grid so they stay crisp at 16, 32, 48, 64 and 256 px, and `build.rs`
renders every `.ico` size from them. Earlier designs (violet tile, outlined frames,
coloured bars) are in `assets/icon/variants/`; `assets/icon/preview.png` compares the current ones.

## Logos

Logos live in `assets/logos/<provider>.svg` and must be single-colour shapes. `build.rs`
rasterises them into alpha masks at build time and the app tints them with the provider colour,
so no SVG code ships in the executable.

## Developer flags

| Flag | Does |
| --- | --- |
| `--version` | Print `WinUsage <version>`. |
| `--cleanup` | Close WinUsage and remove its Start with Windows entry and `%APPDATA%\WinUsage` (see "Uninstall"). |
| `--once [provider…\|all] [--report <file>]` | Fetch usage once and print it (default: enabled providers). `--report` writes the lines to a file instead (cmd.exe cannot redirect a GUI program's output). |
| `--settings` | Open the settings window. |
| `--render-png <file> [--scale 2] [--light] [--tile] [--all] [--compact 0-3] [--card <provider> [--th]]` | Draw sample data on a taskbar-coloured strip, using settings.json's colours and appearance. With `--card`, draw that provider's hover card instead. |
| `--dump-taskbars` | Print taskbars, monitors and the controls measured on each. |
| `--check-update [owner/repo]` | Ask GitHub for the latest release of this build's repository (or the one given) and say whether it is newer. Saves nothing. Debug builds also read `WINUSAGE_UPDATE_REPO` for the whole app. |

Debug builds also treat themselves as a WinGet install whose update is already in
winget-pkgs when `WINUSAGE_FAKE_WINGET` is set, for trying the update flow.

`cargo test` covers every provider's response parser (against redacted sample responses in
`assets/fixtures`), time formatting, retry delays, settings, monitor mapping and the left-slot
placement rules. The design is in [docs/design.md](docs/design.md); publishing notes are in
[docs/store-readiness.md](docs/store-readiness.md).

## Credits

Usage fetching and the taskbar-embedding technique are adapted from
[Claude Code Usage Monitor](https://github.com/CodeZeno/Claude-Code-Usage-Monitor) (MIT);
see [THIRD_PARTY.md](THIRD_PARTY.md). Provider names and logos are trademarks of their owners
and are used only to identify the service whose usage is shown; this project is not affiliated
with them.

## License

[MIT](LICENSE). Third-party code and crates are listed in [THIRD_PARTY.md](THIRD_PARTY.md).
