//! Projects, technologies, tags and groups.

use std::path::Path;

use sqlx::{AssertSqlSafe, QueryBuilder, Sqlite, SqliteConnection, SqlitePool};

use crate::{
    application::dto::{GroupDto, Page, ProjectDto, ProjectQuery, ProjectSort, ProjectUpdate},
    error::{AppError, AppResult},
    infrastructure::filesystem::git::GitInfo,
    shared::time::{new_id, now},
};

const SEP: char = '\u{1f}';

const SELECT: &str = "SELECT p.id, p.name, p.canonical_path, p.project_type, p.description, p.is_favorite, p.is_pinned, \
    p.git_remote_url, p.git_branch, p.missing_at, p.last_opened_at, p.last_product_key, p.created_at, \
    (SELECT group_concat(technology, char(31)) FROM project_technologies WHERE project_id = p.id) AS techs, \
    (SELECT group_concat(t.name, char(31)) FROM project_tag_assignments a JOIN project_tags t ON t.id = a.tag_id \
        WHERE a.project_id = p.id) AS tag_names, \
    (SELECT group_concat(group_id, char(31)) FROM project_group_assignments WHERE project_id = p.id) AS group_ids \
    FROM projects p";

#[derive(sqlx::FromRow)]
struct ProjectRow {
    id: String,
    name: String,
    canonical_path: String,
    project_type: Option<String>,
    description: Option<String>,
    is_favorite: bool,
    is_pinned: bool,
    git_remote_url: Option<String>,
    git_branch: Option<String>,
    missing_at: Option<String>,
    last_opened_at: Option<String>,
    last_product_key: Option<String>,
    created_at: String,
    techs: Option<String>,
    tag_names: Option<String>,
    group_ids: Option<String>,
}

fn split(s: Option<String>) -> Vec<String> {
    s.map(|s| s.split(SEP).map(str::to_string).collect()).unwrap_or_default()
}

/// Display order of technologies, matching the detector priority.
fn tech_rank(t: &str) -> usize {
    const ORDER: &[&str] = &["Laravel", "Rust", ".NET", "Go", "Python", "Maven", "Gradle", "CMake", "Node.js", "PHP", "Composer", "Git"];
    ORDER.iter().position(|x| *x == t).unwrap_or(ORDER.len())
}

impl From<ProjectRow> for ProjectDto {
    fn from(r: ProjectRow) -> Self {
        let mut technologies = split(r.techs);
        technologies.sort_by_key(|t| tech_rank(t));
        let mut tags = split(r.tag_names);
        tags.sort_by_key(|t| t.to_lowercase());
        Self {
            id: r.id,
            name: r.name,
            wsl_distro: crate::shared::wsl::distro(&r.canonical_path),
            remote: crate::shared::remote::parse(&r.canonical_path).map(|x| crate::application::dto::RemoteDto {
                kind: x.kind,
                authority: x.authority,
                path: x.path,
            }),
            path: r.canonical_path,
            project_type: r.project_type,
            description: r.description,
            technologies,
            tags,
            group_ids: split(r.group_ids),
            is_favorite: r.is_favorite,
            is_pinned: r.is_pinned,
            git_remote_url: r.git_remote_url,
            git_branch: r.git_branch,
            missing: r.missing_at.is_some(),
            last_opened_at: r.last_opened_at,
            last_product_key: r.last_product_key,
            created_at: r.created_at,
        }
    }
}

fn push_filters(qb: &mut QueryBuilder<Sqlite>, q: &ProjectQuery) {
    qb.push(" WHERE 1 = 1");
    if let Some(search) = q.search.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        let pattern = format!("%{}%", search.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_"));
        qb.push(" AND (p.name LIKE ")
            .push_bind(pattern.clone())
            .push(" ESCAPE '\\' OR p.canonical_path LIKE ")
            .push_bind(pattern)
            .push(" ESCAPE '\\')");
    }
    if let Some(t) = q.technology.as_deref().filter(|s| !s.is_empty()) {
        qb.push(" AND EXISTS (SELECT 1 FROM project_technologies x WHERE x.project_id = p.id AND x.technology = ").push_bind(t).push(")");
    }
    if let Some(g) = q.group_id.as_deref().filter(|s| !s.is_empty()) {
        qb.push(" AND EXISTS (SELECT 1 FROM project_group_assignments x WHERE x.project_id = p.id AND x.group_id = ")
            .push_bind(g)
            .push(")");
    }
    if let Some(tag) = q.tag.as_deref().filter(|s| !s.is_empty()) {
        qb.push(
            " AND EXISTS (SELECT 1 FROM project_tag_assignments x JOIN project_tags t ON t.id = x.tag_id \
             WHERE x.project_id = p.id AND t.name = ",
        )
        .push_bind(tag)
        .push(")");
    }
    if q.favorites_only {
        qb.push(" AND p.is_favorite = 1");
    }
}

