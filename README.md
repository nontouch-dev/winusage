<div align="center">

<img src="./.github/images/logo.webp" alt="WinUsage logo" width="140" height="140">

# WinUsage

**Your AI coding limits, always in sight. Right in the Windows taskbar.**

No more opening dashboards to see how much Claude, Codex or Copilot you have left.
WinUsage puts every limit next to your Start button, so you can keep coding and never get cut off by surprise.

[![Release][release_image]][release_url]
[![WinGet][winget_image]][winget_url]
[![OS][os_image]][release_url]
[![CPU][cpu_image]][release_url]
[![Language][language_image]][repo_url]
[![License][license_image]][license_url]

**English** | [ภาษาไทย](README.th.md)

<br>

<img src="./.github/images/widget.gif" width="100%" alt="WinUsage in the taskbar: Claude Code, Codex, Antigravity and Copilot bars filling up as usage grows">

<sub>Sample data. Up to seven AI tools sit side by side, each in its own colour.</sub>

</div>

---

## ✨ Why you'll love it

- **👀 Always in view.** How much you've used and when it resets, at a glance, all day long.
- **🧩 Feels built in.** It lives *inside* the taskbar: it never floats over your windows and hides along with an auto-hiding taskbar.
- **🤖 All your AI tools together.** Claude Code, Codex, GitHub Copilot, Cursor, Grok, Antigravity and OpenCode Go, side by side.
- **🖱️ Details on hover.** Point at any tool to see exact percentages, the reset time and when it last updated.
- **📏 Never in the way.** Short on space? It shrinks step by step, and steps aside rather than covering your taskbar buttons.
- **🔒 Private by design.** It uses the sign-ins already on your PC. No accounts, no passwords, no server of its own and no tracking.
- **🪶 Tiny.** One small file of about 5 MB. Settings in English or Thai.

---

## 🤖 Supported AI tools

| AI tool | What you need | What it shows |
| --- | --- | --- |
| **Claude Code** *(on by default)* | Claude Code (CLI) installed and signed in | 5-hour and 7-day limits |
| **Codex** | Codex CLI signed in | 5-hour and 7-day limits |
| **GitHub Copilot** | `gh auth login`, or the Copilot CLI | Monthly (30-day) usage |
| **Cursor** | The Cursor app signed in | Billing period and API usage |
| **Grok Build** | Grok CLI signed in | 7-day or 30-day limit |
| **Antigravity** | The Antigravity app signed in | 5-hour and 7-day limits |
| **OpenCode Go** | A paid plan, plus your workspace ID and cookie | 5-hour, plus 7-day or 30-day limits |

Turn tools on or off in Settings. Hover a tool there to see how it signs in.

<details>
<summary>Where exactly does WinUsage look for each sign-in?</summary>

WinUsage only **reads** these. It never changes them.

| AI tool | Where it reads the sign-in |
| --- | --- |
| Claude Code | `%USERPROFILE%\.claude\.credentials.json` (or `%CLAUDE_CONFIG_DIR%`) |
| Codex | `%USERPROFILE%\.codex\auth.json` (or `%CODEX_HOME%`) |
| GitHub Copilot | `COPILOT_GITHUB_TOKEN` / `GH_TOKEN` / `GITHUB_TOKEN`, the Copilot CLI, or `gh auth login` |
| Cursor | `CURSOR_SESSION_TOKEN`, or Cursor's own sign-in |
| Grok Build | `%USERPROFILE%\.grok\auth.json` (or `%GROK_HOME%`) |
| Antigravity | Windows Credential Manager (`gemini:antigravity`) |
| OpenCode Go | `OPENCODE_GO_WORKSPACE_ID` + `OPENCODE_GO_AUTH_COOKIE`, or `%APPDATA%\opencode-go\config.json` |

</details>

---

## 🚀 Get started

### Option 1: WinGet (recommended)

```powershell
winget install nontouch-dev.WinUsage
```

Open a **new** terminal window and run:

```powershell
winusage
```

### Option 2: Download the zip

1. Download `WinUsage-<version>.zip` from [Releases][release_url].
2. Extract it to a folder you'll keep, such as `Documents\WinUsage`.
3. Right-click `winusage.exe` > **Properties** > tick **Unblock** > **OK**.
4. Double-click `winusage.exe`. Your limits appear at the left end of the taskbar. 🎉

> **"Windows protected your PC"?** Click **More info** > **Run anyway**. WinUsage isn't code-signed yet, so Windows doesn't recognise it.

**Tip:** Turn on **Start with Windows** in the menu so it's always there when you sign in.

---

## 🖱️ How to use it

<img src="./.github/images/hover.gif" width="100%" alt="The pointer rests on Claude Code, Codex and Antigravity in turn, and a card with each one's details appears above the taskbar">

| Do this | And you get |
| --- | --- |
| **Hover** a tool on the taskbar | A card with exact numbers, reset time and last update |
| **Left-click** the tray icon | Settings |
| **Right-click** the widget or tray icon | Refresh now, update interval, which screen, Start with Windows, Exit |
| **Hover** the tray icon | Every number in one tooltip |

The tray icon starts in the **^** area next to the clock. Drag it onto the taskbar to keep it in sight.

### ⚙️ Make it yours

Settings has three simple pages:

- **General:** how often to refresh, Start with Windows, English or Thai, and update checks.
- **Provider:** which AI tools to show and the colour of each one.
- **Appearance:** which screen, text size, icon size and style, and spacing.

