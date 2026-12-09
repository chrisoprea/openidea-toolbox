//! Application data directories and path normalization.

use std::path::{Path, PathBuf};

use crate::error::{AppError, AppResult};

/// `<OS data dir>/OpenIDEAToolbox/{config,database,logs,cache}`.
#[derive(Debug, Clone)]
pub struct AppPaths {
    pub root: PathBuf,
    pub config: PathBuf,
    pub database: PathBuf,
    pub logs: PathBuf,
    pub cache: PathBuf,
}

impl AppPaths {
    pub fn new(root: PathBuf) -> Self {
        Self { config: root.join("config"), database: root.join("database"), logs: root.join("logs"), cache: root.join("cache"), root }
    }

    pub fn ensure(&self) -> std::io::Result<()> {
        for dir in [&self.config, &self.database, &self.logs, &self.cache] {
            std::fs::create_dir_all(dir)?;
        }
        Ok(())
    }

    pub fn database_file(&self) -> PathBuf {
        self.database.join("toolbox.db")
    }
}

/// Canonical, normalized form of an existing directory path; used as project identity.
pub fn canonical_dir(path: &Path) -> AppResult<PathBuf> {
    if !path.is_absolute() {
        return Err(AppError::validation("Path must be absolute"));
    }
    let canonical = canonical(path)?;
    if !canonical.is_dir() {
        return Err(AppError::validation("Path is not a directory"));
    }
    Ok(canonical)
}

/// `dunce::canonicalize`, except WSL folders get one fixed spelling instead.
pub fn canonical(path: &Path) -> std::io::Result<PathBuf> {
    match super::wsl::normalize(path) {
        Some(p) => p.try_exists().map(|_| p),
        None => dunce::canonicalize(path),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_relative_paths() {
        assert!(canonical_dir(Path::new("relative/dir")).is_err());
    }

    #[test]
    fn canonicalizes_existing_dir_without_verbatim_prefix() {
        let dir = tempfile::tempdir().unwrap();
        let c = canonical_dir(dir.path()).unwrap();
        assert!(!c.to_string_lossy().starts_with(r"\\?\"));
    }

    #[test]
    fn rejects_files() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("f.txt");
        std::fs::write(&file, "x").unwrap();
        assert!(canonical_dir(&file).is_err());
    }
}
