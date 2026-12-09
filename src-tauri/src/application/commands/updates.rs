use std::sync::Arc;

use tauri::{AppHandle, State};
use tauri_plugin_updater::UpdaterExt;

use crate::{
    application::{
        dto::{InstallationDto, ToolboxUpdateDto, UpdateStatusDto},
        events::EventSink,
        services::updates as service,
        state::AppState,
    },
    error::{AppError, AppResult},
    infrastructure::platform,
    persistence::updates,
};

#[tauri::command]
pub async fn updates_get_status(state: State<'_, AppState>) -> AppResult<Vec<UpdateStatusDto>> {
    updates::list(&state.db).await
}

#[tauri::command]
pub async fn updates_check(app: AppHandle, state: State<'_, AppState>) -> AppResult<Vec<UpdateStatusDto>> {
    service::check_all(&state.db, &state.http, &app).await
}

/// Called only after the user confirmed in the UI.
#[tauri::command]
pub async fn updates_install(app: AppHandle, state: State<'_, AppState>, installation_id: String) -> AppResult<UpdateStatusDto> {
    let sink: Arc<dyn EventSink> = Arc::new(app.clone());
    let result = service::install(&state.db, &state.http, &state.paths, sink, &installation_id).await;
    // Installs take a while; tell the user if they hid the popup meanwhile.
    match &result {
        Ok(u) => {
            crate::application::events::emit(&app, crate::application::events::INSTALLATIONS_CHANGED, &());
            crate::notify::send(&app, &state.db, "Update installed", &format!("{} is up to date", u.display_name)).await
        }
        Err(e) => {
            tracing::warn!(installation = %installation_id, error = %e, details = ?e.details, "update failed");
            crate::notify::send(&app, &state.db, "Update failed", &e.message).await
        }
    }
    result
}

/// "Get": downloads, verifies and installs the latest release of a product.
#[tauri::command]
pub async fn products_install(app: AppHandle, state: State<'_, AppState>, product_key: String) -> AppResult<Vec<InstallationDto>> {
    let sink: Arc<dyn EventSink> = Arc::new(app.clone());
    let result = service::get(&state.db, &state.http, &state.paths, sink, &product_key).await;
    let name = crate::integrations::descriptor(&product_key).map_or_else(|_| product_key.clone(), |d| d.display_name.clone());
    match &result {
        Ok(_) => crate::notify::send(&app, &state.db, "Installed", &format!("{name} is ready to use")).await,
        Err(e) => {
            tracing::warn!(product = %product_key, error = %e, details = ?e.details, "install failed");
            crate::notify::send(&app, &state.db, &format!("Could not install {name}"), &e.message).await
        }
    }
    result
}

/// Asks the Toolbox's own release feed (`plugins.updater` in tauri.conf.json) for a newer version.
#[tauri::command]
pub async fn toolbox_update_check(app: AppHandle) -> AppResult<ToolboxUpdateDto> {
    let update = app.updater().map_err(updater_error)?.check().await.map_err(updater_error)?;
    Ok(ToolboxUpdateDto {
        current_version: app.package_info().version.to_string(),
        available_version: update.as_ref().map(|u| u.version.clone()),
        notes: update.as_ref().and_then(|u| u.body.clone()),
        date: update.as_ref().and_then(|u| u.date.map(|d| d.to_string())),
        can_install: platform::self_update_supported(),
    })
}

/// Downloads the update, checks its signature against the embedded public key, installs it and
/// restarts. Called only after the user confirmed in the UI.
#[tauri::command]
pub async fn toolbox_update_install(app: AppHandle) -> AppResult<()> {
    if !platform::self_update_supported() {
        return Err(AppError::update("This installation is updated by the system package manager"));
    }
    let update = app.updater().map_err(updater_error)?.check().await.map_err(updater_error)?;
    let Some(update) = update else {
        return Err(AppError::update("No Toolbox update available"));
    };
    tracing::info!(version = %update.version, "installing Toolbox update");
    update.download_and_install(|_, _| {}, || {}).await.map_err(updater_error)?;
    app.restart()
}

fn updater_error(e: tauri_plugin_updater::Error) -> AppError {
    tracing::warn!(error = %e, "Toolbox update failed");
    AppError::update(format!("Toolbox update failed: {e}"))
}
