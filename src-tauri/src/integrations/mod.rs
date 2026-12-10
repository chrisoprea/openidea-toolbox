//! Product integrations. Products are declared as JSON manifests (`manifest.rs`,
//! `src-tauri/integrations/*.json`); this module holds the behaviour they share: discovery,
//! version detection and launch argument building.

pub mod manifest;

pub use manifest::*;

use std::{
    collections::HashSet,
    ffi::OsString,
    path::{Path, PathBuf},
    time::Duration,
};

use crate::{
    domain::version::ProductVersion,
    error::{AppError, AppResult},
    infrastructure::{
        platform::{self, apps},
        process, windows,
    },
};

impl ProductDescriptor {
    /// Builds launch arguments. With a project, `launch.project` is expanded: `{project}` becomes
    /// the path as one argument (never interpolated into a string) and `{args}` the user's launch
    /// arguments (prepended when absent). Without a project only the user's arguments are passed.
    pub fn launch_args(&self, user_args: &[String], project: Option<&Path>) -> AppResult<Vec<OsString>> {
        let Some(path) = project else {
            return Ok(user_args.iter().map(OsString::from).collect());
        };
        let template =
            self.launch.project.as_ref().ok_or_else(|| AppError::unsupported(format!("{} cannot open projects", self.display_name)))?;
        let mut args: Vec<OsString> = Vec::new();
        if !template.iter().any(|a| a == ARGS_PLACEHOLDER) {
            args.extend(user_args.iter().map(OsString::from));
        }
        for part in template {
            match part.as_str() {
                PROJECT_PLACEHOLDER => args.push(path.as_os_str().to_owned()),
                ARGS_PLACEHOLDER => args.extend(user_args.iter().map(OsString::from)),
                literal => args.push(OsString::from(literal)),
            }
        }
        Ok(args)
    }
}

impl ProductDescriptor {
    /// Arguments that open the remote project at `location` (`launch.remoteProject`).
    pub fn remote_launch_args(&self, location: &str) -> AppResult<Vec<OsString>> {
        let template = self
            .launch
            .remote_project
            .as_ref()
            .ok_or_else(|| AppError::unsupported(format!("{} cannot open remote projects", self.display_name)))?;
        Ok(template.iter().map(|a| if a == PROJECT_PLACEHOLDER { OsString::from(location) } else { OsString::from(a) }).collect())
    }
}

// ---------- Discovery ----------

#[derive(Debug, Clone)]
pub struct Discovered {
    pub executable: PathBuf,
    pub install_dir: PathBuf,
    pub version: Option<String>,
    pub channel: Option<String>,
}

fn icon_path(icon: &str) -> PathBuf {
    // DisplayIcon looks like `"C:\x\app.exe",0`.
    let s = icon.trim();
    let s = s.rsplit_once(',').filter(|(_, idx)| idx.trim().parse::<i32>().is_ok()).map_or(s, |(p, _)| p);
    PathBuf::from(s.trim_matches('"'))
}

fn is_product_exe(d: &ProductDescriptor, p: &Path) -> bool {
    let Some(spec) = d.current() else { return false };
    p.file_name().is_some_and(|n| spec.discovery.executables.iter().any(|e| executable_matches(e, &n.to_string_lossy())))
}

/// Executable named in a launcher script line like `"C:\\x\\openidea.exe" --cli %*`.
pub fn wrapper_target(script: &Path) -> Option<PathBuf> {
    let text = std::fs::read_to_string(script).ok()?;
    parse_wrapper(&text)
}

fn parse_wrapper(text: &str) -> Option<PathBuf> {
    text.lines().find_map(|line| {
        let rest = line.trim().strip_prefix('"')?;
        let (exe, tail) = rest.split_once('"')?;
        (tail.trim_start().starts_with("--cli") && exe.to_lowercase().ends_with(".exe")).then(|| PathBuf::from(exe.replace("%%", "%")))
    })
}

fn entry_matches(d: &ProductDescriptor, e: &windows::UninstallEntry) -> bool {
    let Some(spec) = d.current() else { return false };
    spec.discovery.registry_names.iter().any(|n| e.display_name.to_lowercase().starts_with(&n.to_lowercase()))
        || spec.discovery.registry_keys.iter().any(|k| e.key_name.eq_ignore_ascii_case(k))
}

