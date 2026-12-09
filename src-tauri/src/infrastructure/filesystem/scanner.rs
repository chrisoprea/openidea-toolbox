//! Synchronous directory walker that finds projects under a root.
//! Runs inside `spawn_blocking`; results stream out through callbacks so memory stays flat.

use std::{
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
};

use walkdir::WalkDir;

use super::detector;
use crate::infrastructure::platform;

#[derive(Debug, Clone)]
pub struct ScanOptions {
    /// Lower-case directory names never descended into.
    pub excluded_names: Vec<String>,
    /// Keep walking inside detected projects.
    pub nested: bool,
    pub max_depth: usize,
}

impl Default for ScanOptions {
    fn default() -> Self {
        Self { excluded_names: default_exclusions(), nested: false, max_depth: 8 }
    }
}

pub fn default_exclusions() -> Vec<String> {
    ["node_modules", "vendor", ".git", "target", "dist", "build", ".next", ".nuxt", ".venv"].into_iter().map(String::from).collect()
}

#[derive(Debug, Clone)]
pub struct FoundProject {
    pub path: PathBuf,
    pub technologies: Vec<&'static str>,
}

#[derive(Debug, Default, Clone, Copy)]
pub struct WalkStats {
    pub visited: u64,
    pub cancelled: bool,
}

/// Names that are never scanned regardless of settings.
const ALWAYS_SKIPPED: &[&str] = &["$recycle.bin", "system volume information", "windowsapps", "$windows.~bt"];

/// System folders never scanned, as `path_key`s.
fn system_roots() -> Vec<String> {
    let mut roots: Vec<PathBuf> =
        ["SystemRoot", "ProgramFiles", "ProgramFiles(x86)", "ProgramData"].iter().filter_map(std::env::var_os).map(PathBuf::from).collect();
    if cfg!(unix) {
        let mac = cfg!(target_os = "macos");
        let fixed = ["/proc", "/sys", "/dev", "/run", "/tmp", "/var", "/usr", "/bin", "/sbin", "/lib", "/lib64", "/etc", "/boot", "/snap"];
        let mac_fixed = ["/System", "/Library", "/private", "/Applications", "/cores"];
        roots.extend(fixed.iter().chain(if mac { &mac_fixed[..] } else { &[] }).map(PathBuf::from));
        if let Some(home) = std::env::var_os("HOME").map(PathBuf::from) {
            let mac_home = ["Library", ".Trash"];
            for d in
                [".cache", ".local/share/Trash", ".cargo/registry", ".rustup", ".npm"].iter().chain(if mac { &mac_home[..] } else { &[] })
            {
                roots.push(home.join(d));
            }
        }
    }
    roots.iter().map(|p| platform::path_key(&p.to_string_lossy())).collect()
}

pub fn walk(
    root: &Path,
    options: &ScanOptions,
    cancel: &AtomicBool,
    mut on_progress: impl FnMut(u64, &Path),
    mut on_found: impl FnMut(FoundProject),
) -> WalkStats {
    let system = system_roots();
    let excluded = &options.excluded_names;
    let mut stats = WalkStats::default();
    let mut it = WalkDir::new(root).follow_links(false).max_depth(options.max_depth).into_iter().filter_entry(|e| {
        if !e.file_type().is_dir() {
            return false;
        }
        if e.depth() == 0 {
            return true;
        }
        let name = e.file_name().to_string_lossy().to_lowercase();
        if excluded.contains(&name) || ALWAYS_SKIPPED.contains(&name.as_str()) {
            return false;
        }
        !system.contains(&platform::path_key(&e.path().to_string_lossy()))
    });

    while let Some(entry) = it.next() {
        if cancel.load(Ordering::Relaxed) {
            stats.cancelled = true;
            break;
        }
        let entry = match entry {
            Ok(e) => e,
            Err(e) => {
                tracing::debug!(error = %e, "skipping inaccessible entry");
                continue;
            }
        };
        stats.visited += 1;
        on_progress(stats.visited, entry.path());
        let technologies = detector::detect(entry.path());
        if technologies.is_empty() {
            continue;
        }
        on_found(FoundProject { path: entry.path().to_path_buf(), technologies });
        if !options.nested {
            it.skip_current_dir();
        }
    }
    stats
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn system_folders_follow_the_platform() {
        let roots = system_roots();
        assert!(roots.contains(&platform::path_key("/proc")) || cfg!(windows));
        if cfg!(all(unix, not(target_os = "macos"))) {
            // A folder that is only special on macOS, and another spelling of a system folder.
            assert!(!roots.iter().any(|r| r.ends_with("/Library")));
            assert!(!roots.contains(&"/PROC".to_string()));
        }
    }

    fn tree() -> tempfile::TempDir {
        let d = tempfile::tempdir().unwrap();
        let mk = |p: &str, f: &str| {
            let dir = d.path().join(p);
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join(f), "").unwrap();
        };
        mk("a", "Cargo.toml");
        mk("a/crates/inner", "Cargo.toml");
        mk("b/web", "package.json");
        mk("b/web/node_modules/dep", "package.json");
        mk("c/docs", "readme.md");
        d
    }

    fn run(root: &Path, opts: &ScanOptions) -> Vec<String> {
        let mut found = Vec::new();
        walk(
            root,
            opts,
            &AtomicBool::new(false),
            |_, _| {},
            |f| found.push(f.path.strip_prefix(root).unwrap().to_string_lossy().replace('\\', "/")),
        );
        found.sort();
        found
    }

    #[test]
    fn finds_top_level_projects_and_skips_exclusions() {
        let d = tree();
        assert_eq!(run(d.path(), &ScanOptions::default()), vec!["a", "b/web"]);
    }

    #[test]
    fn nested_mode_descends_into_projects() {
        let d = tree();
        let opts = ScanOptions { nested: true, ..Default::default() };
        assert_eq!(run(d.path(), &opts), vec!["a", "a/crates/inner", "b/web"]);
    }

    #[test]
    fn cancellation_stops_walk() {
        let d = tree();
        let stats = walk(d.path(), &ScanOptions::default(), &AtomicBool::new(true), |_, _| {}, |_| {});
        assert!(stats.cancelled);
        assert_eq!(stats.visited, 0);
    }
}
