//! Windows-specific discovery helpers: Uninstall registry keys and PE file versions.

#[derive(Debug, Clone, Default)]
pub struct UninstallEntry {
    pub key_name: String,
    pub display_name: String,
    pub install_location: Option<String>,
    pub display_icon: Option<String>,
    pub uninstall_string: Option<String>,
}

/// All entries from HKCU/HKLM `...\Uninstall` (native and WOW6432Node views).
#[cfg(windows)]
pub fn uninstall_entries() -> Vec<UninstallEntry> {
    use winreg::{
        enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, KEY_WOW64_32KEY, KEY_WOW64_64KEY},
        RegKey,
    };
    const PATH: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall";
    let mut out = Vec::new();
    for hive in [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE] {
        for view in [KEY_WOW64_64KEY, KEY_WOW64_32KEY] {
            let Ok(root) = RegKey::predef(hive).open_subkey_with_flags(PATH, KEY_READ | view) else {
                continue;
            };
            for name in root.enum_keys().filter_map(Result::ok) {
                let Ok(key) = root.open_subkey_with_flags(&name, KEY_READ | view) else {
                    continue;
                };
                let Ok(display_name) = key.get_value::<String, _>("DisplayName") else {
                    continue;
                };
                out.push(UninstallEntry {
                    key_name: name,
                    display_name,
                    install_location: key.get_value::<String, _>("InstallLocation").ok().filter(|s| !s.is_empty()),
                    display_icon: key.get_value::<String, _>("DisplayIcon").ok().filter(|s| !s.is_empty()),
                    uninstall_string: key.get_value::<String, _>("UninstallString").ok().filter(|s| !s.is_empty()),
                });
            }
        }
    }
    out
}

#[cfg(not(windows))]
pub fn uninstall_entries() -> Vec<UninstallEntry> {
    Vec::new()
}

/// Reads `FileVersion` from the PE fixed version resource, without spawning the program.
#[cfg(windows)]
pub fn file_version(path: &std::path::Path) -> Option<String> {
    use std::{ffi::c_void, os::windows::ffi::OsStrExt};
    use windows_sys::Win32::Storage::FileSystem::{GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW, VS_FIXEDFILEINFO};

    let wide: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
    // SAFETY: `wide` is NUL-terminated and outlives the calls; the buffer is sized by
    // GetFileVersionInfoSizeW, and VerQueryValueW returns a pointer into that buffer, which we
    // read only while `buf` is alive and only after checking the reported length.
    unsafe {
        let mut handle = 0u32;
        let size = GetFileVersionInfoSizeW(wide.as_ptr(), &mut handle);
        if size == 0 {
            return None;
        }
        let mut buf = vec![0u8; size as usize];
        if GetFileVersionInfoW(wide.as_ptr(), 0, size, buf.as_mut_ptr() as *mut c_void) == 0 {
            return None;
        }
        let mut info: *mut c_void = std::ptr::null_mut();
        let mut len = 0u32;
        let root: [u16; 2] = [b'\\' as u16, 0];
        if VerQueryValueW(buf.as_ptr() as *const c_void, root.as_ptr(), &mut info, &mut len) == 0
            || info.is_null()
            || (len as usize) < std::mem::size_of::<VS_FIXEDFILEINFO>()
        {
            return None;
        }
        let fixed = &*(info as *const VS_FIXEDFILEINFO);
        if fixed.dwSignature != 0xFEEF_04BD {
            return None;
        }
        let (ms, ls) = (fixed.dwFileVersionMS, fixed.dwFileVersionLS);
        let parts = [ms >> 16, ms & 0xffff, ls >> 16, ls & 0xffff];
        if parts.iter().all(|p| *p == 0) {
            return None;
        }
        // Drop a trailing `.0` build segment: 0.1.58.0 → 0.1.58.
        let n = if parts[3] == 0 { 3 } else { 4 };
        Some(parts[..n].iter().map(u32::to_string).collect::<Vec<_>>().join("."))
    }
}

#[cfg(not(windows))]
pub fn file_version(_path: &std::path::Path) -> Option<String> {
    None
}

/// HKCU key with the user's theme choices.
pub const THEME_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize";

/// Whether the taskbar is dark ("Windows mode" in Settings), if Windows records it.
#[cfg(windows)]
pub fn taskbar_is_dark() -> Option<bool> {
    let key = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER).open_subkey(THEME_KEY).ok()?;
    key.get_value::<u32, _>("SystemUsesLightTheme").ok().map(|light| light == 0)
}

#[cfg(not(windows))]
pub fn taskbar_is_dark() -> Option<bool> {
    None
}