pub async fn list(db: &SqlitePool, q: &ProjectQuery) -> AppResult<Page<ProjectDto>> {
    let limit = q.limit.unwrap_or(200).clamp(1, 1000);
    let offset: i64 = q.cursor.as_deref().and_then(|c| c.parse().ok()).unwrap_or(0).max(0);

    let mut count = QueryBuilder::new("SELECT COUNT(*) FROM projects p");
    push_filters(&mut count, q);
    let (total,): (i64,) = count.build_query_as().fetch_one(db).await?;

    let mut qb = QueryBuilder::new(SELECT);
    push_filters(&mut qb, q);
    qb.push(" ORDER BY p.is_pinned DESC, ");
    qb.push(match q.sort {
        ProjectSort::Name => "p.name COLLATE NOCASE",
        ProjectSort::LastOpened => "p.last_opened_at IS NULL, p.last_opened_at DESC, p.name COLLATE NOCASE",
        ProjectSort::DateAdded => "p.created_at DESC",
    });
    qb.push(" LIMIT ").push_bind(limit).push(" OFFSET ").push_bind(offset);
    let rows: Vec<ProjectRow> = qb.build_query_as().fetch_all(db).await?;
    let items: Vec<ProjectDto> = rows.into_iter().map(Into::into).collect();
    let next = offset + items.len() as i64;
    Ok(Page { items, total, next_cursor: (next < total).then(|| next.to_string()) })
}

pub async fn get(db: &SqlitePool, id: &str) -> AppResult<ProjectDto> {
    let row: Option<ProjectRow> = sqlx::query_as(AssertSqlSafe(format!("{SELECT} WHERE p.id = ?"))).bind(id).fetch_optional(db).await?;
    row.map(Into::into).ok_or_else(|| AppError::not_found("Project not found"))
}

/// Project identity is the path: case-insensitive where the filesystem usually is (Windows,
/// macOS), exact on Linux.
const FIND_BY_PATH: &str = if cfg!(any(windows, target_os = "macos")) {
    "SELECT id FROM projects WHERE canonical_path = ? COLLATE NOCASE"
} else {
    "SELECT id FROM projects WHERE canonical_path = ?"
};

pub async fn find_by_path(db: &SqlitePool, path: &str) -> AppResult<Option<String>> {
    let row: Option<(String,)> = sqlx::query_as(FIND_BY_PATH).bind(path).fetch_optional(db).await?;
    Ok(row.map(|r| r.0))
}

/// Paths of all projects, for missing-directory checks.
pub async fn all_paths(db: &SqlitePool) -> AppResult<Vec<(String, String, bool)>> {
    let rows: Vec<(String, String, Option<String>)> =
        sqlx::query_as("SELECT id, canonical_path, missing_at FROM projects").fetch_all(db).await?;
    Ok(rows.into_iter().map(|(id, p, m)| (id, p, m.is_some())).collect())
}

pub async fn set_missing(db: &SqlitePool, id: &str, missing: bool) -> AppResult<()> {
    sqlx::query("UPDATE projects SET missing_at = CASE WHEN ? THEN COALESCE(missing_at, ?) ELSE NULL END WHERE id = ?")
        .bind(missing)
        .bind(now())
        .bind(id)
        .execute(db)
        .await?;
    Ok(())
}

/// Stores Git data read from disk; returns whether anything changed.
pub async fn set_git(db: &SqlitePool, id: &str, git: &GitInfo) -> AppResult<bool> {
    let r = sqlx::query(
        "UPDATE projects SET git_branch = ?1, git_remote_url = ?2, updated_at = ?3          WHERE id = ?4 AND (git_branch IS NOT ?1 OR git_remote_url IS NOT ?2)",
    )
    .bind(&git.branch)
    .bind(&git.remote_url)
    .bind(now())
    .bind(id)
    .execute(db)
    .await?;
    Ok(r.rows_affected() > 0)
}

/// Detected attributes of a project directory.
pub struct Detected<'a> {
    pub path: &'a Path,
    pub technologies: &'a [&'static str],
    pub project_type: Option<String>,
    pub git: Option<GitInfo>,
}

pub enum Upsert {
    Added(String),
    Updated(String),
}

