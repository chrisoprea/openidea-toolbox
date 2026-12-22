mod application;
mod domain;
mod error;
mod infrastructure;
mod integrations;
mod notify;
mod persistence;
mod shared;
mod tray;

use std::time::Duration;

use tauri::{AppHandle, Manager};

use application::{commands, services, state::AppState};
use shared::paths::AppPaths;

pub fn run() {
    // Before anything looks up tools: GUI launches on macOS/Linux miss the shell profile PATH.
    infrastructure::platform::adopt_login_shell_path();
    tauri::Builder::default()
        // Must be registered first: focuses the existing window on a second launch.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| tray::show(app)))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_clipboard_manager::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            Some(vec![infrastructure::platform::AUTOSTART_ARG]),
        ))
        .setup(|app| {
            // Menu bar app: no Dock icon or app switcher entry (Info.plist sets LSUIElement too).
            #[cfg(target_os = "macos")]
            app.set_activation_policy(tauri::ActivationPolicy::Accessory);
            let root = app.path().data_dir()?.join("OpenIDEAToolbox");
            let paths = AppPaths::new(root);
            paths.ensure()?;
            let guard = infrastructure::logging::init(&paths.logs);
            app.manage(guard);
            tracing::info!(version = env!("CARGO_PKG_VERSION"), data = %paths.root.display(), "starting");

            let (db, icon) = tauri::async_runtime::block_on(async {
                let db = infrastructure::database::connect(&paths.database_file()).await?;
                services::products::sync_catalog(&db).await?;
                let cfg = persistence::settings::get(&db).await.unwrap_or_default();
                tray::set_hide_on_blur(cfg.general.minimize_to_tray);
                Ok::<_, error::AppError>((db, cfg.general.icon))
            })?;
            app.manage(AppState::new(db, paths));
            tray::setup(app.handle(), &icon)?;
            refresh_login_item(app.handle());
            if infrastructure::platform::opens_popup_at_start(std::env::args_os()) {
                tray::show(app.handle());
            }
            spawn_background(app.handle().clone());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::projects::projects_list,
            commands::projects::projects_get,
            commands::projects::projects_technologies,
            commands::projects::projects_register,
            commands::projects::projects_update,
            commands::projects::projects_remove,
            commands::projects::projects_set_favorite,
            commands::projects::projects_set_pinned,
            commands::projects::projects_open,
            commands::projects::projects_open_explorer,
            commands::projects::projects_open_terminal,
            commands::projects::projects_open_git_remote,
            commands::projects::projects_scan,
            commands::projects::projects_scan_cancel,
            commands::projects::groups_list,
            commands::projects::groups_create,
            commands::projects::groups_rename,
            commands::projects::groups_delete,
            commands::projects::tags_list,
            commands::projects::projects_import_recent,
            commands::projects::scan_roots_list,
            commands::projects::scan_roots_add,
            commands::projects::scan_roots_remove,
            commands::projects::scan_roots_set_enabled,
            commands::products::products_list,
            commands::products::products_detect,
            commands::products::products_open_download,
            commands::products::installations_list,
            commands::products::installations_register,
            commands::products::installations_rename,
            commands::products::installations_set_default,
            commands::products::installations_set_launch_args,
            commands::products::installations_remove,
            commands::products::installations_launch,
            commands::products::installations_run_as_admin,
            commands::products::installations_reveal,
            commands::products::installations_uninstall,
            commands::products::installations_reorder,
            commands::updates::updates_get_status,
            commands::updates::updates_check,
            commands::updates::updates_install,
            commands::updates::products_install,
            commands::updates::toolbox_update_check,
            commands::updates::toolbox_update_install,
            commands::system::wsl_distros,
            commands::system::popup_dialog_open,
            commands::system::settings_get,
            commands::system::settings_update,
            commands::system::storage_info,
            commands::system::storage_backup,
        ])
        .run(tauri::generate_context!())
        .expect("error while running OpenIDEA Toolbox");
}

/// Rewrites an enabled login item, so it starts the current executable (an AppImage may have
/// moved) with the current arguments.
fn refresh_login_item(app: &AppHandle) {
    use tauri_plugin_autostart::ManagerExt;
    let auto = app.autolaunch();
    if auto.is_enabled().unwrap_or(false) {
        if let Err(e) = auto.enable() {
            tracing::warn!(error = %e, "could not refresh the login item");
        }
    }
}

/// Imports the IDEs' recent projects and tells the UI to reload when something changed.
pub(crate) async fn import_recent(app: &AppHandle) {
    let state = app.state::<AppState>();
    match services::recent::import_all(&state.db).await {
        Ok(0) => {}
        Ok(n) => {
            tracing::info!(changed = n, "imported OpenIDEA recent projects");
            application::events::emit(app, application::events::PROJECTS_CHANGED, &n);
        }
        Err(e) => tracing::warn!(error = %e, "OpenIDEA recent import failed"),
    }
}

/// Startup housekeeping (missing projects, product detection) and the scheduled update checks
/// and scans.
fn spawn_background(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        let state = app.state::<AppState>();
        let db = &state.db;
        if let Err(e) = services::scan::refresh_missing(db, None).await {
            tracing::warn!(error = %e, "missing-project refresh failed");
        }
        import_recent(&app).await;
        // Detection is cheap and keeps versions current after external updates.
        services::products::detect_all(db, &app).await;

        let mut last_check: Option<std::time::Instant> = None;
        let mut last_scan: Option<std::time::Instant> = None;
        loop {
            let cfg = persistence::settings::get(db).await.unwrap_or_default();
            let due = |last: Option<std::time::Instant>, hours: u32| {
                last.map_or(true, |t| t.elapsed() >= Duration::from_secs(u64::from(hours.max(1)) * 3600))
            };
            if cfg.updates.auto_check && due(last_check, cfg.updates.check_interval_hours) {
                last_check = Some(std::time::Instant::now());
                let before = persistence::updates::list(db).await.unwrap_or_default();
                match services::updates::check_all(db, &state.http, &app).await {
                    Ok(after) => {
                        let fresh = notify::new_updates(&before, &after);
                        if !fresh.is_empty() {
                            notify::send(&app, db, "Updates available", &fresh.join(", ")).await;
                        }
                    }
                    Err(e) => tracing::warn!(error = %e, "scheduled update check failed"),
                }
            }
            if cfg.workspace.auto_scan && due(last_scan, cfg.workspace.scan_interval_hours) {
                last_scan = Some(std::time::Instant::now());
                let idle = state.scans.lock().map(|s| s.is_empty()).unwrap_or(false);
                if idle {
                    let id = shared::time::new_id();
                    let flag = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
                    state.scans.lock().expect("scan registry").insert(id.clone(), flag.clone());
                    services::scan::run(db, &app, &id, flag).await;
                    state.scans.lock().expect("scan registry").remove(&id);
                }
            }
            tokio::time::sleep(Duration::from_secs(15 * 60)).await;
        }
    });
}
