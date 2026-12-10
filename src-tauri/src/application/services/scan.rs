//! Project scan orchestration: walks enabled roots on a blocking thread, upserts results in
//! per-batch transactions, emits throttled progress, then flags projects whose folder vanished.

use std::{
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::{Duration, Instant},
};

use sqlx::SqlitePool;
use tokio::sync::mpsc;

use crate::{
    application::{
        dto::{ScanFailed, ScanProgress, ScanResult},
        events::{self, emit, EventSink},
    },
    error::AppResult,
    infrastructure::filesystem::{
        detector, git,
        scanner::{self, ScanOptions},
    },
    persistence::{projects, scan_roots, settings},
};

enum Msg {
    Progress(u64, String),
    Found(PathBuf, Vec<&'static str>, Option<git::GitInfo>),
}

const BATCH: usize = 50;
const PROGRESS_EVERY: Duration = Duration::from_millis(100);

pub async fn run(db: &SqlitePool, sink: &dyn EventSink, scan_id: &str, cancel: Arc<AtomicBool>) {
    match scan(db, sink, scan_id, cancel).await {
        Ok(result) => emit(sink, events::SCAN_COMPLETED, &result),
        Err(e) => {
            tracing::error!(error = %e, "project scan failed");
            emit(sink, events::SCAN_FAILED, &ScanFailed { scan_id: scan_id.into(), message: e.message });
        }
    }
}

async fn scan(db: &SqlitePool, sink: &dyn EventSink, scan_id: &str, cancel: Arc<AtomicBool>) -> AppResult<ScanResult> {
    let started = Instant::now();
    let roots: Vec<PathBuf> = scan_roots::list(db).await?.into_iter().filter(|r| r.enabled).map(|r| PathBuf::from(r.path)).collect();
    let cfg = settings::get(db).await?.workspace;
    let options = ScanOptions {
        excluded_names: cfg.excluded_directories.iter().map(|s| s.trim().to_lowercase()).filter(|s| !s.is_empty()).collect(),
        nested: cfg.nested_projects,
        ..Default::default()
    };

    let (tx, mut rx) = mpsc::channel::<Msg>(256);
    let walk_roots = roots.clone();
    let walk_cancel = cancel.clone();
    let walker = tokio::task::spawn_blocking(move || {
        let mut visited_total = 0u64;
        let mut cancelled = false;
        for root in walk_roots {
            if !root.is_dir() {
                tracing::warn!(root = %root.display(), "scan root not accessible");
                continue;
            }
            let base = visited_total;
            let stats = scanner::walk(
                &root,
                &options,
                &walk_cancel,
                |n, p| {
                    let _ = tx.blocking_send(Msg::Progress(base + n, p.display().to_string()));
                },
                |f| {
                    let info = git::read(&f.path);
                    let _ = tx.blocking_send(Msg::Found(f.path, f.technologies, info));
                },
            );
            visited_total += stats.visited;
            if stats.cancelled {
                cancelled = true;
                break;
            }
        }
        cancelled
    });

    let (mut added, mut updated, mut found) = (0u64, 0u64, 0u64);
    let mut batch: Vec<(PathBuf, Vec<&'static str>, Option<git::GitInfo>)> = Vec::with_capacity(BATCH);
    let mut last_emit = Instant::now() - PROGRESS_EVERY;
    let mut last_progress = (0u64, String::new());

    while let Some(msg) = rx.recv().await {
        match msg {
            Msg::Progress(n, path) => last_progress = (n, path),
            Msg::Found(path, techs, info) => {
                found += 1;
                batch.push((path, techs, info));
                if batch.len() >= BATCH {
                    let (a, u) = flush(db, &mut batch).await?;
                    added += a;
                    updated += u;
                }
            }
        }
        if last_emit.elapsed() >= PROGRESS_EVERY {
            last_emit = Instant::now();
            emit(
                sink,
                events::SCAN_PROGRESS,
                &ScanProgress { scan_id: scan_id.into(), visited_dirs: last_progress.0, found, current_path: last_progress.1.clone() },
            );
        }
    }
    let (a, u) = flush(db, &mut batch).await?;
    added += a;
    updated += u;
    let cancelled = walker.await.unwrap_or(true) || cancel.load(Ordering::Relaxed);
    let missing = if cancelled { 0 } else { refresh_missing(db, Some(&roots)).await? };

    Ok(ScanResult { scan_id: scan_id.into(), added, updated, missing, cancelled, duration_ms: started.elapsed().as_millis() as u64 })
}

/// One transaction per batch: an interrupted scan never leaves half-written projects.
async fn flush(db: &SqlitePool, batch: &mut Vec<(PathBuf, Vec<&'static str>, Option<git::GitInfo>)>) -> AppResult<(u64, u64)> {
    if batch.is_empty() {
        return Ok((0, 0));
    }
    let mut tx = db.begin().await?;
    let (mut added, mut updated) = (0, 0);
    for (path, techs, info) in batch.drain(..) {
        let d = projects::Detected { path: &path, technologies: &techs, project_type: detector::project_type(&techs), git: info };
        match projects::upsert_detected(&mut tx, &d).await? {
            projects::Upsert::Added(_) => added += 1,
            projects::Upsert::Updated(_) => updated += 1,
        }
    }
    tx.commit().await?;
    Ok((added, updated))
}

/// Flags projects whose directory no longer exists (and clears the flag when it is back).
/// Limited to projects under `roots` when given. Returns the number of missing projects.
pub async fn refresh_missing(db: &SqlitePool, roots: Option<&[PathBuf]>) -> AppResult<u64> {
    let all = projects::all_paths(db).await?;
    let key = |p: &str| PathBuf::from(crate::infrastructure::platform::path_key(p));
    let prefixes: Option<Vec<PathBuf>> = roots.map(|r| r.iter().map(|p| key(&p.to_string_lossy())).collect());
    let checked = tokio::task::spawn_blocking(move || {
        all.into_iter()
            // Touching `\\wsl.localhost` boots the distro; WSL projects are checked when opened.
            .filter(|(_, path, _)| crate::shared::wsl::distro(path).is_none() && !crate::shared::remote::is_remote(path))
            .filter(|(_, path, _)| {
                // Whole components: a root `/code` does not hold `/code2`.
                prefixes.as_ref().map_or(true, |ps| ps.iter().any(|p| key(path).starts_with(p)))
            })
            .map(|(id, path, was)| (id, was, !std::path::Path::new(&path).is_dir()))
            .collect::<Vec<_>>()
    })
    .await
    .unwrap_or_default();
    let mut missing = 0;
    for (id, was, now_missing) in checked {
        if now_missing {
            missing += 1;
        }
        if was != now_missing {
            projects::set_missing(db, &id, now_missing).await?;
        }
    }
    Ok(missing)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{application::dto::ProjectQuery, application::events::Recorder, infrastructure::database::connect_memory};

    #[tokio::test]
    async fn scans_roots_and_flags_missing() {
        let db = connect_memory().await.unwrap();
        let dir = tempfile::tempdir().unwrap();
        for p in ["api", "web", "web/node_modules/x"] {
            std::fs::create_dir_all(dir.path().join(p)).unwrap();
        }
        std::fs::write(dir.path().join("api/Cargo.toml"), "").unwrap();
        std::fs::write(dir.path().join("web/package.json"), "").unwrap();
        std::fs::write(dir.path().join("web/node_modules/x/package.json"), "").unwrap();
        let root = dunce::canonicalize(dir.path()).unwrap();
        scan_roots::add(&db, &root.display().to_string()).await.unwrap();

        let sink = Recorder::default();
        run(&db, &sink, "s1", Arc::new(AtomicBool::new(false))).await;
        let names = sink.names();
        assert_eq!(names.last().map(String::as_str), Some(events::SCAN_COMPLETED));
        let page = projects::list(&db, &ProjectQuery::default()).await.unwrap();
        assert_eq!(page.total, 2, "node_modules is excluded");

        // Re-scan is idempotent.
        run(&db, &sink, "s2", Arc::new(AtomicBool::new(false))).await;
        assert_eq!(projects::list(&db, &ProjectQuery::default()).await.unwrap().total, 2);

        std::fs::remove_dir_all(dir.path().join("api")).unwrap();
        // `<root>/ap` is a prefix of `<root>/api` as text, not as a path.
        assert_eq!(refresh_missing(&db, Some(&[root.join("ap")])).await.unwrap(), 0);
        assert_eq!(refresh_missing(&db, Some(std::slice::from_ref(&root))).await.unwrap(), 1);
        assert_eq!(refresh_missing(&db, None).await.unwrap(), 1);
        let page = projects::list(&db, &ProjectQuery::default()).await.unwrap();
        assert!(page.items.iter().any(|p| p.name == "api" && p.missing), "project row kept, flagged missing");
    }
}