/// Inserts a new project or refreshes detection data of an existing one (keyed by canonical path).
pub async fn upsert_detected(conn: &mut SqliteConnection, d: &Detected<'_>) -> AppResult<Upsert> {
    let path = d.path.to_string_lossy().to_string();
    let ts = now();
    let git = d.git.clone().unwrap_or_default();
    let existing: Option<(String,)> = sqlx::query_as(FIND_BY_PATH).bind(&path).fetch_optional(&mut *conn).await?;
    let result = match existing {
        Some((id,)) => {
            sqlx::query(
                "UPDATE projects SET project_type = ?, git_remote_url = ?, git_branch = ?, missing_at = NULL, updated_at = ? WHERE id = ?",
            )
            .bind(&d.project_type)
            .bind(&git.remote_url)
            .bind(&git.branch)
            .bind(&ts)
            .bind(&id)
            .execute(&mut *conn)
            .await?;
            Upsert::Updated(id)
        }
        None => {
            let id = new_id();
            let name = d.path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| path.clone());
            sqlx::query(
                "INSERT INTO projects (id, name, canonical_path, project_type, git_remote_url, git_branch, created_at, updated_at) \
                 VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
            )
            .bind(&id)
            .bind(name)
            .bind(&path)
            .bind(&d.project_type)
            .bind(&git.remote_url)
            .bind(&git.branch)
            .bind(&ts)
            .bind(&ts)
            .execute(&mut *conn)
            .await?;
            Upsert::Added(id)
        }
    };
    let id = match &result {
        Upsert::Added(id) | Upsert::Updated(id) => id,
    };
    sqlx::query("DELETE FROM project_technologies WHERE project_id = ?").bind(id).execute(&mut *conn).await?;
    for t in d.technologies {
        sqlx::query("INSERT INTO project_technologies (id, project_id, technology, detected_at) VALUES (?, ?, ?, ?)")
            .bind(new_id())
            .bind(id)
            .bind(*t)
            .bind(&ts)
            .execute(&mut *conn)
            .await?;
    }
    Ok(result)
}

pub async fn update(db: &SqlitePool, req: &ProjectUpdate) -> AppResult<()> {
    let mut tx = db.begin().await?;
    let exists: Option<(String,)> = sqlx::query_as("SELECT id FROM projects WHERE id = ?").bind(&req.id).fetch_optional(&mut *tx).await?;
    if exists.is_none() {
        return Err(AppError::not_found("Project not found"));
    }
    let ts = now();
    if let Some(name) = &req.name {
        let name = name.trim();
        if name.is_empty() {
            return Err(AppError::validation("Name is required"));
        }
        sqlx::query("UPDATE projects SET name = ?, updated_at = ? WHERE id = ?")
            .bind(name)
            .bind(&ts)
            .bind(&req.id)
            .execute(&mut *tx)
            .await?;
    }
    if let Some(description) = &req.description {
        let d = description.as_deref().map(str::trim).filter(|s| !s.is_empty());
        sqlx::query("UPDATE projects SET description = ?, updated_at = ? WHERE id = ?")
            .bind(d)
            .bind(&ts)
            .bind(&req.id)
            .execute(&mut *tx)
            .await?;
    }
    if let Some(tags) = &req.tags {
        sqlx::query("DELETE FROM project_tag_assignments WHERE project_id = ?").bind(&req.id).execute(&mut *tx).await?;
        let mut seen = std::collections::HashSet::new();
        for tag in tags.iter().map(|t| t.trim()).filter(|t| !t.is_empty()) {
            if !seen.insert(tag.to_lowercase()) {
                continue;
            }
            sqlx::query("INSERT INTO project_tags (id, name) VALUES (?, ?) ON CONFLICT(name) DO NOTHING")
                .bind(new_id())
                .bind(tag)
                .execute(&mut *tx)
                .await?;
            sqlx::query("INSERT INTO project_tag_assignments (project_id, tag_id) SELECT ?, id FROM project_tags WHERE name = ?")
                .bind(&req.id)
                .bind(tag)
                .execute(&mut *tx)
                .await?;
        }
        sqlx::query("DELETE FROM project_tags WHERE id NOT IN (SELECT tag_id FROM project_tag_assignments)").execute(&mut *tx).await?;
    }
    if let Some(groups) = &req.group_ids {
        sqlx::query("DELETE FROM project_group_assignments WHERE project_id = ?").bind(&req.id).execute(&mut *tx).await?;
        for g in groups {
            sqlx::query("INSERT OR IGNORE INTO project_group_assignments (project_id, group_id) VALUES (?, ?)")
                .bind(&req.id)
                .bind(g)
                .execute(&mut *tx)
                .await
                .map_err(|_| AppError::validation("Unknown group"))?;
        }
    }
    tx.commit().await?;
    Ok(())
}

