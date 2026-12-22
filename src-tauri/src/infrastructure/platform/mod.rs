//! Operating-system integration that differs per platform: terminals, the user's shell PATH,
//! application metadata. Windows-only discovery (registry, PE versions, ShellExecute) stays in
//! `infrastructure::windows`; `.app` bundles and desktop entries are in `apps`.

pub mod apps;

use std::{
    ffi::{OsStr, OsString},
    path::{Path, PathBuf},
};

use crate::{
    error::AppResult,
    infrastructure::process::{self, Console},
};

/// Version recorded in the program's own metadata, without running it: the PE version resource
/// (Windows), the enclosing bundle's `Info.plist` (macOS) or the version in an AppImage's name.
pub fn file_version(exe: &Path) -> Option<String> {
    if cfg!(windows) {
        return super::windows::file_version(exe);
    }
    if cfg!(target_os = "macos") {
        if let Some(v) = apps::bundle_root(exe).and_then(|app| apps::bundle_info(&app)).and_then(|i| i.version) {
            return Some(v);
        }
    }
    apps::version_in_file_name(exe)
}

/// The program a user picked in the file dialog: an `.exe` (Windows), an `.app` bundle or a file in
/// one (macOS, resolved to the bundle's executable), or any executable file. Canonical.
pub fn selected_program(path: &Path) -> Result<PathBuf, &'static str> {
    if !path.is_absolute() {
        return Err("Select an application");
    }
    if cfg!(windows) && !path.extension().is_some_and(|e| e.eq_ignore_ascii_case("exe")) {
        return Err("Select an .exe file");
    }
    let mut path = dunce::canonicalize(path).map_err(|_| "File does not exist")?;
    if cfg!(target_os = "macos") {
        if let Some(app) = apps::bundle_root(&path) {
            path = apps::bundle_info(&app).map(|i| i.executable).ok_or("This application bundle has no executable")?;
        }
    }
    if !path.is_file() {
        return Err("File does not exist");
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&path).map_err(|_| "File does not exist")?.permissions().mode();
        if mode & 0o111 == 0 {
            return Err("The selected file is not executable");
        }
    }
    Ok(path)
}

/// Whether the modifier of the system's own shortcuts is held: the Windows key. Shell overlays
/// such as the input-language switcher (Win+Space) take the focus while it is down and give it
/// back when it is released. No other platform's switcher takes the focus.
pub fn system_shortcut_key_down() -> bool {
    super::windows::win_key_down()
}

/// Whether the bar that holds the tray icon is dark: the Windows taskbar has a theme of its own,
/// apart from the apps' one. Linux panels do not tell; they are mostly dark (GNOME's always was).
/// macOS tints the icon itself.
pub fn tray_bar_is_dark() -> bool {
    super::windows::taskbar_is_dark().unwrap_or(true)
}

/// Calls `changed` whenever [`tray_bar_is_dark`] may have changed. Windows only.
pub fn on_tray_bar_theme_change(changed: impl Fn() + Send + 'static) {
    super::windows::watch_key(super::windows::THEME_KEY, changed);
}

/// Architecture name as the UI shows it (`x64`, `arm64`).
pub fn arch() -> &'static str {
    match std::env::consts::ARCH {
        "x86_64" => "x64",
        "aarch64" => "arm64",
        other => other,
    }
}

/// The Toolbox's own program files, canonical: its AppImage (`$APPIMAGE`) and the running
/// executable. Product discovery skips them: the Toolbox AppImage
/// (`OpenIDEA Toolbox_0.1.2_amd64.AppImage`) matches OpenIDEA's `OpenIDEA*.AppImage`.
pub fn own_program_files() -> Vec<PathBuf> {
    let appimage = std::env::var_os("APPIMAGE").filter(|a| !a.is_empty()).map(PathBuf::from);
    appimage.into_iter().chain(std::env::current_exe().ok()).filter_map(|p| dunce::canonicalize(p).ok()).collect()
}

/// Whether the Toolbox can replace itself. On Linux only the AppImage can: deb and rpm
/// installs belong to the system package manager.
pub fn self_update_supported() -> bool {
    self_update_supported_with(std::env::var_os("APPIMAGE").is_some())
}

