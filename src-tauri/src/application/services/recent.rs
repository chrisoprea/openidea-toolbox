//! Imports each product's own recent-projects list (declared by `recentProjects` in its manifest),
//! so projects opened in any IDE appear in the Toolbox without being added by hand.
//! A project the user removed from the Toolbox comes back only if it is opened again afterwards.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};

use serde::Deserialize;
use sqlx::SqlitePool;

use crate::{
    error::AppResult,
    infrastructure::filesystem::{detector, git},
    integrations::{expand, products, RecentSpec},
    persistence::projects,
    shared::time::now,
};

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecentEntry {
    pub path: String,
    #[serde(default)]
    pub opened_at_ms: f64,
}

pub fn parse(json: &str) -> Vec<RecentEntry> {
    serde_json::from_str(json).unwrap_or_default()
}

/// Project paths of OpenIDEA's open windows: `[{ "projects": ["wsl://Ubuntu/...", "D:\x"] }]`.
pub fn parse_window_groups(json: &str) -> Vec<String> {
    #[derive(Deserialize)]
    struct Group {
        #[serde(default)]
        projects: Vec<String>,
    }
    serde_json::from_str::<Vec<Group>>(json).unwrap_or_default().into_iter().flat_map(|g| g.projects).collect()
}

/// Remote projects from OpenIDEA's `remote-project-trust.json`, as locations (`wsl://`, `ssh://`,
/// `devcontainer://`). Each trusted entry is itself JSON:
/// `[{"kind":"wsl","distro":"Ubuntu"},"/home/me/app"]`.
pub fn parse_remote_trust(json: &str) -> Vec<String> {
    #[derive(Deserialize)]
    struct Trust {
        #[serde(default)]
        trusted: Vec<String>,
    }
    #[derive(Deserialize)]
    struct Target {
        kind: String,
        #[serde(default)]
        distro: String,
        #[serde(default)]
        config: String,
        #[serde(default)]
        folder: String,
    }
    let Ok(t) = serde_json::from_str::<Trust>(json) else {
        return Vec::new();
    };
    t.trusted
        .iter()
        .filter_map(|raw| serde_json::from_str::<(Target, String)>(raw).ok())
        .filter(|(_, path)| path.starts_with('/') && path.len() > 1)
        .filter_map(|(t, path)| match t.kind.as_str() {
            "wsl" if !t.distro.is_empty() => Some(format!("wsl://{}{}", t.distro, path)),
            "ssh" if !t.config.is_empty() => Some(crate::shared::remote::ssh_location(&t.config, &path)),
            "devContainer" if !t.folder.is_empty() => Some(crate::shared::remote::devcontainer_location(&t.folder, &t.config, &path)),
            _ => None,
        })
        .collect()
}

fn to_rfc3339(ms: f64) -> Option<String> {
    if ms <= 0.0 {
        return None;
    }
    chrono::DateTime::from_timestamp_millis(ms as i64).map(|d| d.to_rfc3339_opts(chrono::SecondsFormat::Millis, true))
}

const REMOVED_KEY: &str = "import.openidea.removed";

async fn removed_map(db: &SqlitePool) -> AppResult<HashMap<String, String>> {
    let row: Option<(String,)> = sqlx::query_as("SELECT value FROM settings WHERE key = ?").bind(REMOVED_KEY).fetch_optional(db).await?;
    Ok(row.and_then(|(v,)| serde_json::from_str(&v).ok()).unwrap_or_default())
}

/// Remembers that the user removed this path, so the next import does not bring it back.
pub async fn remember_removed(db: &SqlitePool, path: &str) -> AppResult<()> {
    let mut map = removed_map(db).await?;
    map.insert(crate::infrastructure::platform::path_key(path), now());
    sqlx::query(
        "INSERT INTO settings (key, value, updated_at) VALUES (?, ?, ?) \
         ON CONFLICT(key) DO UPDATE SET value = excluded.value, updated_at = excluded.updated_at",
    )
    .bind(REMOVED_KEY)
    .bind(serde_json::to_string(&map)?)
    .bind(now())
    .execute(db)
    .await?;
    Ok(())
}

