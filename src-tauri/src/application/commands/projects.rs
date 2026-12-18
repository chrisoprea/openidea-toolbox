use std::{
    path::Path,
    sync::{atomic::AtomicBool, Arc},
};

use tauri::{AppHandle, State};

use crate::{
    application::{
        dto::{GroupDto, LaunchAccepted, Page, ProjectDto, ProjectQuery, ProjectUpdate, ScanRootDto, ScanStarted},
        events::EventSink,
        services::{git_status, products as product_service, scan},
        state::AppState,
    },
    error::{AppError, AppResult},
    infrastructure::{
        filesystem::{detector, git},
        platform,
    },
    persistence::{projects, scan_roots, settings},
    shared::{paths::canonical_dir, time::new_id},
};

#[tauri::command]
pub async fn projects_list(state: State<'_, AppState>, query: ProjectQuery) -> AppResult<Page<ProjectDto>> {
    let mut page = projects::list(&state.db, &query).await?;
    git_status::refresh(&state.db, &mut page.items).await?;
    Ok(page)
}

#[tauri::command]
pub async fn projects_get(state: State<'_, AppState>, id: String) -> AppResult<ProjectDto> {
    projects::get(&state.db, &id).await
}

#[tauri::command]
pub async fn projects_technologies(state: State<'_, AppState>) -> AppResult<Vec<String>> {
    projects::technologies(&state.db).await
}

#[tauri::command]
pub async fn projects_register(state: State<'_, AppState>, path: String) -> AppResult<ProjectDto> {
    let dir = canonical_dir(Path::new(path.trim()))?;
    let path_str = dir.display().to_string();
    if projects::find_by_path(&state.db, &path_str).await?.is_some() {
        return Err(AppError::validation("Project is already registered"));
    }
    let (techs, info) = {
        let d = dir.clone();
        tokio::task::spawn_blocking(move || (detector::detect(&d), git::read(&d))).await.unwrap_or_default()
    };
    let mut conn = state.db.acquire().await?;
    let detected = projects::Detected { path: &dir, technologies: &techs, project_type: detector::project_type(&techs), git: info };
    let id = match projects::upsert_detected(&mut conn, &detected).await? {
        projects::Upsert::Added(id) | projects::Upsert::Updated(id) => id,
    };
    drop(conn);
    let p = projects::get(&state.db, &id).await?;
    Ok(p)
}

#[tauri::command]
pub async fn projects_update(state: State<'_, AppState>, request: ProjectUpdate) -> AppResult<ProjectDto> {
    projects::update(&state.db, &request).await?;
    projects::get(&state.db, &request.id).await
}

/// Removes the project from the catalog only; the folder on disk is never touched.
#[tauri::command]
pub async fn projects_remove(state: State<'_, AppState>, id: String) -> AppResult<()> {
    let p = projects::get(&state.db, &id).await?;
    projects::remove(&state.db, &id).await?;
    crate::application::services::recent::remember_removed(&state.db, &p.path).await?;
    Ok(())
}

#[tauri::command]
pub async fn projects_set_favorite(state: State<'_, AppState>, id: String, value: bool) -> AppResult<ProjectDto> {
    projects::set_flag(&state.db, &id, projects::Flag::Favorite, value).await?;
    projects::get(&state.db, &id).await
}

#[tauri::command]
pub async fn projects_set_pinned(state: State<'_, AppState>, id: String, value: bool) -> AppResult<ProjectDto> {
    projects::set_flag(&state.db, &id, projects::Flag::Pinned, value).await?;
    projects::get(&state.db, &id).await
}

#[tauri::command]
pub async fn projects_open(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
    installation_id: Option<String>,
) -> AppResult<LaunchAccepted> {
    // Focus moves to what we start; keep the popup up briefly.
    crate::tray::hold_open_for_launch();
    let p = projects::get(&state.db, &id).await?;
    let installation_id = match installation_id {
        Some(i) => i,
        None => {
            let preferred = settings::get(&state.db).await?.ide.default_product_key;
            product_service::resolve_for_project(&state.db, p.last_product_key.as_deref(), &preferred, &p.technologies).await?.id
        }
    };
    let sink: Arc<dyn EventSink> = Arc::new(app);
    product_service::launch(&state.db, sink, &installation_id, Some(&id)).await
}

async fn existing_dir(state: &AppState, id: &str) -> AppResult<std::path::PathBuf> {
    let p = projects::get(&state.db, id).await?;
    if crate::shared::remote::is_remote(&p.path) {
        return Err(AppError::unsupported("Not available for remote projects"));
    }
    let dir = std::path::PathBuf::from(&p.path);
    if !dir.is_dir() {
        projects::set_missing(&state.db, id, true).await?;
        return Err(AppError::not_found("Project folder no longer exists"));
    }
    Ok(dir)
}

