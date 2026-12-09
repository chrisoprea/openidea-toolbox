//! Projects that live inside a WSL distribution, reached from Windows through
//! `\\wsl.localhost\<distro>\...` (or the older `\\wsl$\<distro>\...`).

use std::path::{Path, PathBuf};

const PREFIXES: [&str; 2] = [r"\\wsl.localhost\", r"\\wsl$\"];

/// Splits a WSL UNC path into `(distro, linux path)`.
pub fn parse(path: &str) -> Option<(String, String)> {
    let path = path.replace('/', r"\");
    let rest = PREFIXES.iter().find(|p| path.len() > p.len() && path[..p.len()].eq_ignore_ascii_case(p)).map(|p| &path[p.len()..])?;
    let (distro, tail) = rest.split_once('\\').unwrap_or((rest, ""));
    if distro.is_empty() {
        return None;
    }
    let linux = format!("/{}", tail.trim_end_matches('\\').replace('\\', "/"));
    Some((distro.to_string(), linux))
}

/// The distro a project path belongs to, if any.
pub fn distro(path: &str) -> Option<String> {
    parse(path).map(|(d, _)| d)
}

/// One stable spelling per WSL folder (`\\wsl.localhost\Distro\a\b`), so the same
/// project reached through `\\wsl$` and `\\wsl.localhost` is stored once.
/// `canonicalize` is avoided here: on the 9P share it is slow and not stable.
pub fn normalize(path: &Path) -> Option<PathBuf> {
    let (distro, linux) = parse(&path.to_string_lossy())?;
    let tail = linux.trim_start_matches('/').replace('/', r"\");
    let mut out = format!(r"\\wsl.localhost\{distro}");
    if !tail.is_empty() {
        out.push('\\');
        out.push_str(&tail);
    }
    Some(PathBuf::from(out))
}

/// `wsl://Ubuntu/home/me/app` (how OpenIDEA stores WSL projects) as a Windows share path.
pub fn from_location(location: &str) -> Option<String> {
    let rest = location.strip_prefix("wsl://")?;
    let (distro, path) = rest.split_once('/')?;
    if distro.is_empty() || path.trim_matches('/').is_empty() {
        return None;
    }
    Some(format!(r"\\wsl.localhost\{distro}\{}", path.trim_matches('/').replace('/', r"\")))
}

/// Parses `wsl.exe -l -q` output (UTF-16LE), dropping Docker's internal distros.
pub fn parse_list(raw: &[u8]) -> Vec<String> {
    let units: Vec<u16> = raw.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
    String::from_utf16_lossy(&units)
        .lines()
        .map(|l| l.trim_matches(|c: char| c.is_whitespace() || c == '\u{feff}' || c == '\0'))
        .filter(|l| !l.is_empty() && !l.to_lowercase().starts_with("docker-desktop"))
        .map(str::to_string)
        .collect()
}

/// Installed WSL distributions; empty when WSL is not installed.
pub async fn distros() -> Vec<String> {
    let root = std::env::var_os("SystemRoot").map(PathBuf::from).unwrap_or_else(|| r"C:\Windows".into());
    let exe = root.join("System32").join("wsl.exe");
    if !exe.is_file() {
        return Vec::new();
    }
    match crate::infrastructure::process::run(&exe, &["-l", "-q"], None, std::time::Duration::from_secs(5)).await {
        Ok(out) if out.status.success() => parse_list(&out.stdout),
        _ => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_wsl_locations() {
        assert_eq!(
            from_location("wsl://Ubuntu/home/laravel/projects/app").as_deref(),
            Some(r"\\wsl.localhost\Ubuntu\home\laravel\projects\app")
        );
        assert_eq!(from_location("wsl://Ubuntu"), None);
        assert_eq!(from_location("ssh://host/x"), None);
    }

    #[test]
    fn parses_utf16_distro_list() {
        let raw: Vec<u8> = "Ubuntu\r\ndocker-desktop\r\nDebian\r\n".encode_utf16().flat_map(u16::to_le_bytes).collect();
        assert_eq!(parse_list(&raw), vec!["Ubuntu".to_string(), "Debian".to_string()]);
    }

    #[test]
    fn parses_both_prefixes() {
        assert_eq!(parse(r"\\wsl$\Ubuntu\home\me\app"), Some(("Ubuntu".into(), "/home/me/app".into())));
        assert_eq!(parse(r"\\WSL.localhost\Debian\srv\"), Some(("Debian".into(), "/srv".into())));
        assert_eq!(parse(r"\\wsl.localhost\Ubuntu"), Some(("Ubuntu".into(), "/".into())));
        assert_eq!(parse(r"C:\code\app"), None);
        assert_eq!(parse(r"\\server\share\x"), None);
    }

    #[test]
    fn normalizes_to_wsl_localhost() {
        assert_eq!(normalize(Path::new(r"\\wsl$\Ubuntu\home\me\app\")).unwrap(), PathBuf::from(r"\\wsl.localhost\Ubuntu\home\me\app"));
        assert_eq!(normalize(Path::new(r"D:\x")), None);
    }
}
