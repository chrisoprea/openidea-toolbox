//! IPC DTOs. Mirror `src/types/dto.ts` (camelCase JSON). Kept separate from persistence rows.

use serde::{Deserialize, Serialize};

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Page<T> {
    pub items: Vec<T>,
    pub total: i64,
    pub next_cursor: Option<String>,
}

// ---------- Projects ----------

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectDto {
    pub id: String,
    pub name: String,
    pub path: String,
    pub project_type: Option<String>,
    pub description: Option<String>,
    pub technologies: Vec<String>,
    pub tags: Vec<String>,
    pub group_ids: Vec<String>,
    pub is_favorite: bool,
    pub is_pinned: bool,
    pub git_remote_url: Option<String>,
    pub git_branch: Option<String>,
    pub missing: bool,
    pub last_opened_at: Option<String>,
    /// Product the project was last opened with, if known.
    pub last_product_key: Option<String>,
    /// WSL distribution the project lives in (`\\wsl.localhost\<distro>\...`).
    pub wsl_distro: Option<String>,
    /// Set for SSH / dev container projects, whose `path` is a location (`ssh://…`).
    pub remote: Option<RemoteDto>,
    pub created_at: String,
}

#[derive(Debug, Clone, Copy, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum ProjectSort {
    #[default]
    Name,
    LastOpened,
    DateAdded,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ProjectQuery {
    pub search: Option<String>,
    pub technology: Option<String>,
    pub group_id: Option<String>,
    pub tag: Option<String>,
    pub favorites_only: bool,
    pub sort: ProjectSort,
    pub cursor: Option<String>,
    pub limit: Option<i64>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectUpdate {
    pub id: String,
    pub name: Option<String>,
    #[serde(default, deserialize_with = "double_option")]
    pub description: Option<Option<String>>,
    pub tags: Option<Vec<String>>,
    pub group_ids: Option<Vec<String>>,
}

/// Distinguishes an absent field (`None`) from an explicit `null` (`Some(None)`).
fn double_option<'de, D, T>(d: D) -> Result<Option<Option<T>>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de>,
{
    Option::<T>::deserialize(d).map(Some)
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GroupDto {
    pub id: String,
    pub name: String,
    pub sort_order: i64,
    pub project_count: i64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanRootDto {
    pub id: String,
    pub path: String,
    pub enabled: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanStarted {
    pub scan_id: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanProgress {
    pub scan_id: String,
    pub visited_dirs: u64,
    pub found: u64,
    pub current_path: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanResult {
    pub scan_id: String,
    pub added: u64,
    pub updated: u64,
    pub missing: u64,
    pub cancelled: bool,
    pub duration_ms: u64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanFailed {
    pub scan_id: String,
    pub message: String,
}

// ---------- Products & installations ----------

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProductDto {
    pub id: String,
    pub product_key: String,
    pub display_name: String,
    pub description: String,
    pub capabilities: Vec<String>,
    pub project_technologies: Vec<String>,
    pub installation_count: i64,
    /// Official download page, if the product publishes releases.
    pub download_url: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InstallationDto {
    pub id: String,
    pub product_key: String,
    pub display_name: String,
    pub executable_path: String,
    pub installation_path: String,
    pub version: Option<String>,
    pub architecture: Option<String>,
    pub channel: Option<String>,
    pub launch_args: Vec<String>,
    pub is_default: bool,
    pub status: String,
    pub detected_at: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DetectionReport {
    pub product_key: String,
    pub found: i64,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LaunchAccepted {
    pub launch_id: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProcessEvent {
    pub launch_id: String,
    pub installation_id: String,
    pub project_id: Option<String>,
    pub ok: bool,
    pub pid: Option<u32>,
    pub message: Option<String>,
}

// ---------- Updates ----------

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateStatusDto {
    pub installation_id: String,
    pub product_key: String,
    pub display_name: String,
    pub installed_version: Option<String>,
    pub available_version: Option<String>,
    pub channel: String,
    pub release_date: Option<String>,
    pub release_notes: Option<String>,
    pub release_url: Option<String>,
    pub can_install: bool,
    pub status: String,
    pub checked_at: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolboxUpdateDto {
    pub current_version: String,
    pub available_version: Option<String>,
    pub notes: Option<String>,
    pub date: Option<String>,
    /// False where the package manager owns the install (Linux deb/rpm): the UI only informs.
    pub can_install: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadProgress {
    pub installation_id: String,
    pub downloaded: u64,
    pub total: Option<u64>,
}

// ---------- Settings ----------

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct GeneralSettings {
    pub theme: String,
    /// Key of the icon shown in the tray and the popup header.
    pub icon: String,
    pub language: String,
    pub launch_at_startup: bool,
    pub minimize_to_tray: bool,
    pub notifications: bool,
}

impl Default for GeneralSettings {
    fn default() -> Self {
        Self {
            theme: "system".into(),
            icon: "lid-cube".into(),
            language: "en".into(),
            launch_at_startup: false,
            minimize_to_tray: true,
            notifications: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct WorkspaceSettings {
    pub excluded_directories: Vec<String>,
    pub auto_scan: bool,
    pub scan_interval_hours: u32,
    pub nested_projects: bool,
}

impl Default for WorkspaceSettings {
    fn default() -> Self {
        Self {
            excluded_directories: crate::infrastructure::filesystem::scanner::default_exclusions(),
            auto_scan: false,
            scan_interval_hours: 24,
            nested_projects: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct IdeSettings {
    pub default_product_key: String,
}

impl Default for IdeSettings {
    fn default() -> Self {
        Self { default_product_key: "openidea".into() }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct UpdateSettings {
    pub auto_check: bool,
    pub check_interval_hours: u32,
    pub channel: String,
    pub notify: bool,
}

impl Default for UpdateSettings {
    fn default() -> Self {
        Self { auto_check: true, check_interval_hours: 24, channel: "stable".into(), notify: true }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct SettingsDto {
    pub general: GeneralSettings,
    pub workspace: WorkspaceSettings,
    pub ide: IdeSettings,
    pub updates: UpdateSettings,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StorageInfo {
    pub data_dir: String,
    pub database_path: String,
    pub logs_dir: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteDto {
    pub kind: crate::shared::remote::RemoteKind,
    /// SSH configuration id, or the dev container's local folder.
    pub authority: String,
    /// Path on the remote side.
    pub path: String,
}