/// Imports entries; returns how many projects were added or got a newer `last_opened_at`.
/// `product_key` is the product whose recent list this is; it becomes the project's
/// "opened with" product when its entry is the newest one seen.
pub async fn import(db: &SqlitePool, product_key: &str, entries: Vec<RecentEntry>) -> AppResult<usize> {
    let removed = removed_map(db).await?;
    // Touching `\\wsl.localhost` boots the distro, so WSL projects already known are
    // matched by path alone; only new ones are looked at on disk.
    let mut known_wsl = Vec::new();
    let mut rest = Vec::new();
    for e in entries {
        // Remote projects are never looked at from here: they live on another machine.
        if crate::shared::remote::is_remote(&e.path) {
            known_wsl.push((PathBuf::from(&e.path), Vec::new(), None, to_rfc3339(e.opened_at_ms)));
            continue;
        }
        match crate::shared::wsl::normalize(Path::new(&e.path)) {
            Some(p) if projects::find_by_path(db, &p.display().to_string()).await?.is_some() => {
                known_wsl.push((p, Vec::new(), None, to_rfc3339(e.opened_at_ms)));
            }
            _ => rest.push(e),
        }
    }
    let entries = rest;
    // Detection touches the disk: do it off the async runtime.
    let mut detected = tokio::task::spawn_blocking(move || {
        entries
            .into_iter()
            .filter_map(|e| {
                let path = crate::shared::paths::canonical(Path::new(&e.path)).ok()?;
                // Solution or project files (`App.sln`) stand for their folder.
                let dir = if path.is_file() { path.parent()?.to_path_buf() } else { path };
                if !dir.is_dir() {
                    return None;
                }
                let techs = detector::detect(&dir);
                let info = git::read(&dir);
                Some((dir, techs, info, to_rfc3339(e.opened_at_ms)))
            })
            .collect::<Vec<_>>()
    })
    .await
    .unwrap_or_default();
    detected.extend(known_wsl);

    let mut changed = 0;
    for (dir, techs, info, opened_at) in detected {
        let path = dir.display().to_string();
        let mut touched = false;
        let id = match projects::find_by_path(db, &path).await? {
            Some(id) => id,
            None => {
                let removed_at = removed.get(&crate::infrastructure::platform::path_key(&path));
                if removed_at.is_some_and(|r| opened_at.as_deref().map_or(true, |o| o <= r.as_str())) {
                    continue;
                }
                let mut conn = db.acquire().await?;
                let d = projects::Detected { path: &dir, technologies: &techs, project_type: detector::project_type(&techs), git: info };
                touched = true;
                match projects::upsert_detected(&mut conn, &d).await? {
                    projects::Upsert::Added(id) | projects::Upsert::Updated(id) => id,
                }
            }
        };
        if let Some(ts) = opened_at {
            let r = sqlx::query(
                "UPDATE projects SET last_opened_at = ?, last_product_key = ?                  WHERE id = ? AND (last_opened_at IS NULL OR last_opened_at < ?)",
            )
            .bind(&ts)
            .bind(product_key)
            .bind(&id)
            .bind(&ts)
            .execute(db)
            .await?;
            touched |= r.rows_affected() > 0;
        }
        // Without a timestamp, only claim projects no product has claimed yet.
        let r = sqlx::query("UPDATE projects SET last_product_key = ? WHERE id = ? AND last_product_key IS NULL")
            .bind(product_key)
            .bind(&id)
            .execute(db)
            .await?;
        touched |= r.rows_affected() > 0;
        changed += usize::from(touched);
    }
    Ok(changed)
}

/// A welcome-screen project group (`recent-groups.json`).
#[derive(Debug, Deserialize)]
pub struct RecentGroup {
    pub name: String,
    #[serde(default)]
    pub paths: Vec<String>,
}

/// Mirrors OpenIDEA's project groups into Toolbox groups. Only adds; never removes
/// memberships the user changed in the Toolbox. Returns the number of new memberships.
pub async fn import_groups(db: &SqlitePool, groups: Vec<RecentGroup>) -> AppResult<usize> {
    let mut added = 0;
    for g in groups {
        let name = g.name.trim();
        if name.is_empty() || g.paths.is_empty() {
            continue;
        }
        let existing: Option<(String,)> =
            sqlx::query_as("SELECT id FROM project_groups WHERE name = ? COLLATE NOCASE").bind(name).fetch_optional(db).await?;
        let group_id = match existing {
            Some((id,)) => id,
            None => projects::create_group(db, name).await?.id,
        };
        for raw in g.paths {
            let Ok(dir) = crate::shared::paths::canonical(Path::new(&raw)) else {
                continue;
            };
            let Some(pid) = projects::find_by_path(db, &dir.display().to_string()).await? else {
                continue;
            };
            let r = sqlx::query("INSERT OR IGNORE INTO project_group_assignments (project_id, group_id) VALUES (?, ?)")
                .bind(pid)
                .bind(&group_id)
                .execute(db)
                .await?;
            added += r.rows_affected() as usize;
        }
    }
    Ok(added)
}

/// `pathList` format: an array of paths at a JSON pointer, newest first, without timestamps.
/// The newest entry gets the file's modification time, so re-opening a removed project in the
/// IDE brings it back.
pub fn parse_path_list(json: &str, pointer: &str, modified_ms: f64) -> Vec<RecentEntry> {
    let Ok(value) = serde_json::from_str::<serde_json::Value>(json) else {
        return Vec::new();
    };
    let Some(items) = value.pointer(pointer).and_then(|v| v.as_array()) else {
        return Vec::new();
    };
    items
        .iter()
        .filter_map(|v| v.as_str())
        .enumerate()
        .map(|(i, p)| RecentEntry { path: p.to_string(), opened_at_ms: if i == 0 { modified_ms } else { 0.0 } })
        .collect()
}