/// Calls `changed` each time a value of this HKCU key changes, from a thread that sleeps in between.
#[cfg(windows)]
pub fn watch_key(path: &'static str, changed: impl Fn() + Send + 'static) {
    use windows_sys::Win32::System::Registry::{RegNotifyChangeKeyValue, REG_NOTIFY_CHANGE_LAST_SET};
    std::thread::spawn(move || {
        let hkcu = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER);
        let Ok(key) = hkcu.open_subkey_with_flags(path, winreg::enums::KEY_NOTIFY) else { return };
        // SAFETY: the handle stays open for the whole loop; without an event the call blocks.
        while unsafe { RegNotifyChangeKeyValue(key.raw_handle() as _, 0, REG_NOTIFY_CHANGE_LAST_SET, std::ptr::null_mut(), 0) } == 0 {
            changed();
        }
    });
}

#[cfg(not(windows))]
pub fn watch_key(_: &'static str, _: impl Fn() + Send + 'static) {}

/// Whether either Windows key is held down right now.
#[cfg(windows)]
pub fn win_key_down() -> bool {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LWIN, VK_RWIN};
    // The high bit (a negative result) means "down". SAFETY: reads the key state; no pointers.
    let down = |vk: u16| unsafe { GetAsyncKeyState(i32::from(vk)) } < 0;
    down(VK_LWIN) || down(VK_RWIN)
}

#[cfg(not(windows))]
pub fn win_key_down() -> bool {
    false
}

/// Starts a program through the shell, so Windows shows the UAC prompt when the program
/// (or the `runas` verb) needs elevation. `params` is a full command-line tail.
#[cfg(windows)]
pub fn shell_execute(file: &std::path::Path, params: &str, cwd: Option<&std::path::Path>, elevate: bool) -> Result<(), String> {
    use std::{ffi::OsStr, os::windows::ffi::OsStrExt};
    use windows_sys::Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL};

    let wide = |s: &OsStr| s.encode_wide().chain(Some(0)).collect::<Vec<u16>>();
    let verb = wide(OsStr::new(if elevate { "runas" } else { "open" }));
    let file_w = wide(file.as_os_str());
    let params_w = wide(OsStr::new(params));
    let cwd_w = cwd.map(|c| wide(c.as_os_str()));
    // SAFETY: every pointer refers to a NUL-terminated buffer alive for the whole call.
    let code = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            verb.as_ptr(),
            file_w.as_ptr(),
            params_w.as_ptr(),
            cwd_w.as_ref().map_or(std::ptr::null(), |c| c.as_ptr()),
            SW_SHOWNORMAL,
        )
    } as isize;
    // Results <= 32 are errors; a declined UAC prompt reports 5 (access denied).
    match code {
        c if c > 32 => Ok(()),
        5 => Err("Administrator permission was not granted".into()),
        c => Err(format!("ShellExecute failed with code {c}")),
    }
}

/// [`shell_execute`] that waits for the exit code. Per-machine installers need elevation,
/// which `CreateProcess` refuses but the shell prompts for.
#[cfg(windows)]
pub fn shell_execute_wait(file: &std::path::Path, params: &str, timeout: std::time::Duration) -> Result<u32, String> {
    use std::{ffi::OsStr, os::windows::ffi::OsStrExt};
    use windows_sys::Win32::{
        Foundation::{CloseHandle, GetLastError, WAIT_OBJECT_0},
        System::Threading::{GetExitCodeProcess, TerminateProcess, WaitForSingleObject},
        UI::{
            Shell::{ShellExecuteExW, SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW},
            WindowsAndMessaging::SW_SHOWNORMAL,
        },
    };

    let wide = |s: &OsStr| s.encode_wide().chain(Some(0)).collect::<Vec<u16>>();
    let verb = wide(OsStr::new("open"));
    let file_w = wide(file.as_os_str());
    let params_w = wide(OsStr::new(params));
    // SAFETY: the buffers outlive the call; the process handle is closed below.
    unsafe {
        let mut info: SHELLEXECUTEINFOW = std::mem::zeroed();
        info.cbSize = std::mem::size_of::<SHELLEXECUTEINFOW>() as u32;
        info.fMask = SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC;
        info.lpVerb = verb.as_ptr();
        info.lpFile = file_w.as_ptr();
        info.lpParameters = params_w.as_ptr();
        info.nShow = SW_SHOWNORMAL;
        if ShellExecuteExW(&mut info) == 0 {
            return Err(match GetLastError() {
                1223 => "Administrator permission was not granted".into(),
                e => format!("ShellExecuteEx failed with error {e}"),
            });
        }
        if info.hProcess.is_null() {
            return Err("The installer did not start".into());
        }
        let millis = u32::try_from(timeout.as_millis()).unwrap_or(u32::MAX - 1);
        let result = if WaitForSingleObject(info.hProcess, millis) == WAIT_OBJECT_0 {
            let mut code = 0u32;
            if GetExitCodeProcess(info.hProcess, &mut code) != 0 {
                Ok(code)
            } else {
                Err("Could not read the installer's exit code".into())
            }
        } else {
            TerminateProcess(info.hProcess, 1);
            Err("The installer did not finish in time".into())
        };
        CloseHandle(info.hProcess);
        result
    }
}

