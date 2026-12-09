//! Declarative product integrations.
//!
//! Every product the Toolbox manages is described by a JSON manifest in `src-tauri/integrations/`
//! (format: `docs/integrations.md`, editor completion: `docs/integration.schema.json`). Manifests
//! are compiled in and validated by tests, so adding an IDE is a pull request with one JSON file
//! and one icon. Capabilities are derived from the sections a manifest declares, so the UI only
//! offers what a product can actually do.
//!
//! What is the same everywhere (launch arguments, version flag, releases) sits at the top level;
//! what differs per operating system (where to find it, its recent-projects file, its installer)
//! sits under `platforms.{windows,linux,macos}`. A product without a section for the running OS
//! is not offered there.

use std::{path::PathBuf, sync::OnceLock};

use serde::Deserialize;

use crate::error::{AppError, AppResult};

// Stable capability keys.
pub const INSTALLATION_DISCOVERY: &str = "installation_discovery";
pub const VERSION_DETECTION: &str = "version_detection";
pub const LAUNCH: &str = "launch";
pub const PROJECT_ASSOCIATION: &str = "project_association";
pub const UPDATE_CHECK: &str = "update_check";
pub const UPDATE_INSTALL: &str = "update_install";
pub const RECENT_PROJECTS: &str = "recent_projects";
/// Opens SSH / dev container projects by location (`launch.remoteProject`).
pub const REMOTE_PROJECTS: &str = "remote_projects";

/// Placeholders allowed in `launch.project`.
pub const PROJECT_PLACEHOLDER: &str = "{project}";
pub const ARGS_PLACEHOLDER: &str = "{args}";

/// An operating system a manifest can describe.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Os {
    Windows,
    Linux,
    Macos,
}

impl Os {
    pub const ALL: [Os; 3] = [Os::Windows, Os::Linux, Os::Macos];

    /// The OS this build runs on (other Unixes are treated as Linux).
    pub const CURRENT: Os = if cfg!(windows) {
        Os::Windows
    } else if cfg!(target_os = "macos") {
        Os::Macos
    } else {
        Os::Linux
    };