#[tauri::command]
pub async fn projects_open_explorer(state: State<'_, AppState>, id: String) -> AppResult<()> {
    // Focus moves to what we start; keep the popup up briefly.
    crate::tray::hold_open_for_launch();
    let dir = existing_dir(&state, &id).await?;
    platform::open_path(&dir).map_err(|e| AppError::process("Could not open the folder").with_details(e))
}

/// The platform terminal; the path is only used as working directory.
#[tauri::command]
pub async fn projects_open_terminal(state: State<'_, AppState>, id: String) -> AppResult<()> {
    // Focus moves to what we start; keep the popup up briefly.
    crate::tray::hold_open_for_launch();
    let dir = existing_dir(&state, &id).await?;
    platform::open_terminal(&dir)
}

#[tauri::command]
pub async fn projects_open_git_remote(state: State<'_, AppState>, id: String) -> AppResult<()> {
    // Focus moves to what we start; keep the popup up briefly.
    crate::tray::hold_open_for_launch();
    let p = projects::get(&state.db, &id).await?;
    let remote = p.git_remote_url.ok_or_else(|| AppError::not_found("Project has no Git remote"))?;
    let url = git::web_url(&remote).ok_or_else(|| AppError::validation("Git remote is not a web URL"))?;
    platform::open_url(&url).map_err(|e| AppError::process("Could not open the browser").with_details(e))
}

#[tauri::command]
pub async fn projects_scan(app: AppHandle, state: State<'_, AppState>) -> AppResult<ScanStarted> {
    {
        let scans = state.scans.lock().expect("scan registry");
        if !scans.is_empty() {
            return Err(AppError::validation("A scan is already running"));
        }
    }
    if !scan_roots::list(&state.db).await?.iter().any(|r| r.enabled) {
        return Err(AppError::validation("Add a scan folder in Settings first"));
    }
    let scan_id = new_id();
    let cancel = Arc::new(AtomicBool::new(false));
    state.scans.lock().expect("scan registry").insert(scan_id.clone(), cancel.clone());
    let id = scan_id.clone();
    tauri::async_runtime::spawn(async move {
        use tauri::Manager;
        let state = app.state::<AppState>();
        scan::run(&state.db, &app, &id, cancel).await;
        state.scans.lock().expect("scan registry").remove(&id);
    });
    Ok(ScanStarted { scan_id })
}

#[tauri::command]
pub async fn projects_scan_cancel(state: State<'_, AppState>, scan_id: String) -> AppResult<()> {
    if let Some(flag) = state.scans.lock().expect("scan registry").get(&scan_id) {
        flag.store(true, std::sync::atomic::Ordering::Relaxed);
    }
    Ok(())
}

#[tauri::command]
pub async fn groups_list(state: State<'_, AppState>) -> AppResult<Vec<GroupDto>> {
    projects::groups(&state.db).await
}

#[tauri::command]
pub async fn groups_create(state: State<'_, AppState>, name: String) -> AppResult<GroupDto> {
    projects::create_group(&state.db, &name).await
}

#[tauri::command]
pub async fn groups_rename(state: State<'_, AppState>, id: String, name: String) -> AppResult<GroupDto> {
    projects::rename_group(&state.db, &id, &name).await
}

#[tauri::command]
pub async fn groups_delete(state: State<'_, AppState>, id: String) -> AppResult<()> {
    projects::delete_group(&state.db, &id).await
}

#[tauri::command]
pub async fn tags_list(state: State<'_, AppState>) -> AppResult<Vec<String>> {
    projects::tags(&state.db).await
}

#[tauri::command]
pub async fn scan_roots_list(state: State<'_, AppState>) -> AppResult<Vec<ScanRootDto>> {
    scan_roots::list(&state.db).await
}

#[tauri::command]
pub async fn scan_roots_add(state: State<'_, AppState>, path: String) -> AppResult<ScanRootDto> {
    let dir = canonical_dir(Path::new(path.trim()))?;
    scan_roots::add(&state.db, &dir.display().to_string()).await
}

#[tauri::command]
pub async fn scan_roots_remove(state: State<'_, AppState>, id: String) -> AppResult<()> {
    scan_roots::remove(&state.db, &id).await
}

#[tauri::command]
pub async fn scan_roots_set_enabled(state: State<'_, AppState>, id: String, enabled: bool) -> AppResult<ScanRootDto> {
    scan_roots::set_enabled(&state.db, &id, enabled).await
}

/// Pulls every IDE's recent projects into the catalog. Returns how many changed.
#[tauri::command]
pub async fn projects_import_recent(state: State<'_, AppState>) -> AppResult<usize> {
    crate::application::services::recent::import_all(&state.db).await
}