fn self_update_supported_with(running_as_appimage: bool) -> bool {
    !cfg!(all(unix, not(target_os = "macos"))) || running_as_appimage
}

/// Whether paths differing only in case name different files: on Linux. Windows and macOS
/// filesystems ignore case by default.
pub fn paths_case_sensitive() -> bool {
    cfg!(all(unix, not(target_os = "macos")))
}

/// A path in the form it is compared in: as is where case matters, lowercase elsewhere.
pub fn path_key(path: &str) -> String {
    if paths_case_sensitive() {
        path.to_string()
    } else {
        path.to_lowercase()
    }
}

/// Passed by the login item, so a start at login stays in the tray.
pub const AUTOSTART_ARG: &str = "--autostart";

/// Whether the popup opens when the Toolbox starts (`args`: its command line). On Linux the tray
/// icon may not exist at all (GNOME without the AppIndicator extension), so a start by hand
/// shows the popup; a start at login stays hidden. Windows and macOS always have the tray.
pub fn opens_popup_at_start(args: impl IntoIterator<Item = OsString>) -> bool {
    cfg!(all(unix, not(target_os = "macos"))) && !args.into_iter().any(|a| a == AUTOSTART_ARG)
}

/// The folder that holds an installation: the `.app` bundle on macOS, else the executable's folder.
pub fn install_root(exe: &Path) -> PathBuf {
    if cfg!(target_os = "macos") {
        if let Some(app) = apps::bundle_root(exe) {
            return app;
        }
    }
    exe.parent().map(Path::to_path_buf).unwrap_or_default()
}

/// Environment changes for every program the Toolbox starts: `(name, None)` removes a variable,
/// `(name, Some(value))` replaces it. Empty except in a Linux AppImage, whose runtime and GTK hook
/// point GSettings, GIO and GTK modules into the Toolbox's own mount: inherited, they break other
/// GTK programs (terminals, file managers), drop the user's GTK theme, and stop working once the
/// Toolbox quits. `APPIMAGE` would make another Tauri app's updater replace the Toolbox file.
pub fn child_env() -> Vec<(OsString, Option<OsString>)> {
    if cfg!(all(unix, not(target_os = "macos"))) {
        appimage_child_env(std::env::vars_os())
    } else {
        Vec::new()
    }
}

/// Variables the AppImage runtime sets about itself.
const APPIMAGE_RUNTIME_VARS: &[&str] = &["APPIMAGE", "APPDIR", "ARGV0", "OWD"];

/// `child_env` for an environment: entries inside `$APPDIR` are dropped from every variable,
/// the runtime's own variables and the hook's empty `GTK_THEME` are removed.
fn appimage_child_env(vars: impl IntoIterator<Item = (OsString, OsString)>) -> Vec<(OsString, Option<OsString>)> {
    let vars: Vec<(OsString, OsString)> = vars.into_iter().collect();
    let get = |name: &str| vars.iter().find(|(k, _)| k == name).map(|(_, v)| PathBuf::from(v));
    let (Some(_), Some(appdir)) = (get("APPIMAGE"), get("APPDIR")) else {
        return Vec::new();
    };
    // A bogus APPDIR (empty, `/`) would strip every path.
    if !appdir.is_absolute() || appdir.parent().is_none() {
        return Vec::new();
    }
    let mut changes = Vec::new();
    for (name, value) in vars {
        if APPIMAGE_RUNTIME_VARS.iter().any(|v| name == *v) || (name == "GTK_THEME" && value.is_empty()) {
            changes.push((name, None));
            continue;
        }
        let entries: Vec<PathBuf> = std::env::split_paths(&value).collect();
        if !entries.iter().any(|e| e.starts_with(&appdir)) {
            continue;
        }
        // Empty entries go too: in PATH one means the working directory.
        let kept: Vec<PathBuf> = entries.into_iter().filter(|e| !e.as_os_str().is_empty() && !e.starts_with(&appdir)).collect();
        changes.push((name, if kept.is_empty() { None } else { std::env::join_paths(kept).ok() }));
    }
    changes
}