/// The registry `UninstallString` of the product installation that owns `exe`, if any.
pub fn uninstaller_for<'a>(d: &ProductDescriptor, exe: &Path, entries: &'a [windows::UninstallEntry]) -> Option<&'a str> {
    let same = |p: &Path| dunce::canonicalize(p).is_ok_and(|p| p == exe);
    entries
        .iter()
        .filter(|e| entry_matches(d, e))
        .find(|e| {
            e.display_icon.as_deref().is_some_and(|i| same(&icon_path(i)))
                || e.install_location
                    .as_deref()
                    .is_some_and(|l| dunce::canonicalize(l.trim_matches('"')).is_ok_and(|dir| exe.starts_with(dir)))
        })
        .and_then(|e| e.uninstall_string.as_deref())
}

/// Files in `dir` named like one of `patterns` (`*` patterns list the folder).
fn named_in(dir: &Path, patterns: &[String]) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for pattern in patterns {
        if pattern.contains('*') {
            let Ok(rd) = std::fs::read_dir(dir) else { continue };
            out.extend(
                rd.filter_map(Result::ok).filter(|e| executable_matches(pattern, &e.file_name().to_string_lossy())).map(|e| e.path()),
            );
        } else {
            out.push(dir.join(pattern));
        }
    }
    out
}

/// The `programs` (paths, or commands looked up on PATH) whose file name matches `patterns`.
fn programs_named(programs: &[String], patterns: &[String]) -> Vec<PathBuf> {
    programs
        .iter()
        .filter(|p| Path::new(p).file_name().is_some_and(|n| patterns.iter().any(|e| executable_matches(e, &n.to_string_lossy()))))
        .filter_map(|p| if Path::new(p).is_absolute() { Some(PathBuf::from(p)) } else { which::which(p).ok() })
        .collect()
}

/// The program to run for a discovered path: an `.app` bundle runs `Contents/MacOS/<executable>`.
fn program_of(path: PathBuf) -> Option<PathBuf> {
    if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("app")) && path.is_dir() {
        return apps::bundle_info(&path).map(|i| i.executable);
    }
    Some(path)
}

/// Candidate executables from the registry (Windows), desktop entries (Linux), application
/// bundles (macOS), known directories and PATH (blocking; no process spawn).
pub fn find_executables(d: &ProductDescriptor, entries: &[windows::UninstallEntry]) -> Vec<PathBuf> {
    let Some(spec) = d.current() else { return Vec::new() };
    let disc = &spec.discovery;
    let mut found: Vec<PathBuf> = Vec::new();
    for e in entries {
        if !entry_matches(d, e) {
            continue;
        }
        if let Some(icon) = e.display_icon.as_deref().map(icon_path).filter(|p| is_product_exe(d, p)) {
            found.push(icon);
        }
        if let Some(loc) = &e.install_location {
            found.extend(named_in(Path::new(loc.trim_matches('"')), &disc.executables));
        }
    }
    // Builds the Toolbox installed itself (on macOS the managed bundle sits in ~/Applications, scanned below).
    let managed = d.managed_dir().filter(|_| Os::CURRENT != Os::Macos);
    for dir in disc.known_dirs.iter().filter_map(|t| expand(t)).chain(managed) {
        found.extend(named_in(&dir, &disc.executables));
    }
    for script in disc.cli_wrappers.iter().filter_map(|t| expand(t)) {
        found.extend(wrapper_target(&script));
    }
    if Os::CURRENT == Os::Macos {
        for dir in apps::mac_application_dirs() {
            found.extend(named_in(&dir, &disc.executables));
            if !disc.bundle_ids.is_empty() {
                // Renamed bundles still carry their identifier.
                found.extend(apps::bundles_in(&dir).into_iter().filter(|app| {
                    apps::bundle_info(app).and_then(|i| i.id).is_some_and(|id| disc.bundle_ids.iter().any(|b| b.eq_ignore_ascii_case(&id)))
                }));
            }
        }
    }
    for id in &disc.desktop_ids {
        for dir in apps::desktop_entry_dirs() {
            let Ok(text) = std::fs::read_to_string(dir.join(format!("{id}.desktop"))) else { continue };
            let Some(program) = apps::desktop_entry_program(&text) else { continue };
            let p = PathBuf::from(&program);
            found.extend(if p.is_absolute() { Some(p) } else { which::which(&program).ok() });
            break; // the first entry with this id wins, as in the menu
        }
    }
    if Os::CURRENT == Os::Linux {
        // AppImage managers keep their own folders and name the desktop entries they add after
        // themselves, so entries are matched by the program they start.
        for dir in apps::appimage_dirs() {
            found.extend(named_in(&dir, &disc.executables));
        }
        found.extend(programs_named(&apps::desktop_entry_programs(&apps::desktop_entry_dirs()), &disc.executables));
    }
    for exe in disc.executables.iter().filter(|e| !e.contains('*')) {
        // `openidea` on PATH: a wrapper script (`.cmd` on Windows) or, on macOS, a link into the bundle.
        let command =
            if Os::CURRENT == Os::Macos { exe.trim_end_matches(".app").to_lowercase() } else { exe.trim_end_matches(".exe").to_string() };
        for p in which::which_all(&command).into_iter().flatten() {
            let is_cmd = p.extension().is_some_and(|e| e.eq_ignore_ascii_case("cmd"));
            if is_cmd {
                found.extend(wrapper_target(&p));
            } else if Os::CURRENT == Os::Macos {
                found.extend(dunce::canonicalize(&p).ok().and_then(|c| apps::bundle_root(&c)));
            } else {
                found.push(p);
            }
        }
    }
    distinct_programs(found, &platform::own_program_files())
}