---

## 🔄 Staying up to date

When a new version is out, WinUsage lets you know once. "Update to x.y.z…" then shows in the menu and a blue banner shows in Settings.

- **Installed with WinGet:** click **Update**. WinUsage closes, updates itself with WinGet and starts again. One click, done.
- **Installed from the zip:** **Update** opens the download page.

Updating from the command line instead (`winget upgrade`, or an app like UniGetUI)? Right-click the tray icon > **Exit** first, so WinGet can replace the file.

Prefer not to be told? Turn off **Check for Updates** in Settings.

---

## 🔒 Privacy and safety

- WinUsage **reads** the sign-in each AI tool already keeps on your PC. It never asks for a password and never changes another app's files.
- It only talks to each AI service's own official server to ask for your usage.
- It has **no server of its own** and collects **no statistics**.
- Once a day it asks GitHub whether a new version exists, and WinGet installs also check whether WinGet has it yet. You can turn update checks off.

> **Good to know:** if your Claude sign-in has expired, WinUsage runs `claude -p .` once so Claude Code can renew it. That uses a tiny bit of your quota.

---

## ❓ FAQ

<details>
<summary><b>Nothing shows on my taskbar</b></summary>

The taskbar may be full. Hover the tray icon: if it says there isn't enough room, switch off a tool or make things smaller in **Appearance**. The taskbar also needs to be at the bottom or top of the screen.
</details>

<details>
<summary><b>A tool says "Not signed in"</b></summary>

Sign in to that tool on this PC first (see [Supported AI tools](#-supported-ai-tools)). For Antigravity, open the app once and click **Refresh now**.
</details>

<details>
<summary><b>Want to check every tool works before you start?</b></summary>

Double-click `check.cmd` in the zip folder. It shows one line per tool, and it's safe to screenshot.
</details>

<details>
<summary><b>Does it work on Windows 10?</b></summary>

It's designed to, but it has only been tested on Windows 11 so far. If you try it on Windows 10, please [let us know](https://github.com/nontouch-dev/winusage/issues).
</details>

<details>
<summary><b>My antivirus or Smart App Control blocks it</b></summary>

WinUsage isn't code-signed yet, so some security tools are cautious. If Smart App Control is on, Windows blocks it with no way through. Please don't turn Smart App Control off for this app: it can't be switched back on without resetting Windows. Code signing is planned.
</details>

---

## 🧹 Uninstall

**Installed with WinGet:** run these **one at a time**. Wait for the first to print "Removed …" or "Nothing to remove." before you run the second.

```powershell
winusage --cleanup
```

```powershell
winget uninstall nontouch-dev.WinUsage
```

**Installed from the zip:** open PowerShell in its folder and run `.\winusage.exe --cleanup`, then delete the folder.

`--cleanup` closes WinUsage and removes its settings and its Start with Windows entry. It never touches your AI tools' sign-ins.

---

## 🛠️ For developers

You need [Rust](https://www.rust-lang.org/) on Windows.

```powershell
cargo build --release      # target\release\winusage.exe
cargo test
```

Double-click `package.cmd` to build the release zip in `dist\`.

<details>
<summary>Command-line options</summary>

| Option | What it does |
| --- | --- |
| `--version` | Show the version |
| `--settings` | Open the settings window |
| `--cleanup` | Close WinUsage and remove its settings and Start with Windows entry |
| `--once [tool…\|all]` | Fetch usage once and print it |
| `--render-png <file> [--all] [--light] [--card <tool>]` | Draw a sample of the widget or a hover card to a PNG |
| `--check-update` | Ask GitHub whether a newer version exists |

</details>

How it works under the hood: [docs/design.md](docs/design.md).
The animations in this README are recorded from HTML with `node .github/demo/record.mjs` (uses Edge or Chrome, nothing to install).

---

## 🙏 Credits

Usage fetching and the way WinUsage sits inside the taskbar are adapted from [Claude Code Usage Monitor](https://github.com/CodeZeno/Claude-Code-Usage-Monitor) (MIT). Other open-source parts are listed in [THIRD_PARTY.md](THIRD_PARTY.md).

AI tool names and logos belong to their owners. They're used only to show which service each bar is for. WinUsage isn't affiliated with or endorsed by any of them.

## 📄 License

[MIT](LICENSE)

<div align="center">

**If WinUsage saves you from a surprise rate limit, give it a ⭐ on GitHub!**

</div>

[repo_url]:       https://github.com/nontouch-dev/winusage
[release_url]:    https://github.com/nontouch-dev/winusage/releases/latest
[release_image]:  https://img.shields.io/github/v/release/nontouch-dev/winusage?style=for-the-badge&label=Version&color=007fff
[winget_url]:     https://github.com/microsoft/winget-pkgs/tree/master/manifests/n/nontouch-dev/WinUsage
[winget_image]:   https://img.shields.io/winget/v/nontouch-dev.WinUsage?style=for-the-badge&label=WinGet&color=0078d4
[os_image]:       https://img.shields.io/badge/OS-Windows_11-brightgreen?style=for-the-badge
[cpu_image]:      https://img.shields.io/badge/CPU-x64-yellow?style=for-the-badge
[language_image]: https://img.shields.io/badge/language-Rust-important?style=for-the-badge
[license_url]:    https://github.com/nontouch-dev/winusage/blob/main/LICENSE
[license_image]:  https://img.shields.io/badge/license-MIT-red?style=for-the-badge