/// Opens a folder with the desktop's file manager.
pub fn open_path(path: &Path) -> Result<(), String> {
    #[cfg(all(unix, not(target_os = "macos")))]
    if !child_env().is_empty() {
        return imp::open_with_desktop(path.as_os_str()).map_err(|e| e.message);
    }
    tauri_plugin_opener::open_path(path, None::<&str>).map_err(|e| e.to_string())
}

/// Opens a web page in the default browser.
pub fn open_url(url: &str) -> Result<(), String> {
    #[cfg(all(unix, not(target_os = "macos")))]
    if !child_env().is_empty() {
        return imp::open_with_desktop(OsStr::new(url)).map_err(|e| e.message);
    }
    tauri_plugin_opener::open_url(url, None::<&str>).map_err(|e| e.to_string())
}

/// Opens a terminal whose working directory is `dir`.
pub fn open_terminal(dir: &Path) -> AppResult<()> {
    imp::open_terminal(dir)
}

#[cfg(windows)]
mod imp {
    use super::*;
    use std::path::PathBuf;

    pub fn system32(exe: &str) -> PathBuf {
        let root = std::env::var_os("SystemRoot").map(PathBuf::from).unwrap_or_else(|| r"C:\Windows".into());
        root.join("System32").join(exe)
    }

    /// Windows Terminal when available, otherwise a plain console; WSL folders open in their distro.
    pub fn open_terminal(dir: &Path) -> AppResult<()> {
        if let Some((distro, linux)) = crate::shared::wsl::parse(&dir.to_string_lossy()) {
            let wsl = system32("wsl.exe");
            let args = ["-d", distro.as_str(), "--cd", linux.as_str()];
            return match which::which("wt") {
                Ok(wt) => {
                    let mut all: Vec<&OsStr> = vec![wsl.as_os_str()];
                    all.extend(args.iter().map(OsStr::new));
                    process::spawn(&wt, &all, None, Console::Detached)
                }
                Err(_) => process::spawn(&wsl, &args, None, Console::NewWindow),
            }
            .map(|_| ());
        }
        if let Ok(wt) = which::which("wt") {
            process::spawn(&wt, &[OsStr::new("-d"), dir.as_os_str()], Some(dir), Console::Detached)?;
        } else {
            process::spawn(&system32("cmd.exe"), &[] as &[&str], Some(dir), Console::NewWindow)?;
        }
        Ok(())
    }
}

#[cfg(target_os = "macos")]
mod imp {
    use super::*;

    /// Terminal.app (or the user's `$TERMINAL_APP`, e.g. iTerm, Ghostty) through `open -a`.
    pub fn open_terminal(dir: &Path) -> AppResult<()> {
        let app = std::env::var("TERMINAL_APP").ok().filter(|a| !a.trim().is_empty()).unwrap_or_else(|| "Terminal".into());
        let open = Path::new("/usr/bin/open");
        process::spawn(open, &[OsStr::new("-a"), OsStr::new(&app), dir.as_os_str()], None, Console::Detached)?;
        Ok(())
    }
}

#[cfg(all(unix, not(target_os = "macos")))]
mod imp {
    use super::*;
    use crate::error::AppError;

    /// Terminal emulators and the flag that sets their working directory (`None`: cwd only).
    const TERMINALS: &[(&str, Option<&str>)] = &[
        ("x-terminal-emulator", None),
        ("gnome-terminal", Some("--working-directory")),
        ("kgx", Some("--working-directory")),
        ("ptyxis", Some("--working-directory")),
        ("konsole", Some("--workdir")),
        ("xfce4-terminal", Some("--working-directory")),
        ("tilix", Some("--working-directory")),
        ("kitty", Some("--directory")),
        ("alacritty", Some("--working-directory")),
        ("wezterm", None),
        ("foot", None),
        ("xterm", None),
    ];

