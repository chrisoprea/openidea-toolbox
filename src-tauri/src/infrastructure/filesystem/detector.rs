//! Project technology detection from marker files.

use std::{collections::HashSet, path::Path};

/// Technologies in display priority: the first detected one becomes the project type.
const PRIORITY: &[&str] = &["Laravel", "Rust", ".NET", "Go", "Python", "Maven", "Gradle", "CMake", "Node.js", "PHP", "Composer", "Git"];

/// Detects technologies of a directory by its direct entries. Empty when it is not a project.
pub fn detect(dir: &Path) -> Vec<&'static str> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let names: HashSet<String> = entries.filter_map(Result::ok).map(|e| e.file_name().to_string_lossy().to_lowercase()).collect();
    detect_names(&names)
}

pub fn detect_names(names: &HashSet<String>) -> Vec<&'static str> {
    let has = |n: &str| names.contains(n);
    let has_ext = |ext: &str| names.iter().any(|n| n.ends_with(ext));
    let mut found: HashSet<&'static str> = HashSet::new();
    if has(".git") {
        found.insert("Git");
    }
    if has("composer.json") {
        found.extend(["Composer", "PHP"]);
        if has("artisan") {
            found.insert("Laravel");
        }
    }
    if has("package.json") {
        found.insert("Node.js");
    }
    if has("cargo.toml") {
        found.insert("Rust");
    }
    if has("go.mod") {
        found.insert("Go");
    }
    if has("pyproject.toml") || has("requirements.txt") || has("setup.py") {
        found.insert("Python");
    }
    if has("pom.xml") {
        found.insert("Maven");
    }
    if has("build.gradle") || has("build.gradle.kts") {
        found.insert("Gradle");
    }
    if has("cmakelists.txt") {
        found.insert("CMake");
    }
    if has_ext(".sln") || has_ext(".csproj") || has_ext(".fsproj") || has("global.json") {
        found.insert(".NET");
    }
    PRIORITY.iter().copied().filter(|t| found.contains(t)).collect()
}

/// Primary technology shown as the project type (Git alone is not a type).
pub fn project_type(technologies: &[&str]) -> Option<String> {
    technologies.iter().find(|t| **t != "Git").or(technologies.first()).map(|t| t.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(list: &[&str]) -> HashSet<String> {
        list.iter().map(|s| s.to_lowercase()).collect()
    }

    #[test]
    fn laravel_project() {
        let t = detect_names(&names(&["composer.json", "artisan", ".git"]));
        assert_eq!(t, vec!["Laravel", "PHP", "Composer", "Git"]);
        assert_eq!(project_type(&t).as_deref(), Some("Laravel"));
    }

    #[test]
    fn composer_without_artisan_is_not_laravel() {
        assert!(!detect_names(&names(&["composer.json"])).contains(&"Laravel"));
    }

    #[test]
    fn multi_technology_and_dotnet_by_extension() {
        let t = detect_names(&names(&["Cargo.toml", "package.json", "App.sln"]));
        assert_eq!(t, vec!["Rust", ".NET", "Node.js"]);
    }

    #[test]
    fn plain_dir_is_not_a_project_and_git_only_is() {
        assert!(detect_names(&names(&["readme.md"])).is_empty());
        let t = detect_names(&names(&[".git"]));
        assert_eq!(project_type(&t).as_deref(), Some("Git"));
    }

    #[test]
    fn reads_real_directory() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("go.mod"), "module x").unwrap();
        assert_eq!(detect(dir.path()), vec!["Go"]);
    }
}
