//! Product catalog sync, installation detection/registration and launching.

use std::{path::Path, sync::Arc, time::Duration};

use sqlx::SqlitePool;

use crate::{
    application::{
        dto::{DetectionReport, InstallationDto, LaunchAccepted, ProcessEvent, ProductDto},
        events::{self, emit, EventSink},
    },
    error::{AppError, AppResult},
    infrastructure::process::{self, Console},
    integrations::{self, products as catalog, ProductDescriptor},
    persistence::{products, projects},
    shared::time::new_id,
};

/// Mirrors integration descriptors into `products` / `product_capabilities` (startup).
pub async fn sync_catalog(db: &SqlitePool) -> AppResult<()> {
    for d in catalog() {
        products::sync_product(db, &d.key, &d.display_name, &d.description, &d.capabilities()).await?;
    }
    Ok(())
}

pub async fn list(db: &SqlitePool) -> AppResult<Vec<ProductDto>> {
    let counts = products::counts(db).await?;
    let mut out = Vec::new();
    for d in catalog() {
        out.push(ProductDto {
            id: products::product_id(db, &d.key).await?,
            product_key: d.key.clone(),
            display_name: d.display_name.clone(),
            description: d.description.clone(),
            capabilities: d.capabilities().iter().map(|c| c.to_string()).collect(),
            project_technologies: d.project_technologies.clone(),
            installation_count: counts.iter().find(|(k, _)| *k == d.key).map_or(0, |c| c.1),
            download_url: d.download_page(),
        });
    }
    Ok(out)
}

async fn detect_one(db: &SqlitePool, d: &'static ProductDescriptor) -> AppResult<i64> {
    let found = tokio::time::timeout(Duration::from_secs(60), integrations::discover(d))
        .await
        .map_err(|_| AppError::integration(format!("{} detection timed out", d.display_name)))?;
    let mut seen = Vec::new();
    for f in &found {
        let exe = f.executable.display().to_string();
        let dir = f.install_dir.display().to_string();
        let (inst, _) = products::upsert(
            db,
            &products::NewInstallation {
                product_key: &d.key,
                display_name: &d.display_name,
                executable_path: &exe,
                installation_path: &dir,
                version: f.version.as_deref(),
                architecture: Some(crate::infrastructure::platform::arch()),
                channel: f.channel.as_deref(),
                status: "detected",
            },
        )
        .await?;
        seen.push(inst.id);
    }
    // Known installations whose executable vanished are flagged, never deleted.
    for inst in products::list(db, Some(&d.key)).await? {
        if inst.status != "missing" && !Path::new(&inst.executable_path).is_file() {
            products::set_missing(db, &inst.id).await?;
        }
    }
    Ok(seen.len() as i64)
}

/// Runs discovery for every product; one product failing does not affect the others.
pub async fn detect_all(db: &SqlitePool, sink: &dyn EventSink) -> Vec<DetectionReport> {
    let results = futures::future::join_all(catalog().iter().map(|d| detect_one(db, d))).await;
    let reports: Vec<DetectionReport> = catalog()
        .iter()
        .zip(results)
        .map(|(d, r)| match r {
            Ok(found) => DetectionReport { product_key: d.key.clone(), found, error: None },
            Err(e) => {
                tracing::warn!(product = %d.key, error = %e, "detection failed");
                DetectionReport { product_key: d.key.clone(), found: 0, error: Some(e.message) }
            }
        })
        .collect();
    let found: Vec<String> = reports.iter().filter(|r| r.found > 0).map(|r| format!("{}={}", r.product_key, r.found)).collect();
    tracing::info!(found = %found.join(" "), "product detection finished");
    emit(sink, events::DETECTION_COMPLETED, &reports);
    reports
}

/// Registers a user-selected executable (portable installs, custom locations).
pub async fn register(db: &SqlitePool, product_key: &str, executable: &str) -> AppResult<InstallationDto> {
    let d = integrations::descriptor(product_key)?;
    let path = crate::infrastructure::platform::selected_program(Path::new(executable)).map_err(AppError::validation)?;
    let exe = path.display().to_string();
    if products::find_by_executable(db, &exe).await?.is_some() {
        return Err(AppError::validation("Installation already registered"));
    }
    let version = integrations::detect_version(d, &path).await;
    let dir = crate::infrastructure::platform::install_root(&path).display().to_string();
    let (inst, _) = products::upsert(
        db,
        &products::NewInstallation {
            product_key: &d.key,
            display_name: &d.display_name,
            executable_path: &exe,
            installation_path: &dir,
            version: version.as_ref().map(|v| v.as_str()),
            architecture: Some(crate::infrastructure::platform::arch()),
            channel: integrations::channel_of(version.as_ref()).as_deref(),
            status: "registered",
        },
    )
    .await?;
    Ok(inst)
}

/// Resolves which installation opens a project: the product it was last opened with, else
/// the default of the preferred product (if it supports the project), else any that does.
pub async fn resolve_for_project(
    db: &SqlitePool,
    last_product: Option<&str>,
    preferred_product: &str,
    technologies: &[String],
) -> AppResult<InstallationDto> {
    // The user already chose this product for the project; honour it even outside its usual
    // technologies.
    if let Some(d) = last_product.and_then(|k| integrations::descriptor(k).ok()) {
        if d.supports(integrations::PROJECT_ASSOCIATION) {
            if let Some(inst) = products::default_for(db, &d.key).await? {
                return Ok(inst);
            }
        }
    }
    let fits = |d: &ProductDescriptor| {
        d.supports(integrations::PROJECT_ASSOCIATION)
            && (d.project_technologies.is_empty() || d.project_technologies.iter().any(|t| technologies.iter().any(|x| x == t)))
    };
    let mut order: Vec<&ProductDescriptor> = catalog().iter().filter(|d| d.key == preferred_product).collect();
    order.extend(catalog().iter().filter(|d| d.key != preferred_product));
    for d in order.into_iter().filter(|d| fits(d)) {
        if let Some(inst) = products::default_for(db, &d.key).await? {
            return Ok(inst);
        }
    }
    Err(AppError::not_found("No IDE installation found. Detect or locate one in Tools."))
}