    /// `$TERMINAL` first, then the first known emulator on PATH. The folder is always the
    /// working directory too, for emulators without a flag.
    pub fn open_terminal(dir: &Path) -> AppResult<()> {
        if let Some(t) = std::env::var_os("TERMINAL").and_then(|t| which::which(t).ok()) {
            process::spawn(&t, &[] as &[&str], Some(dir), Console::Detached)?;
            return Ok(());
        }
        for (name, flag) in TERMINALS {
            let Ok(exe) = which::which(name) else {
                continue;
            };
            let args: Vec<&OsStr> = match flag {
                Some(f) => vec![OsStr::new(f), dir.as_os_str()],
                None => Vec::new(),
            };
            process::spawn(&exe, &args, Some(dir), Console::Detached)?;
            return Ok(());
        }
        Err(AppError::not_found("No terminal emulator found. Set the TERMINAL environment variable."))
    }

    /// `xdg-open` (or `gio open`) started like any other child, so `child_env` applies: the opener
    /// plugin passes the AppImage environment on to the file manager or browser it starts.
    pub fn open_with_desktop(target: &OsStr) -> AppResult<()> {
        for (program, args) in [("xdg-open", &[][..]), ("gio", &["open"][..])] {
            let Ok(exe) = which::which(program) else {
                continue;
            };
            let mut all: Vec<&OsStr> = args.iter().map(OsStr::new).collect();
            all.push(target);
            process::spawn(&exe, &all, None, Console::Detached)?;
            return Ok(());
        }
        Err(AppError::not_found("No program found to open it. Install xdg-utils."))
    }
}

/// Apps started from the Dock, Finder or a desktop launcher do not get the PATH the user's
/// shell profile builds (Homebrew, nvm, cargo…). Asks the login shell once and appends the
/// directories this process does not have yet. No-op on Windows.
pub fn adopt_login_shell_path() {
    #[cfg(unix)]
    {
        let Some(shell) = std::env::var_os("SHELL").filter(|s| !s.is_empty()) else {
            return;
        };
        let Some(shell_path) = login_shell_path(Path::new(&shell)) else {
            return;
        };
        let current = std::env::var_os("PATH").unwrap_or_default();
        let merged = merge_paths(&current, &shell_path);
        if merged != current {
            tracing::info!("added login shell PATH entries");
            std::env::set_var("PATH", merged);
        }
    }
}

#[cfg(unix)]
fn login_shell_path(shell: &Path) -> Option<std::ffi::OsString> {
    use std::{io::Read, process::Stdio, time::Duration};
    const MARK: &str = "__TOOLBOX_PATH__";
    // Markers isolate PATH from anything the profile prints.
    let mut child = std::process::Command::new(shell)
        .args(["-ilc", &format!("printf '{MARK}%s{MARK}' \"$PATH\"")])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let deadline = std::time::Instant::now() + Duration::from_secs(3);
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if std::time::Instant::now() < deadline => std::thread::sleep(Duration::from_millis(25)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                tracing::warn!(shell = %shell.display(), "login shell did not report PATH in time");
                return None;
            }
        }
    }
    let mut out = String::new();
    child.stdout.take()?.read_to_string(&mut out).ok()?;
    let (_, rest) = out.split_once(MARK)?;
    let (path, _) = rest.split_once(MARK)?;
    (!path.trim().is_empty()).then(|| path.trim().into())
}

