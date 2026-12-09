//! Remote projects (Remote Development): a project folder on an SSH host or in a dev
//! container, stored by its location (`ssh://<config>/srv/app`,
//! `devcontainer://<folder>[:<config>]/workspaces/app`), the spelling OpenIDEA uses.
//! WSL projects are not remote here: they are reachable as `\\wsl.localhost` folders.

use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum RemoteKind {
    Ssh,
    DevContainer,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Remote {
    pub kind: RemoteKind,
    /// SSH configuration id, or the local folder of the dev container (decoded).
    pub authority: String,
    /// Absolute path on the remote side.
    pub path: String,
}

pub fn parse(location: &str) -> Option<Remote> {
    let (kind, rest) = if let Some(r) = location.strip_prefix("ssh://") {
        (RemoteKind::Ssh, r)
    } else {
        (RemoteKind::DevContainer, location.strip_prefix("devcontainer://")?)
    };
    let slash = rest.find('/').filter(|&i| i > 0)?;
    let authority = &rest[..slash];
    let authority = match kind {
        RemoteKind::Ssh => authority,
        RemoteKind::DevContainer => authority.split_once(':').map_or(authority, |(folder, _)| folder),
    };
    let authority = decode(authority)?;
    let path = rest[slash..].to_string();
    (!authority.is_empty() && path.len() > 1).then_some(Remote { kind, authority, path })
}

pub fn is_remote(path: &str) -> bool {
    parse(path).is_some()
}

/// `ssh://<config>/path`; the config id is percent-encoded like `encodeURIComponent`.
pub fn ssh_location(config: &str, path: &str) -> String {
    format!("ssh://{}{}", encode(config), path)
}

/// `devcontainer://<folder>[:<config>]/path`.
pub fn devcontainer_location(folder: &str, config: &str, path: &str) -> String {
    let authority = if config.is_empty() { encode(folder) } else { format!("{}:{}", encode(folder), encode(config)) };
    format!("devcontainer://{authority}{path}")
}

fn encode(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.!~*'()".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

fn decode(s: &str) -> Option<String> {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let hex = s.get(i + 1..i + 3)?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_ssh_and_dev_container_locations() {
        assert_eq!(parse("ssh://box/srv/app"), Some(Remote { kind: RemoteKind::Ssh, authority: "box".into(), path: "/srv/app".into() }));
        assert_eq!(
            parse("devcontainer://%2Fwork%2Fapp:devcontainer.json/workspaces/app"),
            Some(Remote { kind: RemoteKind::DevContainer, authority: "/work/app".into(), path: "/workspaces/app".into() })
        );
        assert_eq!(parse("ssh:///srv"), None);
        assert_eq!(parse("ssh://box/"), None);
        assert_eq!(parse("wsl://Ubuntu/home"), None);
        assert_eq!(parse(r"D:\x"), None);
    }

    #[test]
    fn builds_locations_like_openidea() {
        assert_eq!(ssh_location("my box", "/srv"), "ssh://my%20box/srv");
        assert_eq!(
            devcontainer_location("/work/app", "devcontainer.json", "/workspaces/app"),
            "devcontainer://%2Fwork%2Fapp:devcontainer.json/workspaces/app"
        );
        assert_eq!(devcontainer_location("C:\\w", "", "/x"), "devcontainer://C%3A%5Cw/x");
    }
}