/// The candidates that are program files, canonical and each once, without the Toolbox's own
/// (`own`, canonical).
fn distinct_programs(found: Vec<PathBuf>, own: &[PathBuf]) -> Vec<PathBuf> {
    let own: HashSet<String> = own.iter().map(|p| platform::path_key(&p.to_string_lossy())).collect();
    let mut seen = HashSet::new();
    found
        .into_iter()
        .filter_map(program_of)
        .filter(|p| p.is_file())
        .filter_map(|p| dunce::canonicalize(&p).ok())
        .filter(|p| {
            let key = platform::path_key(&p.to_string_lossy());
            !own.contains(&key) && seen.insert(key)
        })
        .collect()
}

/// Written next to portable builds installed by the Toolbox, holding the release version.
pub const VERSION_MARKER: &str = ".toolbox-version";

/// Version from the product's `--version` style flag, then the program's metadata (PE resource,
/// `Info.plist`, AppImage name), then the marker the Toolbox leaves next to builds it installed.
pub async fn detect_version(d: &ProductDescriptor, exe: &Path) -> Option<ProductVersion> {
    if let Some(spec) = &d.version {
        if let Ok(out) = process::run(exe, &spec.args, None, Duration::from_secs(5)).await {
            if let Some(v) = ProductVersion::parse(&process::output_text(&out)) {
                return Some(v);
            }
        }
    }
    let exe = exe.to_path_buf();
    tokio::task::spawn_blocking(move || {
        platform::file_version(&exe).and_then(|v| ProductVersion::parse(&v)).or_else(|| marker_version(&exe))
    })
    .await
    .ok()
    .flatten()
}

fn marker_version(exe: &Path) -> Option<ProductVersion> {
    let text = std::fs::read_to_string(exe.parent()?.join(VERSION_MARKER)).ok()?;
    ProductVersion::parse(text.trim())
}

pub fn channel_of(v: Option<&ProductVersion>) -> Option<String> {
    v.map(|v| if v.is_nightly() { "nightly" } else { "stable" }.to_string())
}