pub async fn remove(db: &SqlitePool, id: &str) -> AppResult<()> {
    let r = sqlx::query("DELETE FROM projects WHERE id = ?").bind(id).execute(db).await?;
    if r.rows_affected() == 0 {
        return Err(AppError::not_found("Project not found"));
    }
    Ok(())
}

pub enum Flag {
    Favorite,
    Pinned,
}

pub async fn set_flag(db: &SqlitePool, id: &str, flag: Flag, value: bool) -> AppResult<()> {
    let sql = match flag {
        Flag::Favorite => "UPDATE projects SET is_favorite = ?, updated_at = ? WHERE id = ?",
        Flag::Pinned => "UPDATE projects SET is_pinned = ?, updated_at = ? WHERE id = ?",
    };
    let r = sqlx::query(sql).bind(value).bind(now()).bind(id).execute(db).await?;
    if r.rows_affected() == 0 {
        return Err(AppError::not_found("Project not found"));
    }
    Ok(())
}

pub async fn touch_opened(db: &SqlitePool, id: &str, product_key: &str) -> AppResult<()> {
    sqlx::query("UPDATE projects SET last_opened_at = ?, last_product_key = ? WHERE id = ?")
        .bind(now())
        .bind(product_key)
        .bind(id)
        .execute(db)
        .await?;
    Ok(())
}

pub async fn technologies(db: &SqlitePool) -> AppResult<Vec<String>> {
    let rows: Vec<(String,)> =
        sqlx::query_as("SELECT DISTINCT technology FROM project_technologies ORDER BY technology COLLATE NOCASE").fetch_all(db).await?;
    Ok(rows.into_iter().map(|r| r.0).collect())
}

// ---------- Tags ----------

pub async fn tags(db: &SqlitePool) -> AppResult<Vec<String>> {
    let rows: Vec<(String,)> = sqlx::query_as(
        "SELECT DISTINCT t.name FROM project_tags t JOIN project_tag_assignments a ON a.tag_id = t.id ORDER BY t.name COLLATE NOCASE",
    )
    .fetch_all(db)
    .await?;
    Ok(rows.into_iter().map(|r| r.0).collect())
}

// ---------- Groups ----------

#[derive(sqlx::FromRow)]
struct GroupRow {
    id: String,
    name: String,
    sort_order: i64,
    project_count: i64,
}

const GROUP_SELECT: &str = "SELECT g.id, g.name, g.sort_order, \
    (SELECT COUNT(*) FROM project_group_assignments a WHERE a.group_id = g.id) AS project_count FROM project_groups g";

impl From<GroupRow> for GroupDto {
    fn from(r: GroupRow) -> Self {
        Self { id: r.id, name: r.name, sort_order: r.sort_order, project_count: r.project_count }
    }
}

pub async fn groups(db: &SqlitePool) -> AppResult<Vec<GroupDto>> {
    let rows: Vec<GroupRow> =
        sqlx::query_as(AssertSqlSafe(format!("{GROUP_SELECT} ORDER BY g.sort_order, g.name COLLATE NOCASE"))).fetch_all(db).await?;
    Ok(rows.into_iter().map(Into::into).collect())
}

async fn group(db: &SqlitePool, id: &str) -> AppResult<GroupDto> {
    let row: Option<GroupRow> = sqlx::query_as(AssertSqlSafe(format!("{GROUP_SELECT} WHERE g.id = ?"))).bind(id).fetch_optional(db).await?;
    row.map(Into::into).ok_or_else(|| AppError::not_found("Group not found"))
}

async fn ensure_group_name_free(db: &SqlitePool, name: &str, except: Option<&str>) -> AppResult<()> {
    let row: Option<(String,)> =
        sqlx::query_as("SELECT id FROM project_groups WHERE name = ? COLLATE NOCASE").bind(name).fetch_optional(db).await?;
    match row {
        Some((id,)) if Some(id.as_str()) != except => Err(AppError::validation("Group already exists")),
        _ => Ok(()),
    }
}

pub async fn create_group(db: &SqlitePool, name: &str) -> AppResult<GroupDto> {
    let name = name.trim();
    if name.is_empty() {
        return Err(AppError::validation("Name is required"));
    }
    ensure_group_name_free(db, name, None).await?;
    let id = new_id();
    sqlx::query(
        "INSERT INTO project_groups (id, name, sort_order, created_at) \
         VALUES (?, ?, (SELECT COALESCE(MAX(sort_order) + 1, 0) FROM project_groups), ?)",
    )
    .bind(&id)
    .bind(name)
    .bind(now())
    .execute(db)
    .await?;
    group(db, &id).await
}

