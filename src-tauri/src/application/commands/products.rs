use std::sync::Arc;

use tauri::{AppHandle, State};
use tauri_plugin_opener::OpenerExt;

use crate::{
    application::{
        dto::{DetectionReport, InstallationDto, LaunchAccepted, ProductDto},
        events::EventSink,
        services::products as service,
        state::AppState,
    },
    error::{AppError, AppResult},
    integrations,
    persistence::products,
};

#[tauri::command]
pub async fn products_list(state: State<'_, AppState>) -> AppResult<Vec<ProductDto>> {
    service::list(&state.db).await
}

#[tauri::command]
pub async fn products_detect(app: AppHandle, state: State<'_, AppState>) -> AppResult<Vec<DetectionReport>> {
    Ok(service::detect_all(&state.db, &app).await)
}

#[tauri::command]
pub async fn installations_list(state: State<'_, AppState>, product_key: Option<String>) -> AppResult<Vec<InstallationDto>> {
    products::list(&state.db, product_key.as_deref()).await
}

#[tauri::command]
pub async fn installations_register(
    state: State<'_, AppState>,
    product_key: String,
    executable_path: String,
) -> AppResult<InstallationDto> {
    service::register(&state.db, &product_key, executable_path.trim()).await
}

#[tauri::command]
pub async fn installations_rename(state: State<'_, AppState>, id: String, name: String) -> AppResult<InstallationDto> {
    products::rename(&state.db, &id, &name).await
}

#[tauri::command]
pub async fn installations_set_default(state: State<'_, AppState>, id: String) -> AppResult<InstallationDto> {
    products::set_default(&state.db, &id).await
}

#[tauri::command]
pub async fn installations_set_launch_args(state: State<'_, AppState>, id: String, args: Vec<String>) -> AppResult<InstallationDto> {
    products::set_launch_args(&state.db, &id, &args).await
}

/// Forgets the installation; nothing is uninstalled from disk.
#[tauri::command]
pub async fn installations_remove(state: State<'_, AppState>, id: String) -> AppResult<()> {
    products::remove(&state.db, &id).await
}

#[tauri::command]
pub async fn installations_launch(
    app: AppHandle,
    state: State<'_, AppState>,
    installation_id: String,
    project_id: Option<String>,
) -> AppResult<LaunchAccepted> {
    // Focus moves to what we start; keep the popup up briefly.
    crate::tray::hold_open_for_launch();
    let sink: Arc<dyn EventSink> = Arc::new(app);
    service::launch(&state.db, sink, &installation_id, project_id.as_deref()).await
}

/// Opens the product's official download page in the browser. The URL comes from the
/// integration descriptor, never from the frontend.
#[tauri::command]
pub async fn products_open_download(app: AppHandle, product_key: String) -> AppResult<()> {
    // Focus moves to what we start; keep the popup up briefly.
    crate::tray::hold_open_for_launch();
    let url =
        integrations::descriptor(&product_key)?.download_page().ok_or_else(|| AppError::not_found("This product has no download page"))?;
    app.opener().open_url(url, None::<&str>).map_err(|e| AppError::process("Could not open the browser").with_details(e))
}

#[tauri::command]
pub async fn installations_run_as_admin(state: State<'_, AppState>, id: String) -> AppResult<()> {
    // Focus moves to what we start; keep the popup up briefly.
    crate::tray::hold_open_for_launch();
    crate::application::services::installations::run_as_admin(&state.db, &id).await
}

#[tauri::command]
pub async fn installations_reveal(state: State<'_, AppState>, id: String) -> AppResult<()> {
    // Focus moves to what we start; keep the popup up briefly.
    crate::tray::hold_open_for_launch();
    crate::application::services::installations::reveal(&state.db, &id).await
}

/// Removes a Toolbox-managed portable build, or starts the product's registered uninstaller.
#[tauri::command]
pub async fn installations_uninstall(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> AppResult<crate::application::services::installations::UninstallOutcome> {
    let sink: Arc<dyn EventSink> = Arc::new(app);
    crate::application::services::installations::uninstall(&state.db, sink, &id).await
}

/// Saves the order of the Installed list (drag and drop or Ctrl+Shift+Up/Down).
#[tauri::command]
pub async fn installations_reorder(state: State<'_, AppState>, ids: Vec<String>) -> AppResult<()> {
    products::reorder(&state.db, &ids).await
}