/// Starts an installation, optionally with a project. Returns immediately; the outcome is
/// reported through `process-started`.
pub async fn launch(
    db: &SqlitePool,
    sink: Arc<dyn EventSink>,
    installation_id: &str,
    project_id: Option<&str>,
) -> AppResult<LaunchAccepted> {
    let inst = products::get(db, installation_id).await?;
    let d = integrations::descriptor(&inst.product_key)?;
    d.require(integrations::LAUNCH)?;
    let exe = Path::new(&inst.executable_path).to_path_buf();
    if !exe.is_file() {
        products::set_missing(db, &inst.id).await?;
        return Err(AppError::not_found(format!("{} executable no longer exists", inst.display_name)));
    }
    let project = match project_id {
        Some(id) => {
            let p = projects::get(db, id).await?;
            if !crate::shared::remote::is_remote(&p.path) && !Path::new(&p.path).is_dir() {
                projects::set_missing(db, id, true).await?;
                return Err(AppError::not_found("Project folder no longer exists"));
            }
            Some(p)
        }
        None => None,
    };
    let remote = project.as_ref().is_some_and(|p| crate::shared::remote::is_remote(&p.path));
    let (args, cwd) = match &project {
        // The IDE connects to the host itself; there is no local folder to start in.
        Some(p) if remote => (d.remote_launch_args(&p.path)?, None),
        _ => (
            d.launch_args(&inst.launch_args, project.as_ref().map(|p| Path::new(&p.path)))?,
            project.as_ref().map(|p| Path::new(&p.path).to_path_buf()),
        ),
    };
    let launch_id = new_id();

    if let Some(p) = &project {
        projects::touch_opened(db, &p.id, &inst.product_key).await?;
    }

    let event = |ok: bool, pid: Option<u32>, message: Option<String>| ProcessEvent {
        launch_id: launch_id.clone(),
        installation_id: inst.id.clone(),
        project_id: project.as_ref().map(|p| p.id.clone()),
        ok,
        pid,
        message,
    };

    if d.launch.wait_for_exit && project.is_some() && !remote {
        // CLI launcher: exit code tells whether the running IDE accepted the project.
        let ev = event(true, None, None);
        tokio::spawn(async move {
            let result = process::wait_status(&exe, &args, cwd.as_deref(), Duration::from_secs(35)).await;
            let ev = match result {
                Ok(s) if s.success() => ev,
                Ok(s) => ProcessEvent { ok: false, message: Some(format!("The IDE reported an error (exit code {:?})", s.code())), ..ev },
                Err(e) => ProcessEvent { ok: false, message: Some(e.message), ..ev },
            };
            emit(sink.as_ref(), events::PROCESS_STARTED, &ev);
        });
    } else {
        let pid = process::spawn(&exe, &args, cwd.as_deref(), Console::Detached)?;
        emit(sink.as_ref(), events::PROCESS_STARTED, &event(true, Some(pid), None));
    }
    Ok(LaunchAccepted { launch_id })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{application::events::Recorder, infrastructure::database::connect_memory};

    /// A dummy program file the platform accepts (executable bit on Unix).
    fn write_program(path: &std::path::Path) {
        std::fs::write(path, "not a real program").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
    }

    #[tokio::test]
    async fn register_validates_and_resolves_by_technology() {
        let db = connect_memory().await.unwrap();
        sync_catalog(&db).await.unwrap();
        assert_eq!(list(&db).await.unwrap().len(), integrations::products().len());

        assert!(register(&db, "crabcraft", "relative.exe").await.is_err());
        assert!(register(&db, "crabcraft", r"C:\missing\CrabCraft.exe").await.is_err());
        let dir = tempfile::tempdir().unwrap();
        let exe = dir.path().join("CrabCraft.exe");
        write_program(&exe);
        let inst = register(&db, "crabcraft", &exe.display().to_string()).await.unwrap();
        assert!(inst.is_default);
        assert_eq!(inst.status, "registered");
        assert!(register(&db, "crabcraft", &exe.display().to_string()).await.is_err(), "duplicate");

        // OpenIDEA is preferred but missing; CrabCraft fits a Rust project only.
        let rust = resolve_for_project(&db, None, "openidea", &["Rust".into()]).await.unwrap();
        assert_eq!(rust.id, inst.id);
        assert!(resolve_for_project(&db, None, "openidea", &["Go".into()]).await.is_err());
    }

    #[tokio::test]
    async fn launch_of_vanished_executable_marks_missing() {
        let db = connect_memory().await.unwrap();
        sync_catalog(&db).await.unwrap();
        let dir = tempfile::tempdir().unwrap();
        let exe = dir.path().join("DotCraft.exe");
        write_program(&exe);
        let inst = register(&db, "dotcraft", &exe.display().to_string()).await.unwrap();
        std::fs::remove_file(&exe).unwrap();
        let sink: Arc<dyn EventSink> = Arc::new(Recorder::default());
        assert!(launch(&db, sink, &inst.id, None).await.is_err());
        assert_eq!(products::get(&db, &inst.id).await.unwrap().status, "missing");
    }
}
