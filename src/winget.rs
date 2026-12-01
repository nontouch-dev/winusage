//! WinGet installs: detection, and the console helper that runs
//! `winget upgrade` once WinUsage has exited.

use std::path::{Path, PathBuf};

/// The package in the winget-pkgs repository.
pub const PACKAGE_ID: &str = "nontouch-dev.WinUsage";

/// `\\?\C:\…` (what `canonicalize` returns) -> `C:\…`.
fn strip_verbatim(path: &Path) -> &Path {
    path.to_str().and_then(|s| s.strip_prefix(r"\\?\")).map_or(path, Path::new)
}

/// The `nontouch-dev.WinUsage_<source>` folder that holds `exe`, when `exe`
/// sits inside one of WinGet's portable package `roots` (compared without
/// regard to ASCII case).
pub fn package_dir_in(exe: &Path, roots: &[PathBuf]) -> Option<PathBuf> {
    let exe = strip_verbatim(exe).to_str()?;
    let prefix = format!("{}_", PACKAGE_ID.to_ascii_lowercase());
    roots.iter().find_map(|root| {
        let root = root.to_str()?.trim_end_matches('\\');
        let head = exe.get(..root.len())?;
        if !head.eq_ignore_ascii_case(root) {
            return None;
        }
        let rest = exe[root.len()..].strip_prefix('\\')?;
        let (dir, _) = rest.split_once('\\')?;
        dir.to_ascii_lowercase().starts_with(&prefix).then(|| PathBuf::from(root).join(dir))
    })
}

/// Where WinGet puts per-user portable packages. Machine-scope installs
/// (`%ProgramFiles%\WinGet\Packages`) are left out on purpose: replacing
/// them needs an administrator, and the helper runs without one (an elevated
/// helper would also restart the widget elevated). They get the release page.
pub fn roots() -> Vec<PathBuf> {
    let Some(root) = crate::paths::local_app_data().map(|p| p.join(r"Microsoft\WinGet\Packages")) else {
        return Vec::new();
    };
    // Resolved like the exe path, so a profile moved behind a junction
    // still matches.
    let resolved = std::fs::canonicalize(&root).map(|r| strip_verbatim(&r).to_path_buf());
    vec![resolved.unwrap_or(root)]
}

/// Debug builds act as a WinGet install whose update is already published
/// when `WINUSAGE_FAKE_WINGET` is set, for trying the update flow.
pub fn fake() -> bool {
    cfg!(debug_assertions) && std::env::var_os("WINUSAGE_FAKE_WINGET").is_some()
}

/// The path this exe was started from, when WinGet installed it (also when
/// started through WinGet's `Links` alias). Debug builds pretend so when
/// `WINUSAGE_FAKE_WINGET` is set, for trying the update flow.
pub fn installed_exe() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    if fake() {
        return Some(exe);
    }
    let real = std::fs::canonicalize(&exe).unwrap_or_else(|_| exe.clone());
    installed_as(&exe, &real, &roots())
}

/// `exe` when its resolved path `real` is in a WinGet package folder. The
/// helper restarts `exe` itself, so the restarted widget has the same path
/// and still matches a Start with Windows entry made from it.
fn installed_as(exe: &Path, real: &Path, roots: &[PathBuf]) -> Option<PathBuf> {
    package_dir_in(real, roots).map(|_| exe.to_path_buf())
}

/// GitHub API address of a version's manifest folder in winget-pkgs.
pub fn manifest_url(version: &str) -> String {
    format!("https://api.github.com/repos/microsoft/winget-pkgs/contents/manifests/n/nontouch-dev/WinUsage/{version}")
}

/// True once winget-pkgs has the manifest for `version` (its PR is merged),
/// so `winget upgrade` can find it. Debug builds say yes when
/// `WINUSAGE_FAKE_WINGET` is set.
pub fn has_manifest(version: &str) -> Result<bool, String> {
    if fake() {
        return Ok(true);
    }
    let response = crate::usage::agent()
        .get(&manifest_url(version))
        .header("User-Agent", &format!("WinUsage/{}", crate::update::CURRENT))
        .header("Accept", "application/vnd.github+json")
        .header("X-GitHub-Api-Version", "2022-11-28")
        .call()
        .map_err(|e| e.to_string())?;
    match response.status().as_u16() {
        200 => Ok(true),
        404 => Ok(false),
        status => Err(format!("HTTP {status}")),
    }
}

/// The cmd.exe command line (after `/c`) that waits for WinUsage to exit,
/// runs `winget upgrade` and starts WinUsage again either way. On failure
/// WinUsage is started before the explanation and the pause, so closing the
/// window with X does not leave it stopped. `&&`/`||` (not `if errorlevel 1`)
/// because winget's error codes are negative. `timeout` comes from `system32`
/// by full path: Git for Windows puts its own `timeout` in PATH. `None` for a
/// path cmd would mangle (`%` expands even inside quotes).
pub fn helper_command(exe: &Path, system32: &Path) -> Option<String> {
    let (exe, system32) = (exe.to_str()?, system32.to_str()?);
    if exe.contains(['%', '"']) || system32.contains(['%', '"']) {
        return None;
    }
    let restart = format!("if exist \"{exe}\" start \"\" \"{exe}\"");
    Some(format!(
        "title WinUsage update & echo Updating WinUsage with winget... & \"{system32}\\timeout.exe\" /t 3 /nobreak >nul & \
         winget upgrade --id {PACKAGE_ID} --exact --source winget --accept-source-agreements && ({restart}) || \
         ({restart} & echo. & echo The update did not finish. winget may not have this version yet, try again later. \
         WinUsage has started again with the current version. & pause)"
    ))
}

/// Start the helper in its own console window. The caller exits right after.
/// False when there is no usable command or the spawn failed.
pub fn start_upgrade(exe: &Path) -> bool {
    let Some(system32) = system32() else { return false };
    helper_command(exe, &system32).is_some_and(|script| spawn_console(&system32, &script))
}

/// `C:WindowsSystem32`
fn system32() -> Option<PathBuf> {
    std::env::var_os("SystemRoot").map(|root| PathBuf::from(root).join("System32"))
}

/// Run `cmd.exe /c <script>` from `system32` in a new console window.
///
/// CreateProcessW rather than `std::process::Command`: Command always hands
/// the child this process's std handles (STARTF_USESTDHANDLES) when it has
/// any, e.g. when WinUsage was started from a terminal. The helper would then
/// read and write that terminal instead of its own window, and `timeout`
/// hangs on it. A zeroed STARTUPINFOW and no handle inheritance give the
/// helper its new console's own handles.
fn spawn_console(system32: &Path, script: &str) -> bool {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{
        CREATE_NEW_CONSOLE, CreateProcessW, PROCESS_INFORMATION, STARTUPINFOW,
    };
    use windows::core::{HSTRING, PWSTR};

    let cmd = system32.join("cmd.exe");
    // /d: no AutoRun; /v:off: no `!` expansion in the exe path; /s /c "…":
    // cmd drops exactly the outer quotes, whatever the script starts with.
    let line = format!("\"{}\" /d /v:off /s /c \"{script}\"", cmd.display());
    let mut line: Vec<u16> = line.encode_utf16().chain([0]).collect();
    let startup = STARTUPINFOW { cb: size_of::<STARTUPINFOW>() as u32, ..Default::default() };
    let mut info = PROCESS_INFORMATION::default();
    // SAFETY: `line` is a writable NUL-terminated buffer that outlives the
    // call; the strings and structs are valid for its duration. The handles
    // returned in `info` are closed right after.
    unsafe {
        let created = CreateProcessW(
            &HSTRING::from(cmd.as_os_str()),
            Some(PWSTR(line.as_mut_ptr())),
            None,
            None,
            false,
            CREATE_NEW_CONSOLE,
            None,
            // cmd looks for programs in the working folder first, so use
            // System32, never a user-writable folder. Not the package folder
            // either: a console sitting in it would stop winget replacing it.
            &HSTRING::from(system32.as_os_str()),
            &startup,
            &mut info,
        );
        if created.is_err() {
            return false;
        }
        let _ = CloseHandle(info.hThread);
        let _ = CloseHandle(info.hProcess);
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    /// The helper must use its own console for input and output, not the
    /// std handles WinUsage happened to get (a terminal or a pipe when it was
    /// started from one). With those, `timeout` and `pause` end at once or
    /// hang, and the text goes to the other terminal.
    #[test]
    #[ignore = "opens a console window for 2 s; run with --ignored"]
    fn helper_console_has_its_own_input() {
        let marker = std::env::temp_dir().join(format!("winusage-console-test-{}.txt", std::process::id()));
        let _ = std::fs::remove_file(&marker);
        let system32 = system32().unwrap();
        let timeout = system32.join("timeout.exe");
        let started = Instant::now();
        assert!(spawn_console(&system32, &format!("\"{}\" /t 2 /nobreak >nul & echo done> \"{}\"", timeout.display(), marker.display())));
        while !marker.exists() && started.elapsed() < Duration::from_secs(15) {
            std::thread::sleep(Duration::from_millis(50));
        }
        let waited = started.elapsed();
        let _ = std::fs::remove_file(&marker);
        assert!(waited < Duration::from_secs(15), "timeout never finished (hung on an inherited handle)");
        assert!(waited >= Duration::from_millis(1500), "timeout returned at once ({waited:?}): input was redirected");
    }

    #[test]
    fn detects_package_dir_case_insensitively() {
        let roots = [PathBuf::from(r"C:\Users\a\AppData\Local\Microsoft\WinGet\Packages")];
        let exe = Path::new(r"\\?\c:\users\A\appdata\local\microsoft\winget\packages\NONTOUCH-DEV.WinUsage_Microsoft.Winget.Source_8wekyb3d8bbwe\winusage.exe");
        assert!(package_dir_in(exe, &roots).is_some());
        let other = Path::new(r"C:\Users\a\AppData\Local\Microsoft\WinGet\Packages\acme.Tool_x\winusage.exe");
        assert_eq!(package_dir_in(other, &roots), None);
        assert_eq!(package_dir_in(Path::new(r"C:\Tools\WinUsage\winusage.exe"), &roots), None);
    }

    #[test]
    fn helper_upgrades_then_restarts() {
        let exe = Path::new(r"C:\P\nontouch-dev.WinUsage_x\winusage.exe");
        let cmd = helper_command(exe, Path::new(r"C:\Windows\System32")).unwrap();
        // Not whatever `timeout` comes first in PATH (Git for Windows has one).
        assert!(cmd.contains(r#"& "C:\Windows\System32\timeout.exe" /t 3 /nobreak >nul &"#));
        let restart = r#"if exist "C:\P\nontouch-dev.WinUsage_x\winusage.exe" start "" "C:\P\nontouch-dev.WinUsage_x\winusage.exe""#;
        // Only the community source: no msstore query or agreement.
        assert!(cmd.contains(&format!(
            "winget upgrade --id nontouch-dev.WinUsage --exact --source winget --accept-source-agreements && ({restart}) || ({restart} & echo."
        )));
        assert!(!cmd.contains("errorlevel"));
        // WinUsage is back before the pause, so closing the window with X
        // does not leave it stopped.
        assert!(cmd.ends_with("& pause)"));
        assert!(cmd.rfind(restart).unwrap() < cmd.find("pause").unwrap());
        assert!(cmd.contains("may not have this version yet"));
        assert!(cmd.find("timeout").unwrap() < cmd.find("winget upgrade").unwrap());
    }

    #[test]
    fn restarts_from_the_path_it_was_started_from() {
        // Started through WinGet's Links alias: detected by the real path,
        // restarted (and compared with the Run value) by the alias.
        let roots = [PathBuf::from(r"C:\L\Microsoft\WinGet\Packages")];
        let link = Path::new(r"C:\L\Microsoft\WinGet\Links\winusage.exe");
        let real = Path::new(r"\\?\C:\L\Microsoft\WinGet\Packages\nontouch-dev.WinUsage_x\winusage.exe");
        assert_eq!(installed_as(link, real, &roots).as_deref(), Some(link));
        assert_eq!(installed_as(link, Path::new(r"C:\Tools\winusage.exe"), &roots), None);
    }

    #[test]
    fn machine_scope_is_not_updated_in_app() {
        let program_files = PathBuf::from(std::env::var_os("ProgramFiles").unwrap());
        assert!(!roots().is_empty());
        assert!(roots().iter().all(|root| !root.starts_with(&program_files)));
    }

    #[test]
    fn manifest_url_points_at_the_version_folder() {
        assert_eq!(
            manifest_url("0.1.1"),
            "https://api.github.com/repos/microsoft/winget-pkgs/contents/manifests/n/nontouch-dev/WinUsage/0.1.1"
        );
    }

    #[test]
    fn helper_refuses_paths_cmd_would_mangle() {
        let system32 = Path::new(r"C:\Windows\System32");
        assert_eq!(helper_command(Path::new(r"C:\Users\50%off\winusage.exe"), system32), None);
        assert_eq!(helper_command(Path::new("C:\\a\"b\\winusage.exe"), system32), None);
        assert_eq!(helper_command(Path::new(r"C:\P\winusage.exe"), Path::new(r"C:\%WIN%\System32")), None);
    }
}