pub async fn rename_group(db: &SqlitePool, id: &str, name: &str) -> AppResult<GroupDto> {
    let name = name.trim();
    if name.is_empty() {
        return Err(AppError::validation("Name is required"));
    }
    ensure_group_name_free(db, name, Some(id)).await?;
    let r = sqlx::query("UPDATE project_groups SET name = ? WHERE id = ?").bind(name).bind(id).execute(db).await?;
    if r.rows_affected() == 0 {
        return Err(AppError::not_found("Group not found"));
    }
    group(db, id).await
}

pub async fn delete_group(db: &SqlitePool, id: &str) -> AppResult<()> {
    sqlx::query("DELETE FROM project_groups WHERE id = ?").bind(id).execute(db).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::infrastructure::database::connect_memory;

    async fn insert(db: &SqlitePool, path: &str, techs: &[&'static str]) -> String {
        let mut conn = db.acquire().await.unwrap();
        let d = Detected { path: Path::new(path), technologies: techs, project_type: None, git: None };
        match upsert_detected(&mut conn, &d).await.unwrap() {
            Upsert::Added(id) | Upsert::Updated(id) => id,
        }
    }

    /// An absolute path in the platform's spelling (`D:\w\x`, `/w/x`).
    fn abs(rel: &str) -> String {
        if cfg!(windows) {
            format!("D:\\{}", rel.replace('/', "\\"))
        } else {
            format!("/{rel}")
        }
    }

    #[tokio::test]
    async fn upsert_is_keyed_by_path_case_insensitively() {
        let db = connect_memory().await.unwrap();
        let a = insert(&db, &abs("Work/api"), &["Rust", "Git"]).await;
        let b = insert(&db, &abs("work/API"), &["Go"]).await;
        if cfg!(target_os = "linux") {
            assert_ne!(a, b, "Linux paths are case-sensitive");
            return;
        }
        assert_eq!(a, b);
        let p = get(&db, &a).await.unwrap();
        assert_eq!(p.technologies, vec!["Go"]);
        assert_eq!(p.name, "api");
    }

    #[tokio::test]
    async fn list_filters_sorts_and_paginates() {
        let db = connect_memory().await.unwrap();
        let a = insert(&db, &abs("w/beta"), &["Rust"]).await;
        insert(&db, &abs("w/alpha"), &["Node.js"]).await;
        insert(&db, &abs("w/gamma_x"), &["Rust"]).await;
        set_flag(&db, &a, Flag::Pinned, true).await.unwrap();

        let all = list(&db, &ProjectQuery::default()).await.unwrap();
        let names: Vec<_> = all.items.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, vec!["beta", "alpha", "gamma_x"], "pinned first, then by name");

        let rust = list(&db, &ProjectQuery { technology: Some("Rust".into()), ..Default::default() }).await.unwrap();
        assert_eq!(rust.total, 2);

        // `_` must be matched literally, not as a wildcard.
        let lit = list(&db, &ProjectQuery { search: Some("a_x".into()), ..Default::default() }).await.unwrap();
        assert_eq!(lit.total, 1);

        let page = list(&db, &ProjectQuery { limit: Some(2), ..Default::default() }).await.unwrap();
        assert_eq!(page.items.len(), 2);
        assert_eq!(page.next_cursor.as_deref(), Some("2"));
    }

    #[tokio::test]
    async fn update_tags_and_groups() {
        let db = connect_memory().await.unwrap();
        let id = insert(&db, r"D:\w\p", &[]).await;
        let g = create_group(&db, "Clients").await.unwrap();
        assert!(create_group(&db, "clients").await.is_err());
        let req = ProjectUpdate {
            id: id.clone(),
            name: Some(" Renamed ".into()),
            description: Some(None),
            tags: Some(vec!["b".into(), "a".into(), "A".into(), " ".into()]),
            group_ids: Some(vec![g.id.clone()]),
        };
        update(&db, &req).await.unwrap();
        let p = get(&db, &id).await.unwrap();
        assert_eq!(p.name, "Renamed");
        assert_eq!(p.tags, vec!["a", "b"]);
        assert_eq!(p.group_ids, vec![g.id.clone()]);
        assert_eq!(groups(&db).await.unwrap()[0].project_count, 1);
        assert_eq!(tags(&db).await.unwrap(), vec!["a", "b"]);

        remove(&db, &id).await.unwrap();
        assert!(get(&db, &id).await.is_err());
        assert_eq!(groups(&db).await.unwrap()[0].project_count, 0);
    }
}