/// `current` followed by the entries of `extra` it does not contain, in order.
#[cfg_attr(windows, allow(dead_code))]
fn merge_paths(current: &OsStr, extra: &OsStr) -> std::ffi::OsString {
    let mut dirs: Vec<std::path::PathBuf> = std::env::split_paths(current).collect();
    for d in std::env::split_paths(extra) {
        if !d.as_os_str().is_empty() && !dirs.contains(&d) {
            dirs.push(d);
        }
    }
    std::env::join_paths(dirs).unwrap_or_else(|_| current.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn merges_paths_without_duplicates() {
        let sep = if cfg!(windows) { ";" } else { ":" };
        let cur = format!("/a{sep}/b");
        let extra = format!("/b{sep}/c{sep}{sep}/a");
        let merged = merge_paths(OsStr::new(&cur), OsStr::new(&extra));
        assert_eq!(merged, std::ffi::OsString::from(format!("/a{sep}/b{sep}/c")));
    }

    #[test]
    fn self_update_needs_an_appimage_only_on_linux() {
        assert!(self_update_supported_with(true));
        assert_eq!(self_update_supported_with(false), !cfg!(all(unix, not(target_os = "macos"))));
    }

    #[test]
    fn compares_paths_with_case_only_where_it_matters() {
        assert_eq!(path_key("/home/Me/Code") == path_key("/home/me/code"), !paths_case_sensitive());
        assert_eq!(paths_case_sensitive(), cfg!(all(unix, not(target_os = "macos"))));
    }

    #[test]
    fn own_program_files_include_the_running_executable() {
        let exe = dunce::canonicalize(std::env::current_exe().unwrap()).unwrap();
        assert!(own_program_files().contains(&exe));
    }

    #[test]
    fn popup_opens_at_start_by_hand_on_linux_only() {
        let by_hand = || ["/usr/bin/openidea-toolbox"].map(OsString::from);
        let at_login = || ["/usr/bin/openidea-toolbox", AUTOSTART_ARG].map(OsString::from);
        assert_eq!(opens_popup_at_start(by_hand()), cfg!(all(unix, not(target_os = "macos"))));
        assert!(!opens_popup_at_start(at_login()));
    }

    fn env(pairs: &[(&str, &str)]) -> Vec<(OsString, OsString)> {
        pairs.iter().map(|(k, v)| (OsString::from(k), OsString::from(v))).collect()
    }

    fn change<'a>(changes: &'a [(OsString, Option<OsString>)], name: &str) -> Option<Option<&'a str>> {
        changes.iter().find(|(k, _)| k == name).map(|(_, v)| v.as_ref().map(|v| v.to_str().unwrap()))
    }

    // The values the AppImage runtime and linuxdeploy's GTK hook set.
    #[cfg(unix)]
    #[test]
    fn strips_the_appimage_environment_from_children() {
        let m = "/tmp/.mount_OpenIDabc";
        let vars = env(&[
            ("APPIMAGE", "/home/me/Apps/OpenIDEA Toolbox.AppImage"),
            ("APPDIR", m),
            ("ARGV0", "./toolbox.AppImage"),
            ("OWD", "/home/me"),
            ("GTK_THEME", ""),
            ("GSETTINGS_SCHEMA_DIR", &format!("{m}//usr/share/glib-2.0/schemas")),
            ("GTK_PATH", &format!("{m}//usr/lib/gtk-3.0")),
            ("XDG_DATA_DIRS", &format!("{m}/usr/share:/usr/share:/usr/local/share:")),
            ("PATH", "/usr/local/bin:/usr/bin"),
            ("HOME", "/home/me"),
        ]);
        let changes = appimage_child_env(vars);
        for gone in ["APPIMAGE", "APPDIR", "ARGV0", "OWD", "GTK_THEME", "GSETTINGS_SCHEMA_DIR", "GTK_PATH"] {
            assert_eq!(change(&changes, gone), Some(None), "{gone} is removed");
        }
        assert_eq!(change(&changes, "XDG_DATA_DIRS"), Some(Some("/usr/share:/usr/local/share")));
        assert_eq!(change(&changes, "PATH"), None, "untouched");
        assert_eq!(change(&changes, "HOME"), None, "untouched");
    }

    #[test]
    fn leaves_the_environment_alone_outside_an_appimage() {
        assert!(appimage_child_env(env(&[("GTK_THEME", ""), ("PATH", "/usr/bin")])).is_empty());
        // Only APPDIR (an extracted AppImage or another tool) is not enough, nor is a bogus one.
        assert!(appimage_child_env(env(&[("APPDIR", "/opt/x"), ("GTK_PATH", "/opt/x/lib")])).is_empty());
        assert!(appimage_child_env(env(&[("APPIMAGE", "/a"), ("APPDIR", "/"), ("PATH", "/usr/bin")])).is_empty());
        // A user's own theme stays.
        let kept = appimage_child_env(env(&[("APPIMAGE", "/a"), ("APPDIR", "/tmp/.mount_x"), ("GTK_THEME", "Adwaita:dark")]));
        assert_eq!(change(&kept, "GTK_THEME"), None);
    }

    #[cfg(unix)]
    #[test]
    fn reads_path_from_a_login_shell() {
        let p = login_shell_path(Path::new("/bin/sh")).expect("sh reports PATH");
        assert!(!p.is_empty());
    }
}