#[cfg(not(windows))]
pub fn shell_execute(_: &std::path::Path, _: &str, _: Option<&std::path::Path>, _: bool) -> Result<(), String> {
    Err("Not supported on this platform".into())
}

/// Joins arguments into one command line using the MSVC CRT quoting rules.
pub fn quote_args(args: &[std::ffi::OsString]) -> String {
    let quote = |a: &str| {
        if !a.is_empty() && !a.contains([' ', '\t', '"']) {
            return a.to_string();
        }
        let mut out = String::from('"');
        let mut slashes = 0usize;
        for c in a.chars() {
            match c {
                '\\' => slashes += 1,
                '"' => {
                    out.push_str(&"\\".repeat(slashes * 2 + 1));
                    out.push('"');
                    slashes = 0;
                }
                _ => {
                    out.push_str(&"\\".repeat(slashes));
                    out.push(c);
                    slashes = 0;
                }
            }
        }
        out.push_str(&"\\".repeat(slashes * 2));
        out.push('"');
        out
    };
    args.iter().map(|a| quote(&a.to_string_lossy())).collect::<Vec<_>>().join(" ")
}

/// Splits a registry `UninstallString` into the program and its argument tail. MSI
/// "modify" commands (`MsiExec.exe /I{GUID}`) become uninstalls (`/X{GUID}`).
pub fn split_command_line(cmd: &str) -> Option<(std::path::PathBuf, String)> {
    let cmd = cmd.trim();
    let (exe, rest) = if let Some(quoted) = cmd.strip_prefix('"') {
        let end = quoted.find('"')?;
        (&quoted[..end], &quoted[end + 1..])
    } else {
        let end = cmd.to_ascii_lowercase().find(".exe").map(|i| i + 4).unwrap_or(cmd.len());
        (&cmd[..end], &cmd[end..])
    };
    if exe.is_empty() {
        return None;
    }
    let mut rest = rest.trim().to_string();
    let name = std::path::Path::new(exe).file_name()?.to_string_lossy().to_ascii_lowercase();
    if name == "msiexec.exe" {
        if let Some(code) = rest.strip_prefix("/I").or_else(|| rest.strip_prefix("/i")) {
            rest = format!("/X{code}");
        }
    }
    Some((exe.into(), rest))
}

#[cfg(test)]
mod parse_tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn splits_uninstall_strings() {
        let (exe, args) = split_command_line(r#""C:\Program Files\App\unins000.exe" /SILENT"#).unwrap();
        assert_eq!((exe, args.as_str()), (PathBuf::from(r"C:\Program Files\App\unins000.exe"), "/SILENT"));
        let (exe, args) = split_command_line("MsiExec.exe /I{1234-AB}").unwrap();
        assert_eq!((exe, args.as_str()), (PathBuf::from("MsiExec.exe"), "/X{1234-AB}"));
        let (exe, args) = split_command_line(r"C:\Apps\Some App\uninstall.exe").unwrap();
        assert_eq!((exe, args.as_str()), (PathBuf::from(r"C:\Apps\Some App\uninstall.exe"), ""));
        assert!(split_command_line("  ").is_none());
    }

    #[test]
    fn quotes_arguments() {
        let args = ["--cli".into(), r"D:\p q".into(), r#"a"b"#.into(), "".into(), r"C:\dir x\".into()];
        assert_eq!(quote_args(&args), r#"--cli "D:\p q" "a\"b" "" "C:\dir x\\""#);
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn reads_version_of_system_binary() {
        let notepad = std::path::Path::new(r"C:\Windows\System32\notepad.exe");
        if notepad.exists() {
            let v = file_version(notepad).expect("notepad has a version resource");
            assert!(v.split('.').count() >= 3);
        }
        assert!(file_version(std::path::Path::new(r"C:\missing.exe")).is_none());
    }

    #[test]
    fn a_watched_key_reports_every_change() {
        use std::time::Duration;
        const PATH: &str = r"Software\OpenIDEAToolboxTest\watch";
        let hkcu = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER);
        let (key, _) = hkcu.create_subkey(PATH).unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        watch_key(PATH, move || {
            let _ = tx.send(());
        });
        std::thread::sleep(Duration::from_millis(300));
        for value in [1u32, 0] {
            key.set_value("SystemUsesLightTheme", &value).unwrap();
            let seen = rx.recv_timeout(Duration::from_secs(5));
            assert!(seen.is_ok(), "no notification for {value}");
        }
        hkcu.delete_subkey_all(r"Software\OpenIDEAToolboxTest").unwrap();
    }

    #[test]
    fn enumerates_uninstall_keys() {
        // Every Windows machine has at least one entry; we only check it does not panic.
        let _ = uninstall_entries();
    }
}
