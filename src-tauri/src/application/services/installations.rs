//! Per-installation actions from the Tools menu: run elevated, reveal, uninstall.

use std::{
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};

use sqlx::SqlitePool;

use crate::{
    application::events::{self, emit, EventSink},
    error::{AppError, AppResult},
    infrastructure::windows,
    integrations::{self, ProductDescriptor},
    persistence::products,
};

/// How long to watch for an interactive uninstaller to remove the executable.
const UNINSTALL_WATCH: Duration = Duration::from_secs(15 * 60);

async fn existing_exe(db: &SqlitePool, id: &str) -> AppResult<(crate::application::dto::InstallationDto, PathBuf)> {
    let inst = products::get(db, id).await?;
    let exe = PathBuf::from(&inst.executable_path);
    if !exe.is_file() {
        products::set_missing(db, id).await?;
        return Err(AppError::not_found(format!("{} executable no longer exists", inst.display_name)));
    }
    Ok((inst, exe))
}

/// Starts the product elevated; Windows shows the UAC prompt.
pub async fn run_as_admin(db: &SqlitePool, id: &str) -> AppResult<()> {
    let (inst, exe) = existing_exe(db, id).await?;
    let d = integrations::descriptor(&inst.product_key)?;
    d.require(integrations::LAUNCH)?;
    let params = windows::quote_args(&d.launch_args(&inst.launch_args, None)?);
    tokio::task::spawn_blocking(move || windows::shell_execute(&exe, &params, exe.parent(), true))
        .await
        .map_err(|e| AppError::process("Could not start the application").with_details(e))?
        .map_err(AppError::process)
}

/// Opens the file manager (Explorer, Finder, …) with the executable selected.
pub async fn reveal(db: &SqlitePool, id: &str) -> AppResult<()> {
    let (_, exe) = existing_exe(db, id).await?;
    // On macOS the user knows the application, not the binary inside its bundle.
    let target = if cfg!(target_os = "macos") { crate::infrastructure::platform::install_root(&exe) } else { exe };
    tauri_plugin_opener::reveal_item_in_dir(&target).map_err(|e| AppError::process("Could not open the folder").with_details(e))
}

/// What an uninstall did: removed right away (Toolbox-managed portable build) or handed
/// over to the product's own uninstaller, which the user completes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub enum UninstallOutcome {
    Removed,
    Started,
}

fn managed_root(d: &ProductDescriptor, exe: &Path) -> Option<PathBuf> {
    let dir = dunce::canonicalize(d.managed_dir()?).ok()?;
    exe.starts_with(&dir).then_some(dir)
}

pub async fn uninstall(db: &SqlitePool, sink: Arc<dyn EventSink>, id: &str) -> AppResult<UninstallOutcome> {
    let (inst, exe) = existing_exe(db, id).await?;
    let exe = dunce::canonicalize(&exe)?;
    let d = integrations::descriptor(&inst.product_key)?;

    if let Some(dir) = managed_root(d, &exe) {
        tokio::task::spawn_blocking(move || std::fs::remove_dir_all(&dir))
            .await
            .map_err(|e| AppError::update("Uninstall failed").with_details(e))?
            .map_err(|e| AppError::update(format!("Close {} before uninstalling it", inst.display_name)).with_details(e))?;
        products::remove(db, id).await?;
        return Ok(UninstallOutcome::Removed);
    }

    let probe = exe.clone();
    let command =
        tokio::task::spawn_blocking(move || integrations::uninstaller_for(d, &probe, &windows::uninstall_entries()).map(str::to_string))
            .await
            .ok()
            .flatten()
            .ok_or_else(|| {
                AppError::unsupported(format!("No uninstaller is registered for {}. Remove it from Toolbox instead.", inst.display_name))
            })?;
    let (program, params) =
        windows::split_command_line(&command).ok_or_else(|| AppError::update("The registered uninstaller is not valid"))?;
    tokio::task::spawn_blocking(move || windows::shell_execute(&program, &params, None, false))
        .await
        .map_err(|e| AppError::update("Could not start the uninstaller").with_details(e))?
        .map_err(AppError::update)?;

    // The uninstaller is interactive; forget the installation once its executable is gone.
    let (db, id) = (db.clone(), id.to_string());
    tokio::spawn(async move {
        let deadline = tokio::time::Instant::now() + UNINSTALL_WATCH;
        while tokio::time::Instant::now() < deadline {
            tokio::time::sleep(Duration::from_secs(2)).await;
            if !exe.exists() {
                if products::remove(&db, &id).await.is_ok() {
                    emit(sink.as_ref(), events::INSTALLATIONS_CHANGED, &());
                }
                return;
            }
        }
    });
    Ok(UninstallOutcome::Started)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        application::{events::Recorder, services::products as service},
        infrastructure::database::connect_memory,
    };

    #[tokio::test]
    async fn uninstall_without_registry_entry_is_refused_and_keeps_files() {
        let db = connect_memory().await.unwrap();
        service::sync_catalog(&db).await.unwrap();
        let dir = tempfile::tempdir().unwrap();
        let exe = dir.path().join("DotCraft.exe");
        std::fs::write(&exe, "").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        let inst = service::register(&db, "dotcraft", &exe.display().to_string()).await.unwrap();
        let sink: Arc<dyn EventSink> = Arc::new(Recorder::default());
        let err = uninstall(&db, sink, &inst.id).await.unwrap_err();
        assert!(matches!(err.code, crate::error::ErrorCode::UnsupportedCapability));
        assert!(exe.exists());
        assert!(products::get(&db, &inst.id).await.is_ok());
    }
}
