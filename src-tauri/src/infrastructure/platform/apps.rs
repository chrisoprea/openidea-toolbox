//! Finding installed applications outside the Windows registry: macOS `.app` bundles
//! (`Info.plist`) and Linux desktop entries (`*.desktop`). Pure file reading, so it is tested on
//! every platform.

use std::path::{Path, PathBuf};

/// What an `.app` bundle's `Contents/Info.plist` says about it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BundleInfo {
    pub id: Option<String>,
    /// `Contents/MacOS/<CFBundleExecutable>`.
    pub executable: PathBuf,
    pub version: Option<String>,
}

/// Reads a bundle's `Info.plist` (XML or binary).
pub fn bundle_info(app: &Path) -> Option<BundleInfo> {
    let dict = plist::Value::from_file(app.join("Contents").join("Info.plist")).ok()?.into_dictionary()?;
    let text = |k: &str| dict.get(k).and_then(|v| v.as_string()).map(str::trim).filter(|s| !s.is_empty()).map(str::to_string);
    let exe = text("CFBundleExecutable")?;
    if exe.contains(['/', '\\']) || exe == ".." {
        return None;
    }
    Some(BundleInfo {
        id: text("CFBundleIdentifier"),
        executable: app.join("Contents").join("MacOS").join(exe),
        version: text("CFBundleShortVersionString").or_else(|| text("CFBundleVersion")),
    })
}

/// The `.app` bundle a path is inside of (`/Applications/X.app/Contents/MacOS/x` → `/Applications/X.app`).
pub fn bundle_root(path: &Path) -> Option<PathBuf> {
    path.ancestors().find(|a| a.extension().is_some_and(|e| e.eq_ignore_ascii_case("app"))).map(Path::to_path_buf)
}

/// `.app` bundles directly inside `dir`.
pub fn bundles_in(dir: &Path) -> Vec<PathBuf> {
    let Ok(rd) = std::fs::read_dir(dir) else { return Vec::new() };
    rd.filter_map(Result::ok).map(|e| e.path()).filter(|p| p.is_dir() && p.extension().is_some_and(|e| e == "app")).collect()
}

/// Folders applications are installed into on macOS.
pub fn mac_application_dirs() -> Vec<PathBuf> {
    let mut dirs = vec![PathBuf::from("/Applications")];
    dirs.extend(std::env::var_os("HOME").map(|h| PathBuf::from(h).join("Applications")));
    dirs
}

/// Folders holding desktop entries, user first (XDG Base Directory spec), plus Flatpak exports.
pub fn desktop_entry_dirs() -> Vec<PathBuf> {
    let env = |k: &str| std::env::var_os(k).filter(|v| !v.is_empty());
    let home = env("HOME").map(PathBuf::from);
    let mut data: Vec<PathBuf> = Vec::new();
    data.extend(env("XDG_DATA_HOME").map(PathBuf::from).or_else(|| home.as_ref().map(|h| h.join(".local/share"))));
    let system = env("XDG_DATA_DIRS").unwrap_or_else(|| "/usr/local/share:/usr/share".into());
    data.extend(std::env::split_paths(&system));
    data.extend(home.map(|h| h.join(".local/share/flatpak/exports/share")));
    data.push("/var/lib/flatpak/exports/share".into());
    data.into_iter().map(|d| d.join("applications")).collect()
}

/// Folders AppImages are kept in on Linux: AppImageLauncher's `~/Applications` and Gear Lever's
/// `~/AppImages`.
pub fn appimage_dirs() -> Vec<PathBuf> {
    let Some(home) = std::env::var_os("HOME").filter(|h| !h.is_empty()).map(PathBuf::from) else { return Vec::new() };
    vec![home.join("Applications"), home.join("AppImages")]
}

/// The programs started by the desktop entries directly inside `dirs`, in order.
pub fn desktop_entry_programs(dirs: &[PathBuf]) -> Vec<String> {
    let mut out = Vec::new();
    for dir in dirs {
        let Ok(rd) = std::fs::read_dir(dir) else { continue };
        let mut files: Vec<PathBuf> =
            rd.filter_map(Result::ok).map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "desktop")).collect();
        files.sort();
        out.extend(files.iter().filter_map(|f| std::fs::read_to_string(f).ok()).filter_map(|t| desktop_entry_program(&t)));
    }
    out
}

/// The program a desktop entry starts: the first word of `Exec=` (or `TryExec=`) in the
/// `[Desktop Entry]` group. Entries run through `flatpak`/`env` wrappers name no program file.
pub fn desktop_entry_program(text: &str) -> Option<String> {
    let mut in_entry = false;
    let (mut exec, mut try_exec) = (None, None);
    for line in text.lines().map(str::trim) {
        if line.starts_with('[') {
            in_entry = line == "[Desktop Entry]";
            continue;
        }
        if !in_entry {
            continue;
        }
        if let Some(v) = line.strip_prefix("TryExec=") {
            try_exec = Some(v.trim().to_string());
        } else if let Some(v) = line.strip_prefix("Exec=") {
            exec = first_word(v);
        }
    }
    let program = try_exec.filter(|s| !s.is_empty()).or(exec)?;
    let name = Path::new(&program).file_name()?.to_string_lossy().into_owned();
    (!matches!(name.as_str(), "flatpak" | "env" | "sh" | "bash")).then_some(program)
}