fn modified_ms(path: &Path) -> f64 {
    std::fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0.0, |d| d.as_millis() as f64)
}

async fn import_product(db: &SqlitePool, key: &str, spec: &RecentSpec) -> AppResult<usize> {
    match spec {
        RecentSpec::Openidea { file, groups_file, windows_file, remote_trust_file } => {
            let Some(file) = expand(file) else {
                return Ok(0);
            };
            let Ok(text) = tokio::fs::read_to_string(&file).await else {
                return Ok(0);
            };
            let mut entries = parse(&text);
            // Open windows count as "opened now-ish": the file is rewritten when they change.
            if let Some(f) = windows_file.as_deref().and_then(expand) {
                if let Ok(t) = tokio::fs::read_to_string(&f).await {
                    let at = modified_ms(&f);
                    entries.extend(parse_window_groups(&t).into_iter().map(|path| RecentEntry { path, opened_at_ms: at }));
                }
            }
            // Trusted remote projects were opened at some point; no timestamp is kept.
            if let Some(f) = remote_trust_file.as_deref().and_then(expand) {
                if let Ok(t) = tokio::fs::read_to_string(&f).await {
                    entries.extend(parse_remote_trust(&t).into_iter().map(|path| RecentEntry { path, opened_at_ms: 0.0 }));
                }
            }
            for e in &mut entries {
                if let Some(p) = crate::shared::wsl::from_location(&e.path) {
                    e.path = p;
                }
            }
            // SSH / dev container projects only when the product can be told to open them.
            let opens_remote = crate::integrations::descriptor(key).is_ok_and(|d| d.supports(crate::integrations::REMOTE_PROJECTS));
            entries.retain(|e| opens_remote || !crate::shared::remote::is_remote(&e.path));
            let mut changed = import(db, key, entries).await?;
            if let Some(groups) = groups_file.as_deref().and_then(expand) {
                if let Ok(text) = tokio::fs::read_to_string(groups).await {
                    changed += import_groups(db, serde_json::from_str(&text).unwrap_or_default()).await?;
                }
            }
            Ok(changed)
        }
        RecentSpec::PathList { file, pointer } => {
            let Some(file) = expand(file) else {
                return Ok(0);
            };
            let Ok(text) = tokio::fs::read_to_string(&file).await else {
                return Ok(0);
            };
            import(db, key, parse_path_list(&text, pointer, modified_ms(&file))).await
        }
    }
}