pub async fn discover(d: &'static ProductDescriptor) -> Vec<Discovered> {
    let exes = tokio::task::spawn_blocking(move || find_executables(d, &windows::uninstall_entries())).await.unwrap_or_default();
    let mut out = Vec::with_capacity(exes.len());
    for exe in exes {
        let version = detect_version(d, &exe).await;
        out.push(Discovered {
            install_dir: platform::install_root(&exe),
            channel: channel_of(version.as_ref()),
            version: version.map(|v| v.as_str().to_string()),
            executable: exe,
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn version_falls_back_to_install_marker() {
        let dir = tempfile::tempdir().unwrap();
        let exe = dir.path().join("DotCraft.exe");
        std::fs::write(&exe, b"not a real exe").unwrap();
        let d = descriptor("dotcraft").unwrap();
        assert!(detect_version(d, &exe).await.is_none());
        std::fs::write(dir.path().join(VERSION_MARKER), "0.22.0\n").unwrap();
        assert_eq!(detect_version(d, &exe).await.unwrap().as_str(), "0.22.0");
    }

    #[test]
    fn capabilities_and_launch_args() {
        let o = descriptor("openidea").unwrap();
        let args = o.launch_args(&["--new-window".into()], Some(Path::new(r"D:\p q"))).unwrap();
        assert_eq!(args, vec![OsString::from("--cli"), "--new-window".into(), r"D:\p q".into()]);
        assert_eq!(o.launch_args(&[], None).unwrap(), Vec::<OsString>::new());

        let data = load_all().into_iter().find(|d| d.key == "datacraft").unwrap();
        assert!(data.launch_args(&[], Some(Path::new(r"D:\p"))).is_err());
        assert!(data.require(PROJECT_ASSOCIATION).is_err());
        assert!(descriptor("nope").is_err());
    }

    #[cfg(windows)]
    #[test]
    fn registry_icon_and_known_dir_discovery() {
        let dir = tempfile::tempdir().unwrap();
        let exe = dir.path().join("CrabCraft.exe");
        std::fs::write(&exe, "").unwrap();
        let entry = windows::UninstallEntry {
            key_name: "{6E1F4C52-9B7A-4D0E-8C13-5A2D7F3B9E61}_is1".into(),
            display_name: "Crab Craft version 1.0".into(),
            display_icon: Some(format!("\"{}\",0", exe.display())),
            install_location: Some(dir.path().display().to_string()),
            ..Default::default()
        };
        let found = find_executables(descriptor("crabcraft").unwrap(), &[entry]);
        // Real installs on the machine may also be found; only ours matters here.
        let exe = dunce::canonicalize(&exe).unwrap();
        assert_eq!(found.iter().filter(|p| **p == exe).count(), 1, "icon and location point to the same file");
        assert!(is_product_exe(descriptor("crabcraft").unwrap(), &exe));
    }

    #[test]
    fn download_pages_point_to_official_releases() {
        assert_eq!(descriptor("openidea").unwrap().download_page().as_deref(), Some("https://github.com/l0ng-ai/openidea/releases/latest"));
        assert_eq!(
            descriptor("dotcraft").unwrap().download_page().as_deref(),
            Some("https://github.com/javy-fernandez/dotcraft/releases/latest")
        );
        assert_eq!(
            descriptor("crabcraft").unwrap().download_page().as_deref(),
            Some("https://github.com/RafaelMendes1407/CrabCraft/releases/latest")
        );
    }

    #[test]
    fn parses_openidea_cmd_wrapper() {
        let text = "@echo off\r\nrem openidea-cli-wrapper\r\n\"%SystemRoot%\\System32\\chcp.com\" 65001 >nul\r\n\"C:\\Users\\u\\AppData\\Local\\OpenIDEA\\openidea.exe\" --cli %*\r\nexit /b 0\r\n";
        assert_eq!(parse_wrapper(text), Some(PathBuf::from(r"C:\Users\u\AppData\Local\OpenIDEA\openidea.exe")));
        assert_eq!(parse_wrapper("echo hi"), None);
    }

    #[test]
    fn skips_the_toolbox_own_appimage() {
        let dir = tempfile::tempdir().unwrap();
        let toolbox = dir.path().join("OpenIDEA Toolbox_0.1.2_amd64.AppImage");
        let ide = dir.path().join("OpenIDEA_0.1.58_amd64.AppImage");
        for f in [&toolbox, &ide] {
            std::fs::write(f, "").unwrap();
        }
        let patterns: Vec<String> = vec!["OpenIDEA*.AppImage".into()];
        let candidates = named_in(dir.path(), &patterns);
        assert_eq!(candidates.len(), 2, "the Toolbox AppImage matches OpenIDEA's pattern");

        let own = [dunce::canonicalize(&toolbox).unwrap()];
        // Found twice (folder and desktop entry), the IDE is listed once; the Toolbox not at all.
        let found = distinct_programs(candidates.into_iter().chain([ide.clone()]).collect(), &own);
        assert_eq!(found, vec![dunce::canonicalize(&ide).unwrap()]);
    }

    #[test]
    fn finds_renamed_appimages_and_their_desktop_entries() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("openidea.appimage"), "").unwrap();
        let patterns: Vec<String> = vec!["OpenIDEA*.AppImage".into(), "openidea".into()];
        assert_eq!(named_in(dir.path(), &patterns[..1]), vec![dir.path().join("openidea.appimage")]);

        let appimage = dir.path().join("openidea.appimage").display().to_string();
        let other = dir.path().join("CrabCraft.AppImage").display().to_string();
        let found = programs_named(&[other, appimage.clone(), "definitely-not-on-path-openidea".into()], &patterns);
        assert_eq!(found, vec![PathBuf::from(appimage)]);
    }

    #[test]
    fn discovers_programs_in_known_dirs_and_bundles() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("OpenIDEA_0.1.58_amd64.AppImage"), "").unwrap();
        std::fs::write(dir.path().join("notes.txt"), "").unwrap();
        let found = named_in(dir.path(), &["OpenIDEA*.AppImage".into(), "openidea".into()]);
        assert!(found.contains(&dir.path().join("OpenIDEA_0.1.58_amd64.AppImage")));
        assert!(!found.iter().any(|p| p.ends_with("notes.txt")));

        let app = dir.path().join("CrabCraft.app");
        std::fs::create_dir_all(app.join("Contents/MacOS")).unwrap();
        std::fs::write(
            app.join("Contents/Info.plist"),
            r#"<?xml version="1.0" encoding="UTF-8"?><plist version="1.0"><dict><key>CFBundleExecutable</key><string>crabcraft</string></dict></plist>"#,
        )
        .unwrap();
        assert_eq!(program_of(app.clone()), Some(app.join("Contents").join("MacOS").join("crabcraft")));
    }

    /// Real-install check, run by hand after installing CrabCraft for the current user
    /// (e.g. its `install.sh` in the Linux Docker image): `cargo test -- --ignored real_install`.
    #[tokio::test]
    #[ignore]
    async fn real_install_of_crabcraft_is_discovered() {
        let found = discover(descriptor("crabcraft").unwrap()).await;
        eprintln!("{found:#?}");
        let first = found.first().expect("CrabCraft is installed");
        assert!(first.executable.is_file());
        assert!(first.version.is_some(), "version detected");
    }

    /// Installs a real, already verified release archive (path in `TOOLBOX_FIXTURE`) the way "Get"
    /// does, into the managed folder, and checks discovery finds it there. Run in a throwaway
    /// container: `cargo test -- --ignored managed_install`.
    #[tokio::test]
    #[ignore]
    async fn managed_install_of_crabcraft_is_discovered() {
        let d = descriptor("crabcraft").unwrap();
        let archive = PathBuf::from(std::env::var("TOOLBOX_FIXTURE").expect("TOOLBOX_FIXTURE"));
        let target = d.managed_dir().unwrap();
        crate::infrastructure::filesystem::archive::install_archive(
            crate::infrastructure::filesystem::archive::ArchiveKind::TarGz,
            &archive,
            &target,
        )
        .unwrap();
        let found = discover(d).await;
        eprintln!("{found:#?}");
        let first = found.iter().find(|i| i.executable.starts_with(&target)).expect("found in the managed folder");
        assert!(first.version.is_some(), "version detected");
    }

    #[test]
    fn icon_path_parsing() {
        assert_eq!(icon_path(r#""C:\a b\x.exe",0"#), PathBuf::from(r"C:\a b\x.exe"));
        assert_eq!(icon_path(r"C:\x.exe"), PathBuf::from(r"C:\x.exe"));
    }
}
