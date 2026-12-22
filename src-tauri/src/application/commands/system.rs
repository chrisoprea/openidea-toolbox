//! Settings, data storage and WSL.

use tauri::{AppHandle, State};
use tauri_plugin_autostart::ManagerExt;

use crate::{
    application::{
        dto::{SettingsDto, StorageInfo},
        state::AppState,
    },
    error::{AppError, AppResult, ErrorCode},
    persistence::settings,
};

#[tauri::command]
pub async fn settings_get(state: State<'_, AppState>) -> AppResult<SettingsDto> {
    settings::get(&state.db).await
}

fn validate(s: &SettingsDto) -> AppResult<()> {
    if !matches!(s.general.theme.as_str(), "light" | "dark" | "system") {
        return Err(AppError::validation("Unknown theme"));
    }
    if !crate::tray::is_icon(&s.general.icon) {
        return Err(AppError::validation("Unknown icon"));
    }
    if !matches!(s.updates.channel.as_str(), "stable" | "nightly") {
        return Err(AppError::validation("Unknown update channel"));
    }
    if s.updates.check_interval_hours < 1 {
        return Err(AppError::validation("Check interval must be at least 1 hour"));
    }
    if s.workspace.scan_interval_hours < 1 {
        return Err(AppError::validation("Scan interval must be at least 1 hour"));
    }
    crate::integrations::descriptor(&s.ide.default_product_key)?;
    Ok(())
}

#[tauri::command]
pub async fn settings_update(app: AppHandle, state: State<'_, AppState>, settings: SettingsDto) -> AppResult<SettingsDto> {
    validate(&settings)?;
    let previous = settings::get(&state.db).await?;
    if previous.general.launch_at_startup != settings.general.launch_at_startup {
        let auto = app.autolaunch();
        let r = if settings.general.launch_at_startup { auto.enable() } else { auto.disable() };
        r.map_err(|e| AppError::new(ErrorCode::PermissionDenied, "Could not change startup setting").with_details(e))?;
    }
    settings::save(&state.db, &settings).await?;
    crate::tray::set_hide_on_blur(settings.general.minimize_to_tray);
    if previous.general.icon != settings.general.icon {
        // Saved either way: a tray that rejects the change shows the new icon at the next start.
        if let Err(e) = crate::tray::set_icon(&app, &settings.general.icon) {
            tracing::warn!(error = %e, "could not change the tray icon");
        }
    }
    settings::get(&state.db).await
}

#[tauri::command]
pub async fn storage_info(state: State<'_, AppState>) -> AppResult<StorageInfo> {
    Ok(StorageInfo {
        data_dir: state.paths.root.display().to_string(),
        database_path: state.paths.database_file().display().to_string(),
        logs_dir: state.paths.logs.display().to_string(),
    })
}

/// Consistent online backup via `VACUUM INTO` into the chosen folder.
#[tauri::command]
pub async fn storage_backup(state: State<'_, AppState>, path: String) -> AppResult<String> {
    let dir = crate::shared::paths::canonical_dir(std::path::Path::new(path.trim()))?;
    let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S");
    let file = dir.join(format!("toolbox-backup-{stamp}.db"));
    if file.exists() {
        return Err(AppError::validation("Backup file already exists"));
    }
    sqlx::query("VACUUM INTO ?").bind(file.display().to_string()).execute(&state.db).await?;
    Ok(file.display().to_string())
}

/// Installed WSL distributions, for the environment switcher.
#[tauri::command]
pub async fn wsl_distros() -> AppResult<Vec<String>> {
    Ok(crate::shared::wsl::distros().await)
}

/// The UI opens a native dialog (`true`) or closed it (`false`); see `tray::set_dialog_open`.
#[tauri::command]
pub fn popup_dialog_open(open: bool) -> AppResult<()> {
    crate::tray::set_dialog_open(open);
    Ok(())
}
