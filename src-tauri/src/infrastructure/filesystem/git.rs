//! Read-only Git metadata from `.git/HEAD` and `.git/config` (no git binary needed).

use std::path::{Path, PathBuf};

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct GitInfo {
    pub branch: Option<String>,
    pub remote_url: Option<String>,
}

pub fn read(project: &Path) -> Option<GitInfo> {
    let git_dir = resolve_git_dir(project)?;
    let head = std::fs::read_to_string(git_dir.join("HEAD")).ok()?;
    let branch = parse_head(&head);
    let config_dir =
        std::fs::read_to_string(git_dir.join("commondir")).ok().map(|c| git_dir.join(c.trim())).unwrap_or_else(|| git_dir.clone());
    let remote_url = std::fs::read_to_string(config_dir.join("config")).ok().and_then(|c| parse_remote(&c));
    Some(GitInfo { branch, remote_url })
}

/// `.git` may be a directory or (worktrees, submodules) a file containing `gitdir: <path>`.
fn resolve_git_dir(project: &Path) -> Option<PathBuf> {
    let dot = project.join(".git");
    if dot.is_dir() {
        return Some(dot);
    }
    let content = std::fs::read_to_string(&dot).ok()?;
    let target = content.trim().strip_prefix("gitdir:")?.trim();
    let path = Path::new(target);
    Some(if path.is_absolute() { path.to_path_buf() } else { project.join(path) })
}

fn parse_head(head: &str) -> Option<String> {
    let head = head.trim();
    match head.strip_prefix("ref:") {
        Some(r) => Some(r.trim().trim_start_matches("refs/heads/").to_string()),
        None if head.len() >= 7 => Some(head[..7].to_string()),
        None => None,
    }
}

/// URL of `origin`, or of the first remote when there is no origin.
fn parse_remote(config: &str) -> Option<String> {
    let mut current: Option<String> = None;
    let mut first: Option<String> = None;
    for line in config.lines().map(str::trim) {
        if line.starts_with('[') {
            current = line.strip_prefix("[remote \"").and_then(|r| r.strip_suffix("\"]")).map(str::to_string);
            continue;
        }
        let Some(name) = &current else { continue };
        if let Some((k, v)) = line.split_once('=') {
            if k.trim() == "url" {
                let url = v.trim().to_string();
                if name == "origin" {
                    return Some(url);
                }
                first.get_or_insert(url);
            }
        }
    }
    first
}

/// Converts a remote (https or scp-like ssh) into an https web URL. Returns `None` for anything else.
pub fn web_url(remote: &str) -> Option<String> {
    let remote = remote.trim();
    let url = if let Some(rest) = remote.strip_prefix("https://") {
        // Drop embedded credentials from the authority part.
        let (auth, path) = rest.split_once('/').unwrap_or((rest, ""));
        let host = auth.rsplit_once('@').map_or(auth, |(_, h)| h);
        format!("https://{host}/{path}")
    } else if let Some(rest) = remote.strip_prefix("ssh://") {
        let rest = rest.split_once('@').map_or(rest, |(_, r)| r);
        let (host, path) = rest.split_once('/')?;
        let host = host.split(':').next()?;
        format!("https://{host}/{path}")
    } else if let Some((user_host, path)) = remote.split_once(':') {
        let host = user_host.split_once('@').map_or(user_host, |(_, h)| h);
        if host.contains('/') || path.starts_with('/') || host.is_empty() {
            return None;
        }
        format!("https://{host}/{path}")
    } else {
        return None;
    };
    let url = url.strip_suffix(".git").unwrap_or(&url).to_string();
    let valid = url.len() > "https://".len() && url.chars().all(|c| c.is_ascii_graphic()) && !url.contains(['"', '<', '>', '`', '\\']);
    valid.then_some(url)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn head_branch_and_detached() {
        assert_eq!(parse_head("ref: refs/heads/feature/x\n").as_deref(), Some("feature/x"));
        assert_eq!(parse_head("0123456789abcdef").as_deref(), Some("0123456"));
    }

    #[test]
    fn remote_prefers_origin() {
        let cfg = "[core]\n\tbare = false\n[remote \"upstream\"]\n\turl = https://a/u.git\n[remote \"origin\"]\n\turl = git@github.com:me/repo.git\n";
        assert_eq!(parse_remote(cfg).as_deref(), Some("git@github.com:me/repo.git"));
    }

    #[test]
    fn web_urls() {
        assert_eq!(web_url("git@github.com:me/repo.git").as_deref(), Some("https://github.com/me/repo"));
        assert_eq!(web_url("https://user:tok@gitlab.com/g/r.git").as_deref(), Some("https://gitlab.com/g/r"));
        assert_eq!(web_url("ssh://git@host:22/g/r.git").as_deref(), Some("https://host/g/r"));
        assert_eq!(web_url("C:/repos/local"), None);
        assert_eq!(web_url("file:///x"), None);
    }

    #[test]
    fn reads_repo_and_worktree_file() {
        let dir = tempfile::tempdir().unwrap();
        let git = dir.path().join("main/.git");
        std::fs::create_dir_all(&git).unwrap();
        std::fs::write(git.join("HEAD"), "ref: refs/heads/main\n").unwrap();
        std::fs::write(git.join("config"), "[remote \"origin\"]\n url = https://x.dev/r.git\n").unwrap();
        let info = read(&dir.path().join("main")).unwrap();
        assert_eq!(info.branch.as_deref(), Some("main"));
        assert_eq!(info.remote_url.as_deref(), Some("https://x.dev/r.git"));

        let wt = dir.path().join("wt");
        std::fs::create_dir_all(&wt).unwrap();
        std::fs::write(wt.join(".git"), format!("gitdir: {}", git.display())).unwrap();
        assert_eq!(read(&wt).unwrap().branch.as_deref(), Some("main"));
    }
}