/// Imports the recent projects of every product that declares them. A bad or missing file is
/// skipped; one product failing does not stop the others.
pub async fn import_all(db: &SqlitePool) -> AppResult<usize> {
    let mut changed = 0;
    for d in products() {
        let Some(spec) = d.recent_projects() else {
            continue;
        };
        match import_product(db, &d.key, spec).await {
            Ok(n) => changed += n,
            Err(e) => tracing::warn!(product = %d.key, error = %e, "recent projects import failed"),
        }
    }
    Ok(changed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{application::dto::ProjectQuery, infrastructure::database::connect_memory};

    #[test]
    fn reads_wsl_projects_from_windows_and_trust_files() {
        let windows = r#"[{"projects":["wsl://Ubuntu/home/me/api"],"selected":0},{"projects":["D:\\x"]}]"#;
        assert_eq!(parse_window_groups(windows), vec!["wsl://Ubuntu/home/me/api".to_string(), r"D:\x".to_string()]);
        let trust = r#"{"trusted":["[{\"kind\":\"wsl\",\"distro\":\"Ubuntu\"},\"/home/me/app\"]","[{\"kind\":\"ssh\",\"host\":\"h\"},\"/srv\"]"],"restricted":[]}"#;
        assert_eq!(
            parse_remote_trust(trust),
            vec!["wsl://Ubuntu/home/me/app".to_string()],
            "an SSH entry without its config id is skipped"
        );
        let trust = r#"{"trusted":["[{\"kind\":\"ssh\",\"config\":\"box\"},\"/srv/app\"]","[{\"kind\":\"devContainer\",\"folder\":\"/w\",\"config\":\"\"},\"/workspaces/w\"]"]}"#;
        assert_eq!(parse_remote_trust(trust), vec!["ssh://box/srv/app".to_string(), "devcontainer://%2Fw/workspaces/w".to_string()]);
        assert!(parse_window_groups("not json").is_empty());
    }

    #[tokio::test]
    async fn imports_existing_dirs_and_respects_removals() {
        let db = connect_memory().await.unwrap();
        let dir = tempfile::tempdir().unwrap();
        let a = dir.path().join("alpha");
        std::fs::create_dir_all(&a).unwrap();
        std::fs::write(a.join("Cargo.toml"), "").unwrap();
        let json = format!(
            r#"[{{"path":"{}","name":"alpha","openedAtMs":1796735894892.55,"branch":"main","missing":false}},
                {{"path":"C:/does/not/exist","name":"gone","openedAtMs":1,"branch":null,"missing":true}}]"#,
            a.display().to_string().replace('\\', "/")
        );
        assert_eq!(import(&db, "openidea", parse(&json)).await.unwrap(), 1);
        let page = projects::list(&db, &ProjectQuery::default()).await.unwrap();
        assert_eq!(page.total, 1);
        let p = &page.items[0];
        assert_eq!(p.technologies, vec!["Rust"]);
        assert!(p.last_opened_at.as_deref().unwrap().starts_with("2026-"));
        assert_eq!(p.last_product_key.as_deref(), Some("openidea"));

        // Same file again: nothing new.
        assert_eq!(import(&db, "openidea", parse(&json)).await.unwrap(), 0);

        // An older entry in another IDE does not take the project over; an undated one neither.
        let older = vec![RecentEntry { path: p.path.clone(), opened_at_ms: 1.0 }];
        assert_eq!(import(&db, "crabcraft", older).await.unwrap(), 0);
        let undated = vec![RecentEntry { path: p.path.clone(), opened_at_ms: 0.0 }];
        assert_eq!(import(&db, "crabcraft", undated).await.unwrap(), 0);
        // A newer one does.
        let newer = vec![RecentEntry { path: p.path.clone(), opened_at_ms: 1_900_000_000_000.0 }];
        assert_eq!(import(&db, "crabcraft", newer).await.unwrap(), 1);
        assert_eq!(projects::get(&db, &p.id).await.unwrap().last_product_key.as_deref(), Some("crabcraft"));

        // Removed by the user: stays removed until opened again later.
        remember_removed(&db, &p.path).await.unwrap();
        projects::remove(&db, &p.id).await.unwrap();
        assert_eq!(import(&db, "openidea", parse(&json)).await.unwrap(), 0);
        assert_eq!(projects::list(&db, &ProjectQuery::default()).await.unwrap().total, 0);

        let later = json.replace("1796735894892.55", &format!("{}", chrono::Utc::now().timestamp_millis() + 60_000));
        assert_eq!(import(&db, "openidea", parse(&later)).await.unwrap(), 1);
    }

    #[tokio::test]
    async fn imports_groups_once() {
        let db = connect_memory().await.unwrap();
        let dir = tempfile::tempdir().unwrap();
        let a = dunce::canonicalize(dir.path()).unwrap();
        let entry = RecentEntry { path: a.display().to_string(), opened_at_ms: 1.0 };
        import(&db, "openidea", vec![entry]).await.unwrap();
        let groups = || vec![RecentGroup { name: "Clients".into(), paths: vec![a.display().to_string(), "ssh://h/x".into()] }];
        assert_eq!(import_groups(&db, groups()).await.unwrap(), 1);
        assert_eq!(import_groups(&db, groups()).await.unwrap(), 0);
        assert_eq!(projects::groups(&db).await.unwrap()[0].project_count, 1);
    }

    #[test]
    fn path_list_format_reads_pointer_and_dates_only_newest() {
        let json = r#"{ "editor_font_size": 14, "recent_workspaces": ["C:/a/Shop.sln", "C:/b"] }"#;
        let e = parse_path_list(json, "/recent_workspaces", 42.0);
        assert_eq!(e.len(), 2);
        assert_eq!((e[0].path.as_str(), e[0].opened_at_ms), ("C:/a/Shop.sln", 42.0));
        assert_eq!(e[1].opened_at_ms, 0.0);
        assert!(parse_path_list(json, "/missing", 1.0).is_empty());
    }

    #[tokio::test]
    async fn solution_file_resolves_to_its_folder() {
        let db = connect_memory().await.unwrap();
        let dir = tempfile::tempdir().unwrap();
        let sln = dir.path().join("Shop.sln");
        std::fs::write(&sln, "").unwrap();
        let entries = vec![RecentEntry { path: sln.display().to_string(), opened_at_ms: 0.0 }];
        assert_eq!(import(&db, "dotcraft", entries).await.unwrap(), 1);
        let p = &projects::list(&db, &ProjectQuery::default()).await.unwrap().items[0];
        assert_eq!(p.technologies, vec![".NET"]);
        assert!(p.last_opened_at.is_none(), "no timestamp invented");
    }

    #[test]
    fn bad_json_is_ignored() {
        assert!(parse("not json").is_empty());
    }
}