    pub fn name(self) -> &'static str {
        match self {
            Os::Windows => "windows",
            Os::Linux => "linux",
            Os::Macos => "macos",
        }
    }

    /// Variables a manifest path may start with (`%VAR%/…`).
    fn variables(self) -> &'static [&'static str] {
        match self {
            Os::Windows => &["APPDATA", "LOCALAPPDATA", "USERPROFILE", "ProgramFiles", "ProgramFiles(x86)", "ProgramData"],
            Os::Linux => &["HOME", "XDG_CONFIG_HOME", "XDG_DATA_HOME"],
            Os::Macos => &["HOME", "APP_SUPPORT"],
        }
    }

    /// Absolute locations a manifest path may name directly (system-wide installs).
    fn absolute_prefixes(self) -> &'static [&'static str] {
        match self {
            Os::Windows => &[],
            Os::Linux => &["/opt/", "/usr/"],
            Os::Macos => &["/Applications/", "/opt/"],
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProductDescriptor {
    /// Editor hint (`"$schema"`), ignored.
    #[serde(rename = "$schema", default)]
    _schema: Option<String>,
    /// Stable identifier: lowercase letters, digits and dashes.
    pub key: String,
    pub display_name: String,
    #[serde(default)]
    pub description: String,
    /// Project page (https), shown to users.
    #[serde(default)]
    pub homepage: Option<String>,
    /// Technologies whose projects this product is offered for; empty = any project.
    #[serde(default)]
    pub project_technologies: Vec<String>,
    #[serde(default)]
    pub version: Option<VersionSpec>,
    #[serde(default)]
    pub launch: LaunchSpec,
    #[serde(default)]
    pub releases: Option<ReleaseSource>,
    pub platforms: Platforms,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Platforms {
    #[serde(default)]
    pub windows: Option<PlatformSpec>,
    #[serde(default)]
    pub linux: Option<PlatformSpec>,
    #[serde(default)]
    pub macos: Option<PlatformSpec>,
}

/// Everything about a product that depends on the operating system.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PlatformSpec {
    pub discovery: Discovery,
    #[serde(default)]
    pub recent_projects: Option<RecentSpec>,
    #[serde(default)]
    pub installer: Option<Installer>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Discovery {
    /// What to look for: `CrabCraft.exe` (Windows), `crabcraft` or a `*` pattern like
    /// `OpenIDEA*.AppImage` (Linux), `CrabCraft.app` (macOS).
    pub executables: Vec<String>,
    /// Windows: Uninstall `DisplayName` prefixes.
    #[serde(default)]
    pub registry_names: Vec<String>,
    /// Windows: exact Uninstall subkey names (e.g. Inno Setup `{AppId}_is1`).
    #[serde(default)]
    pub registry_keys: Vec<String>,
    /// Linux: desktop entry ids (`crabcraft` for `crabcraft.desktop`) whose `Exec` is the program.
    #[serde(default)]
    pub desktop_ids: Vec<String>,
    /// macOS: `CFBundleIdentifier`s, found in any `.app` in the Applications folders.
    #[serde(default)]
    pub bundle_ids: Vec<String>,
    /// Install folders, starting with an allowed `%VARIABLE%` (or a system prefix on Unix).
    #[serde(default)]
    pub known_dirs: Vec<String>,
    /// Windows: `.cmd` launchers whose body names the real executable (`"C:\x\app.exe" --cli %*`).
    #[serde(default)]
    pub cli_wrappers: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct VersionSpec {
    /// Arguments that print the version (file metadata is the fallback).
    pub args: Vec<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct LaunchSpec {
    /// Arguments that open a project: must contain `{project}` once; `{args}` expands to the
    /// user's launch arguments (default: before everything else). Absent = not project-based.
    #[serde(default)]
    pub project: Option<Vec<String>>,
    /// Arguments that open a remote project (`ssh://…`, `devcontainer://…`); `{project}` is
    /// the location. Absent = the product cannot open remote projects.
    #[serde(default)]
    pub remote_project: Option<Vec<String>>,
    /// The launcher exits with a status telling whether the project was opened.
    #[serde(default)]
    pub wait_for_exit: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "format", rename_all = "camelCase", deny_unknown_fields)]
pub enum RecentSpec {
    /// OpenIDEA's `recent.json` (`[{ path, openedAtMs }]`) plus optional `recent-groups.json`,
    /// `window-groups.json` (open windows, incl. `wsl://` projects) and
    /// `remote-project-trust.json` (WSL projects the user trusted, i.e. opened).
    #[serde(rename_all = "camelCase")]
    Openidea {
        file: String,
        #[serde(default)]
        groups_file: Option<String>,
        #[serde(default)]
        windows_file: Option<String>,
        #[serde(default)]
        remote_trust_file: Option<String>,
    },
    /// A JSON file holding an array of paths at a JSON pointer, newest first. Paths to files
    /// (e.g. `.sln`) resolve to their folder.
    #[serde(rename_all = "camelCase")]
    PathList { file: String, pointer: String },
}

impl RecentSpec {
    fn files(&self) -> Vec<&String> {
        match self {
            RecentSpec::Openidea { file, groups_file, windows_file, remote_trust_file } => {
                std::iter::once(file).chain(groups_file).chain(windows_file).chain(remote_trust_file).collect()
            }
            RecentSpec::PathList { file, .. } => vec![file],
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub enum ReleaseSource {
    /// `owner/repo` on GitHub; stable = latest non-prerelease, nightly includes prereleases.
    #[serde(rename = "github")]
    GitHub(String),
    /// Tauri updater manifests (`latest.json`) per channel, with the release page per channel.
    #[serde(rename_all = "camelCase")]
    TauriManifest { stable: String, nightly: String, stable_page: String, nightly_page: String },
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub enum Verify {
    /// Base64 minisign public key (Tauri format); signature inline in the manifest or `<asset>.sig`.
    Minisign(String),
    /// Checksum list asset in the same release (`sha256sum` format).
    Sha256Sums(String),
    /// No checksums published: HTTPS from the official GitHub release plus its reported size.
    ReleaseSize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Package {
    /// Tauri NSIS installer: passive (progress bar, no questions).
    Nsis,
    /// Inno Setup installer: silent with progress, per user.
    Inno,
    /// Portable zip, extracted into the Toolbox-managed folder (see `managed_dir`).
    Zip,
    /// Linux AppImage, copied (executable) into the managed folder.
    AppImage,
    /// Linux portable `.tar.gz`, extracted into the managed folder.
    TarGz,
    /// macOS `.app` bundle in a `.tar.gz` (Tauri updater format), installed as `~/Applications/<Product>.app`.
    AppTarGz,
    /// macOS `.app` bundle in a `.zip`, installed as `~/Applications/<Product>.app`.
    AppZip,
}

impl Package {
    pub fn installer_args(self, update: bool) -> &'static [&'static str] {
        match (self, update) {
            (Package::Nsis, false) => &["/P"],
            (Package::Nsis, true) => &["/P", "/UPDATE"],
            (Package::Inno, _) => &["/SILENT", "/SUPPRESSMSGBOXES", "/NORESTART", "/CURRENTUSER"],
            _ => &[],
        }
    }

    /// Operating systems the package format installs on.
    fn os(self) -> &'static [Os] {
        match self {
            Package::Nsis | Package::Inno | Package::Zip => &[Os::Windows],
            Package::AppImage | Package::TarGz => &[Os::Linux],
            Package::AppTarGz | Package::AppZip => &[Os::Macos],
        }
    }

    /// File name ending the downloaded asset must have (lowercase).
    pub fn extension(self) -> &'static str {
        match self {
            Package::Nsis | Package::Inno => ".exe",
            Package::Zip | Package::AppZip => ".zip",
            Package::AppImage => ".appimage",
            Package::TarGz => ".tar.gz",
            Package::AppTarGz => ".app.tar.gz",
        }
    }

    /// Unpacked by the Toolbox into its managed location (rather than run as an installer).
    pub fn is_managed(self) -> bool {
        !matches!(self, Package::Nsis | Package::Inno)
    }
}

/// Asset name suffix: one for every architecture, or one per architecture (`x64`, `arm64`).
#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
pub enum AssetSuffix {
    Any(String),
    PerArch(std::collections::BTreeMap<String, String>),
}

impl AssetSuffix {
    pub fn for_arch(&self, arch: &str) -> Option<&str> {
        match self {
            AssetSuffix::Any(s) => Some(s),
            AssetSuffix::PerArch(m) => m.get(arch).map(String::as_str),
        }
    }

    fn all(&self) -> Vec<(&str, &str)> {
        match self {
            AssetSuffix::Any(s) => vec![("", s.as_str())],
            AssetSuffix::PerArch(m) => m.iter().map(|(a, s)| (a.as_str(), s.as_str())).collect(),
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Installer {
    /// Asset name suffix, e.g. `_x64-setup.exe` or `{"x64": "-linux-x64.tar.gz", "arm64": "-linux-arm64.tar.gz"}`.
    pub asset_suffix: AssetSuffix,
    pub package: Package,
    pub verify: Verify,
}

impl Installer {
    /// The suffix of the asset for the running architecture.
    pub fn suffix(&self) -> Option<&str> {
        self.asset_suffix.for_arch(crate::infrastructure::platform::arch())
    }
}

impl ProductDescriptor {
    pub fn platform_spec(&self, os: Os) -> Option<&PlatformSpec> {
        match os {
            Os::Windows => self.platforms.windows.as_ref(),
            Os::Linux => self.platforms.linux.as_ref(),
            Os::Macos => self.platforms.macos.as_ref(),
        }
    }

    /// The section for the running OS; `None` when the product is not available here.
    pub fn current(&self) -> Option<&PlatformSpec> {
        self.platform_spec(Os::CURRENT)
    }

    pub fn recent_projects(&self) -> Option<&RecentSpec> {
        self.current().and_then(|p| p.recent_projects.as_ref())
    }

    pub fn installer(&self) -> Option<&Installer> {
        // No package for this architecture means nothing to install here.
        self.current().and_then(|p| p.installer.as_ref()).filter(|i| i.suffix().is_some())
    }

    /// Capabilities on the running OS follow from what the manifest declares.
    pub fn capabilities(&self) -> Vec<&'static str> {
        let mut caps = vec![INSTALLATION_DISCOVERY, VERSION_DETECTION, LAUNCH];
        if self.launch.project.is_some() {
            caps.push(PROJECT_ASSOCIATION);
        }
        if self.launch.remote_project.is_some() {
            caps.push(REMOTE_PROJECTS);
        }
        if self.recent_projects().is_some() {
            caps.push(RECENT_PROJECTS);
        }
        if self.releases.is_some() {
            caps.push(UPDATE_CHECK);
        }
        if self.installer().is_some() && self.releases.is_some() {
            caps.push(UPDATE_INSTALL);
        }
        caps
    }

    pub fn supports(&self, capability: &str) -> bool {
        self.capabilities().contains(&capability)
    }

    pub fn require(&self, capability: &str) -> AppResult<()> {
        if self.supports(capability) {
            Ok(())
        } else {
            Err(AppError::unsupported(format!("{} does not support this action", self.display_name)))
        }
    }

    /// Where the Toolbox installs portable builds (and may replace them on update):
    /// Windows `%LOCALAPPDATA%\Programs\<Product>`, Linux `$XDG_DATA_HOME/OpenIDEAToolbox/apps/<Product>`,
    /// macOS `~/Applications/<Product>.app` (the bundle itself).
    pub fn managed_dir(&self) -> Option<PathBuf> {
        let name = self.display_name.trim();
        match Os::CURRENT {
            Os::Windows => std::env::var_os("LOCALAPPDATA").map(|l| PathBuf::from(l).join("Programs").join(name)),
            Os::Linux => variable("XDG_DATA_HOME").map(|d| d.join("OpenIDEAToolbox").join("apps").join(name)),
            Os::Macos => std::env::var_os("HOME").map(|h| PathBuf::from(h).join("Applications").join(format!("{name}.app"))),
        }
    }

    /// Official download page (latest release).
    pub fn download_page(&self) -> Option<String> {
        match &self.releases {
            Some(ReleaseSource::GitHub(repo)) => Some(format!("https://github.com/{repo}/releases/latest")),
            Some(ReleaseSource::TauriManifest { stable_page, .. }) => Some(stable_page.clone()),
            None => self.homepage.clone(),
        }
    }

    /// Rejects manifests that could make the Toolbox do something unsafe or surprising. Every
    /// platform section is checked, whatever OS runs the check.
    pub fn validate(&self) -> Result<(), String> {
        let key_ok =
            (2..=32).contains(&self.key.len()) && self.key.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-');
        if !key_ok {
            return Err("key must be 2-32 lowercase letters, digits or dashes".into());
        }
        let name = self.display_name.trim();
        if name.is_empty() || name.len() > 64 || name.contains(['\\', '/', ':', '*', '?', '"', '<', '>', '|']) || name.contains("..") {
            return Err("displayName must be a short plain name".into());
        }
        if Os::ALL.iter().all(|os| self.platform_spec(*os).is_none()) {
            return Err("platforms must describe at least one operating system".into());
        }
        for os in Os::ALL {
            if let Some(spec) = self.platform_spec(os) {
                self.validate_platform(os, spec).map_err(|e| format!("platforms.{}: {e}", os.name()))?;
            }
        }
        if let Some(remote) = &self.launch.remote_project {
            if remote.iter().filter(|a| *a == PROJECT_PLACEHOLDER).count() != 1
                || remote.iter().any(|a| a.contains('{') && a != PROJECT_PLACEHOLDER)
            {
                return Err("launch.remoteProject must contain {project} exactly once and no other placeholder".into());
            }
        }
        if let Some(project) = &self.launch.project {
            if project.iter().filter(|a| *a == PROJECT_PLACEHOLDER).count() != 1 {
                return Err("launch.project must contain {project} exactly once".into());
            }
            if project.iter().filter(|a| *a == ARGS_PLACEHOLDER).count() > 1 {
                return Err("launch.project may contain {args} at most once".into());
            }
            if project.iter().any(|a| a.contains('{') && a != PROJECT_PLACEHOLDER && a != ARGS_PLACEHOLDER) {
                return Err("launch.project placeholders must be whole arguments".into());
            }
        }
        match &self.releases {
            Some(ReleaseSource::GitHub(repo)) => {
                let ok = repo.split('/').count() == 2
                    && repo.split('/').all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c)));
                if !ok || repo.contains("..") {
                    return Err("releases.github must be owner/repo".into());
                }
            }
            Some(ReleaseSource::TauriManifest { stable, nightly, stable_page, nightly_page })
                if [stable, nightly, stable_page, nightly_page].iter().any(|u| !u.starts_with("https://")) =>
            {
                return Err("release URLs must use https".into());
            }
            Some(ReleaseSource::TauriManifest { .. }) => {}
            None => {}
        }
        if let Some(home) = &self.homepage {
            if !home.starts_with("https://") {
                return Err("homepage must use https".into());
            }
        }
        Ok(())
    }

    fn validate_platform(&self, os: Os, spec: &PlatformSpec) -> Result<(), String> {
        let d = &spec.discovery;
        if d.executables.is_empty() {
            return Err("discovery.executables must not be empty".into());
        }
        for exe in &d.executables {
            validate_executable(os, exe)?;
        }
        let only = |field: &str, list: &[String], allowed: Os| {
            if !list.is_empty() && os != allowed {
                return Err(format!("discovery.{field} is only for {}", allowed.name()));
            }
            Ok(())
        };
        only("registryNames", &d.registry_names, Os::Windows)?;
        only("registryKeys", &d.registry_keys, Os::Windows)?;
        only("cliWrappers", &d.cli_wrappers, Os::Windows)?;
        only("desktopIds", &d.desktop_ids, Os::Linux)?;
        only("bundleIds", &d.bundle_ids, Os::Macos)?;
        let id_ok = |s: &String| !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c));
        if let Some(bad) = d.desktop_ids.iter().chain(&d.bundle_ids).find(|s| !id_ok(s)) {
            return Err(format!("`{bad}` is not a valid application id"));
        }
        for t in d.known_dirs.iter().chain(&d.cli_wrappers) {
            parse_template(os, t)
                .ok_or_else(|| format!("path `{t}` must start with an allowed %VARIABLE% (or system folder) and not contain `..`"))?;
        }
        if let Some(spec) = &spec.recent_projects {
            if let RecentSpec::PathList { pointer, .. } = spec {
                if !pointer.starts_with('/') {
                    return Err("recentProjects.pointer must be a JSON pointer like /recent".into());
                }
            }
            for f in spec.files() {
                parse_template(os, f).ok_or_else(|| format!("recentProjects file `{f}` must start with an allowed %VARIABLE%"))?;
            }
        }
        if let Some(i) = &spec.installer {
            if !i.package.os().contains(&os) {
                return Err(format!("installer.package is not installable on {}", os.name()));
            }
            let expected = i.package.extension();
            for (arch, suffix) in i.asset_suffix.all() {
                if !matches!(arch, "" | "x64" | "arm64") {
                    return Err(format!("installer.assetSuffix: unknown architecture `{arch}` (use x64 or arm64)"));
                }
                if !suffix.to_lowercase().ends_with(expected) || suffix.contains(['/', '\\']) {
                    return Err(format!("installer.assetSuffix must be a file name ending with {expected}"));
                }
            }
            if matches!(i.verify, Verify::ReleaseSize) && !matches!(self.releases, Some(ReleaseSource::GitHub(_))) {
                return Err("verify: releaseSize is only allowed for GitHub releases".into());
            }
        }
        Ok(())
    }
}

fn validate_executable(os: Os, exe: &str) -> Result<(), String> {
    let plain = !exe.is_empty() && !exe.contains(['\\', '/']) && exe != "." && exe != "..";
    let stars = exe.matches('*').count();
    let lower = exe.to_lowercase();
    let ok = plain
        && match os {
            Os::Windows => stars == 0 && lower.ends_with(".exe"),
            Os::Macos => stars == 0 && lower.ends_with(".app") && exe.len() > 4,
            Os::Linux => stars <= 1 && !lower.ends_with(".exe") && exe != "*",
        };
    if ok {
        Ok(())
    } else {
        Err(format!(
            "executable `{exe}` must be {}",
            match os {
                Os::Windows => "a plain .exe file name",
                Os::Macos => "an .app bundle name",
                Os::Linux => "a plain file name (one `*` allowed, e.g. `App*.AppImage`)",
            }
        ))
    }
}

/// Whether `name` (a file name) is what `pattern` (an `executables` entry) describes. Names are
/// case-insensitive where the filesystem usually is; `*` patterns everywhere, since downloaded
/// files get renamed (AppImage managers lowercase them).
pub fn executable_matches(pattern: &str, name: &str) -> bool {
    let insensitive = Os::CURRENT != Os::Linux || pattern.contains('*');
    let fold = |s: &str| if insensitive { s.to_lowercase() } else { s.to_string() };
    let (pattern, name) = (fold(pattern), fold(name));
    match pattern.split_once('*') {
        Some((prefix, suffix)) => name.len() >= prefix.len() + suffix.len() && name.starts_with(prefix) && name.ends_with(suffix),
        None => pattern == name,
    }
}

/// A manifest path for the running OS: `%VAR%/rest` with an allowed variable, or (Unix) an
/// absolute path under a system prefix; never `..`. Manifests use `/`; the path is built
/// component by component so it is native on every platform.
pub fn expand(template: &str) -> Option<PathBuf> {
    let (var, tail) = parse_template(Os::CURRENT, template)?;
    let mut path = match var {
        Some(var) => variable(var)?,
        None => PathBuf::from("/"),
    };
    path.extend(tail.split(['\\', '/']).filter(|c| !c.is_empty()));
    Some(path)
}

/// Value of a manifest variable. The XDG variables fall back to their specified defaults and
/// `APP_SUPPORT` is macOS's `~/Library/Application Support`.
fn variable(name: &str) -> Option<PathBuf> {
    let env = |k: &str| std::env::var_os(k).filter(|v| !v.is_empty()).map(PathBuf::from);
    let home = || env("HOME");
    match name {
        "XDG_CONFIG_HOME" => env(name).or_else(|| home().map(|h| h.join(".config"))),
        "XDG_DATA_HOME" => env(name).or_else(|| home().map(|h| h.join(".local").join("share"))),
        "APP_SUPPORT" => home().map(|h| h.join("Library").join("Application Support")),
        _ => env(name),
    }
}

/// `(variable, tail)` of a well-formed template for `os`; `None` as variable for an absolute
/// Unix path. Independent of the current environment, so manifests validate on every platform.
fn parse_template(os: Os, template: &str) -> Option<(Option<&'static str>, &str)> {
    if template.split(['\\', '/']).any(|c| c == "..") {
        return None;
    }
    if let Some(rest) = template.strip_prefix('%') {
        let (var, tail) = rest.split_once('%')?;
        let known = os.variables().iter().find(|v| v.eq_ignore_ascii_case(var))?;
        return Some((Some(known), tail));
    }
    os.absolute_prefixes().iter().any(|p| template.starts_with(p)).then_some((None, template))
}

// ---------- Registry ----------

/// Every supported product. To add one: create `src-tauri/integrations/<key>.json`, list it here,
/// add `src/assets/products/<key>.png` (see docs/integrations.md). Tests validate every entry.
const MANIFESTS: &[(&str, &str)] = &[
    ("openidea.json", include_str!("../../integrations/openidea.json")),
    ("datacraft.json", include_str!("../../integrations/datacraft.json")),
    ("dotcraft.json", include_str!("../../integrations/dotcraft.json")),
    ("crabcraft.json", include_str!("../../integrations/crabcraft.json")),
];

/// Every manifest, whatever OS it describes.
#[cfg(test)]
pub fn load_all() -> Vec<ProductDescriptor> {
    load()
}

fn load() -> Vec<ProductDescriptor> {
    let mut all: Vec<ProductDescriptor> = Vec::with_capacity(MANIFESTS.len());
    for (name, json) in MANIFESTS {
        let d: ProductDescriptor = serde_json::from_str(json).unwrap_or_else(|e| panic!("integration {name} is invalid: {e}"));
        if let Err(e) = d.validate() {
            panic!("integration {name} is invalid: {e}");
        }
        assert!(!all.iter().any(|x| x.key == d.key), "integration {name}: duplicate key `{}`", d.key);
        all.push(d);
    }
    all
}

static REGISTRY: OnceLock<Vec<ProductDescriptor>> = OnceLock::new();

/// Products available on the running OS.
pub fn products() -> &'static [ProductDescriptor] {
    REGISTRY.get_or_init(|| load().into_iter().filter(|d| d.current().is_some()).collect())
}

pub fn descriptor(key: &str) -> AppResult<&'static ProductDescriptor> {
    products().iter().find(|d| d.key == key).ok_or_else(|| AppError::not_found("Unknown product"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manifests_are_valid_and_capabilities_derive() {
        let all = load();
        assert_eq!(all.iter().map(|d| d.key.as_str()).collect::<Vec<_>>(), ["openidea", "datacraft", "dotcraft", "crabcraft"]);
        let data = all.iter().find(|d| d.key == "datacraft").unwrap();
        assert!(!data.supports(PROJECT_ASSOCIATION));
        assert!(data.platforms.macos.is_none(), "DataCraft publishes no macOS build");
        let crab = all.iter().find(|d| d.key == "crabcraft").unwrap();
        assert!(Os::ALL.iter().all(|os| crab.platform_spec(*os).is_some()));
        assert!(crab.supports(RECENT_PROJECTS) && crab.supports(PROJECT_ASSOCIATION));
        if Os::CURRENT == Os::Windows {
            assert!(data.supports(UPDATE_INSTALL));
        }
        assert_eq!(products().len(), all.iter().filter(|d| d.current().is_some()).count());
    }

    #[test]
    fn every_product_has_an_icon() {
        let icons = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../src/assets/products");
        for d in load() {
            assert!(icons.join(format!("{}.png", d.key)).is_file(), "missing src/assets/products/{}.png", d.key);
        }
    }

    fn with_platform(platform: &str, extra: &str) -> String {
        format!(r#"{{ "key": "zed", "displayName": "Zed", "platforms": {{ {platform} }} {extra} }}"#)
    }

    fn minimal(extra: &str) -> String {
        with_platform(r#""windows": { "discovery": { "executables": ["zed.exe"] } }"#, extra)
    }

    fn parse(s: &str) -> Result<(), String> {
        serde_json::from_str::<ProductDescriptor>(s).map_err(|e| e.to_string()).and_then(|d| d.validate())
    }

    #[test]
    fn validation_rejects_unsafe_manifests() {
        assert!(parse(&minimal("")).is_ok());
        assert!(parse(&minimal(r#", "launch": { "project": ["--open={project}"] }"#)).is_err(), "partial placeholder");
        assert!(parse(&minimal(r#", "launch": { "project": ["{args}", "{project}"] }"#)).is_ok());
        assert!(parse(&minimal(r#", "platforms": {}"#)).is_err(), "duplicate field");
        assert!(parse(&minimal(r#", "releases": { "tauriManifest": { "stable": "http://x", "nightly": "https://x", "stablePage": "https://x", "nightlyPage": "https://x" } }"#)).is_err());
        assert!(parse(&minimal(r#", "unknownField": 1"#)).is_err(), "typos are reported");
        assert!(parse(&with_platform("", "")).is_err(), "no platform");
        let win = |discovery: &str| parse(&with_platform(&format!(r#""windows": {{ "discovery": {discovery} }}"#), ""));
        assert!(win(r#"{ "executables": ["..\\x.exe"] }"#).is_err());
        assert!(win(r#"{ "executables": ["x.exe"], "knownDirs": ["C:\\Windows"] }"#).is_err());
        assert!(win(r#"{ "executables": ["x.exe"], "bundleIds": ["a.b"] }"#).is_err(), "macOS field on Windows");
    }

    #[test]
    fn validates_each_platform_by_its_own_rules() {
        let linux = |discovery: &str| parse(&with_platform(&format!(r#""linux": {{ "discovery": {discovery} }}"#), ""));
        assert!(linux(r#"{ "executables": ["zed", "Zed*.AppImage"], "desktopIds": ["dev.zed.Zed"], "knownDirs": ["%XDG_DATA_HOME%/zed", "/opt/zed"] }"#).is_ok());
        assert!(linux(r#"{ "executables": ["zed.exe"] }"#).is_err());
        assert!(linux(r#"{ "executables": ["*"] }"#).is_err());
        assert!(linux(r#"{ "executables": ["zed"], "knownDirs": ["/etc/zed"] }"#).is_err(), "not a system install prefix");
        assert!(linux(r#"{ "executables": ["zed"], "knownDirs": ["%LOCALAPPDATA%/zed"] }"#).is_err(), "Windows variable");
        assert!(linux(r#"{ "executables": ["zed"], "registryNames": ["Zed"] }"#).is_err());

        let mac = |discovery: &str| parse(&with_platform(&format!(r#""macos": {{ "discovery": {discovery} }}"#), ""));
        assert!(mac(r#"{ "executables": ["Zed.app"], "bundleIds": ["dev.zed.Zed"] }"#).is_ok());
        assert!(mac(r#"{ "executables": ["zed"] }"#).is_err());
        assert!(mac(r#"{ "executables": ["Zed.app"], "bundleIds": ["dev zed"] }"#).is_err());

        let installer = r#", "installer": { "assetSuffix": ".zip", "package": "zip", "verify": "releaseSize" }"#;
        let linux_zip = with_platform(&format!(r#""linux": {{ "discovery": {{ "executables": ["zed"] }} {installer} }}"#), "");
        assert!(parse(&linux_zip).is_err(), "Windows package on Linux");

        let with_installer = |os: &str, exe: &str, installer: &str| {
            parse(&with_platform(
                &format!(r#""{os}": {{ "discovery": {{ "executables": ["{exe}"] }}, "installer": {installer} }}"#),
                r#", "releases": { "github": "o/r" }"#,
            ))
        };
        let linux = |i: &str| with_installer("linux", "zed", i);
        assert!(linux(
            r#"{ "assetSuffix": { "x64": "-x64.tar.gz", "arm64": "-arm64.tar.gz" }, "package": "tarGz", "verify": "releaseSize" }"#
        )
        .is_ok());
        assert!(linux(r#"{ "assetSuffix": { "x64": "_amd64.AppImage" }, "package": "appImage", "verify": "releaseSize" }"#).is_ok());
        assert!(
            linux(r#"{ "assetSuffix": { "riscv": "-rv.tar.gz" }, "package": "tarGz", "verify": "releaseSize" }"#).is_err(),
            "unknown arch"
        );
        assert!(linux(r#"{ "assetSuffix": "-x64.zip", "package": "tarGz", "verify": "releaseSize" }"#).is_err(), "wrong extension");
        assert!(linux(r#"{ "assetSuffix": "a/b.tar.gz", "package": "tarGz", "verify": "releaseSize" }"#).is_err());
        let mac = |i: &str| with_installer("macos", "Zed.app", i);
        assert!(mac(r#"{ "assetSuffix": "-universal.zip", "package": "appZip", "verify": "releaseSize" }"#).is_ok());
        assert!(mac(r#"{ "assetSuffix": "-x64.tar.gz", "package": "appTarGz", "verify": "releaseSize" }"#).is_err(), "not a .app.tar.gz");
        assert!(mac(r#"{ "assetSuffix": "-x64.tar.gz", "package": "tarGz", "verify": "releaseSize" }"#).is_err(), "Linux package on macOS");
    }

    #[test]
    fn picks_the_asset_suffix_for_the_architecture() {
        let per_arch: AssetSuffix = serde_json::from_str(r#"{ "x64": "-x64.zip", "arm64": "-arm64.zip" }"#).unwrap();
        assert_eq!(per_arch.for_arch("arm64"), Some("-arm64.zip"));
        let x64_only: AssetSuffix = serde_json::from_str(r#"{ "x64": "-x64.zip" }"#).unwrap();
        assert_eq!(x64_only.for_arch("arm64"), None, "no package for this architecture");
        let any: AssetSuffix = serde_json::from_str(r#""-setup.exe""#).unwrap();
        assert_eq!(any.for_arch("arm64"), Some("-setup.exe"));
    }

    #[test]
    fn expands_only_allowed_variables() {
        assert!(parse_template(Os::Windows, r"%LOCALAPPDATA%\Programs\X").is_some());
        assert!(parse_template(Os::Linux, "%XDG_CONFIG_HOME%/x").is_some());
        assert!(parse_template(Os::Linux, "%APPDATA%/x").is_none());
        assert!(parse_template(Os::Macos, "%APP_SUPPORT%/x").is_some());
        assert!(parse_template(Os::Macos, "/Applications/X.app").is_some());
        assert!(parse_template(Os::Linux, "/opt/../etc").is_none());
        #[cfg(windows)]
        assert!(expand(r"%LOCALAPPDATA%\Programs\X").is_some());
        assert!(expand(r"%PATH%\x").is_none());
        assert!(expand(r"%APPDATA%\..\x").is_none());
        assert!(expand(r"C:\x").is_none());
    }

    #[test]
    fn matches_executable_patterns() {
        assert!(executable_matches("OpenIDEA*.AppImage", "OpenIDEA_0.1.58_amd64.AppImage"));
        assert!(!executable_matches("OpenIDEA*.AppImage", "OpenIDEA.desktop"));
        assert!(executable_matches("OpenIDEA*.AppImage", "openidea.appimage"));
        assert!(executable_matches("crabcraft", "crabcraft"));
        assert_eq!(executable_matches("crabcraft", "CrabCraft"), Os::CURRENT != Os::Linux);
        assert_eq!(executable_matches("CrabCraft.exe", "crabcraft.EXE"), Os::CURRENT != Os::Linux);
    }
}
