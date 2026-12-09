//! Process spawning. Arguments are always passed as an array (never through a shell string).

use std::{
    ffi::OsStr,
    path::Path,
    process::{Output, Stdio},
    time::Duration,
};

use tokio::process::Command;

use crate::error::{AppError, AppResult};

#[cfg(windows)]
mod flags {
    pub const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    pub const DETACHED_PROCESS: u32 = 0x0000_0008;
    pub const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
    pub const CREATE_NEW_CONSOLE: u32 = 0x0000_0010;
}

/// How the spawned process relates to a console window.
#[derive(Debug, Clone, Copy)]
pub enum Console {
    /// GUI application: detached from the toolbox, survives toolbox exit.
    Detached,
    /// Console tool run in the background without a window.
    Hidden,
    /// Interactive console application in its own window (`cmd.exe`, WSL).
    #[cfg(windows)]
    NewWindow,
}

fn command(exe: &Path, args: &[impl AsRef<OsStr>], cwd: Option<&Path>, console: Console) -> Command {
    let mut cmd = Command::new(exe);
    cmd.args(args);
    if let Some(dir) = cwd {
        cmd.current_dir(dir);
    }
    for (name, value) in crate::infrastructure::platform::child_env() {
        match value {
            Some(v) => cmd.env(name, v),
            None => cmd.env_remove(name),
        };
    }
    #[cfg(windows)]
    {
        use flags::*;
        cmd.creation_flags(match console {
            Console::Detached => DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP,
            Console::Hidden => CREATE_NO_WINDOW,
            Console::NewWindow => CREATE_NEW_CONSOLE,
        });
    }
    #[cfg(not(windows))]
    let _ = console;
    cmd
}

/// Starts a process and returns its PID without waiting for it.
pub fn spawn(exe: &Path, args: &[impl AsRef<OsStr>], cwd: Option<&Path>, console: Console) -> AppResult<u32> {
    let child = command(exe, args, cwd, console)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| AppError::process(format!("Could not start {}", file_name(exe))).with_details(e))?;
    Ok(child.id().unwrap_or_default())
}

/// Runs a process to completion (hidden), killing it after `timeout`.
pub async fn run(exe: &Path, args: &[impl AsRef<OsStr>], cwd: Option<&Path>, timeout: Duration) -> AppResult<Output> {
    let child = command(exe, args, cwd, Console::Hidden)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .map_err(|e| AppError::process(format!("Could not start {}", file_name(exe))).with_details(e))?;
    match tokio::time::timeout(timeout, child.wait_with_output()).await {
        Ok(out) => Ok(out?),
        Err(_) => Err(AppError::process(format!("{} did not respond in time", file_name(exe)))),
    }
}

/// Runs a process hidden with no captured output and returns its exit status.
/// Output is not piped so that grandchildren (e.g. an IDE started by a CLI launcher)
/// cannot keep us waiting on inherited handles.
pub async fn wait_status(
    exe: &Path,
    args: &[impl AsRef<OsStr>],
    cwd: Option<&Path>,
    timeout: Duration,
) -> AppResult<std::process::ExitStatus> {
    let mut child = command(exe, args, cwd, Console::Hidden)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| AppError::process(format!("Could not start {}", file_name(exe))).with_details(e))?;
    match tokio::time::timeout(timeout, child.wait()).await {
        Ok(status) => Ok(status?),
        Err(_) => Err(AppError::process(format!("{} did not respond in time", file_name(exe)))),
    }
}

/// Runs an installer and waits; `true` on exit code 0. Through the shell on Windows, for UAC.
pub async fn run_installer(exe: &Path, args: &[&str], timeout: Duration) -> AppResult<bool> {
    #[cfg(windows)]
    {
        let exe = exe.to_path_buf();
        let params = crate::infrastructure::windows::quote_args(&args.iter().map(std::ffi::OsString::from).collect::<Vec<_>>());
        let name = file_name(&exe);
        let code = tokio::task::spawn_blocking(move || crate::infrastructure::windows::shell_execute_wait(&exe, &params, timeout))
            .await
            .map_err(|e| AppError::process(format!("Could not start {name}")).with_details(e))?
            .map_err(|e| AppError::process(format!("Could not start {name}: {e}")))?;
        Ok(code == 0)
    }
    #[cfg(not(windows))]
    {
        Ok(wait_status(exe, args, None, timeout).await?.success())
    }
}

/// Combined stdout + stderr as lossy UTF-8 (some tools, e.g. `java -version`, print to stderr).
pub fn output_text(out: &Output) -> String {
    let mut s = String::from_utf8_lossy(&out.stdout).into_owned();
    s.push('\n');
    s.push_str(&String::from_utf8_lossy(&out.stderr));
    s
}

fn file_name(p: &Path) -> String {
    p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| p.display().to_string())
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    fn cmd_exe() -> std::path::PathBuf {
        std::path::PathBuf::from(std::env::var("ComSpec").unwrap_or_else(|_| r"C:\Windows\System32\cmd.exe".into()))
    }

    #[tokio::test]
    async fn run_captures_output() {
        let out = run(&cmd_exe(), &["/C", "echo hello"], None, Duration::from_secs(10)).await.unwrap();
        assert!(output_text(&out).contains("hello"));
        assert!(out.status.success());
    }

    #[tokio::test]
    async fn run_times_out() {
        let ps = std::path::PathBuf::from(r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe");
        let err = run(&ps, &["-NoProfile", "-Command", "Start-Sleep 5"], None, Duration::from_millis(300)).await.unwrap_err();
        assert_eq!(err.code, crate::error::ErrorCode::ProcessError);
    }

    #[test]
    fn spawn_missing_executable_is_process_error() {
        let err = spawn(Path::new(r"C:\definitely\missing.exe"), &[] as &[&str], None, Console::Hidden).unwrap_err();
        assert_eq!(err.code, crate::error::ErrorCode::ProcessError);
    }
}