/// First word of an `Exec` value, honouring double quotes and backslash escapes.
fn first_word(exec: &str) -> Option<String> {
    let exec = exec.trim_start();
    let mut out = String::new();
    if let Some(rest) = exec.strip_prefix('"') {
        let mut chars = rest.chars();
        while let Some(c) = chars.next() {
            match c {
                '"' => return Some(out),
                '\\' => out.extend(chars.next()),
                c => out.push(c),
            }
        }
        return None;
    }
    let word = exec.split_whitespace().next()?;
    Some(word.to_string())
}

/// Version embedded in a file name, as AppImages carry it (`OpenIDEA_0.1.58_amd64.AppImage`).
pub fn version_in_file_name(path: &Path) -> Option<String> {
    use std::sync::OnceLock;
    static RE: OnceLock<regex::Regex> = OnceLock::new();
    let re = RE.get_or_init(|| regex::Regex::new(r"(?:^|[_-])v?(\d+\.\d+\.\d+(?:[-+][0-9A-Za-z.]+)?)(?:[_-]|$)").expect("valid regex"));
    let stem = path.file_stem()?.to_string_lossy();
    re.captures(&stem).map(|c| c[1].to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_desktop_entry_program() {
        let crab = "[Desktop Entry]\nType=Application\nName=CrabCraft\nExec=crabcraft %F\nIcon=crabcraft\n";
        assert_eq!(desktop_entry_program(crab).as_deref(), Some("crabcraft"));
        let quoted = "[Desktop Entry]\nExec=\"/opt/My App/app\" --x\n[Desktop Action New]\nExec=other\n";
        assert_eq!(desktop_entry_program(quoted).as_deref(), Some("/opt/My App/app"));
        let try_exec = "[Desktop Entry]\nTryExec=/usr/bin/zed\nExec=zed-wrapper\n";
        assert_eq!(desktop_entry_program(try_exec).as_deref(), Some("/usr/bin/zed"));
        assert_eq!(desktop_entry_program("[Desktop Entry]\nExec=flatpak run dev.zed.Zed\n"), None);
        assert_eq!(desktop_entry_program("[Other]\nExec=x\n"), None);
    }

    #[test]
    fn lists_the_programs_of_every_desktop_entry() {
        let (user, system) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        // How AppImage managers name the entries they add.
        std::fs::write(
            user.path().join("appimagekit_0c3f-OpenIDEA.desktop"),
            "[Desktop Entry]\nExec=/home/me/Applications/OpenIDEA_0.1.58_amd64.AppImage %U\n",
        )
        .unwrap();
        std::fs::write(user.path().join("notes.txt"), "[Desktop Entry]\nExec=ignored\n").unwrap();
        std::fs::write(system.path().join("crabcraft.desktop"), "[Desktop Entry]\nExec=crabcraft %F\n").unwrap();
        let missing = system.path().join("missing");
        let programs = desktop_entry_programs(&[user.path().to_path_buf(), missing, system.path().to_path_buf()]);
        assert_eq!(programs, ["/home/me/Applications/OpenIDEA_0.1.58_amd64.AppImage", "crabcraft"]);
    }

    #[test]
    fn finds_bundle_roots_and_versions_in_names() {
        assert_eq!(bundle_root(Path::new("/Applications/X.app/Contents/MacOS/x")), Some(PathBuf::from("/Applications/X.app")));
        assert_eq!(bundle_root(Path::new("/usr/bin/x")), None);
        assert_eq!(version_in_file_name(Path::new("OpenIDEA_0.1.58_amd64.AppImage")).as_deref(), Some("0.1.58"));
        assert_eq!(
            version_in_file_name(Path::new("App-1.2.3-nightly.20261207-x86_64.AppImage")).as_deref(),
            Some("1.2.3-nightly.20261207")
        );
        assert_eq!(version_in_file_name(Path::new("crabcraft")), None);
    }

    #[test]
    fn reads_bundle_info_plist() {
        let dir = tempfile::tempdir().unwrap();
        let app = dir.path().join("CrabCraft.app");
        std::fs::create_dir_all(app.join("Contents/MacOS")).unwrap();
        std::fs::write(
            app.join("Contents/Info.plist"),
            r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>CFBundleExecutable</key><string>crabcraft</string>
  <key>CFBundleIdentifier</key><string>io.github.rafaelmendes1407.crabcraft</string>
  <key>CFBundleShortVersionString</key><string>0.7.0</string>
</dict></plist>"#,
        )
        .unwrap();
        let info = bundle_info(&app).unwrap();
        assert_eq!(info.id.as_deref(), Some("io.github.rafaelmendes1407.crabcraft"));
        assert_eq!(info.executable, app.join("Contents/MacOS/crabcraft"));
        assert_eq!(info.version.as_deref(), Some("0.7.0"));
        assert_eq!(bundles_in(dir.path()), vec![app]);
    }
}
