//! Products (synced from the integration registry) and their installations.

use sqlx::{AssertSqlSafe, SqlitePool};

use crate::{
    application::dto::InstallationDto,
    error::{AppError, AppResult},
    shared::time::{new_id, now},
};

/// Inserts or refreshes a product row and its capability set. Returns the product id.
pub async fn sync_product(db: &SqlitePool, key: &str, display_name: &str, description: &str, capabilities: &[&str]) -> AppResult<String> {
    let mut tx = db.begin().await?;
    let ts = now();
    sqlx::query(
        "INSERT INTO products (id, product_key, display_name, description, created_at, updated_at) VALUES (?, ?, ?, ?, ?, ?) \
         ON CONFLICT(product_key) DO UPDATE SET display_name = excluded.display_name, description = excluded.description, \
         updated_at = excluded.updated_at",
    )
    .bind(new_id())
    .bind(key)
    .bind(display_name)
    .bind(description)
    .bind(&ts)
    .bind(&ts)
    .execute(&mut *tx)
    .await?;
    let (id,): (String,) = sqlx::query_as("SELECT id FROM products WHERE product_key = ?").bind(key).fetch_one(&mut *tx).await?;
    sqlx::query("DELETE FROM product_capabilities WHERE product_id = ?").bind(&id).execute(&mut *tx).await?;
    for c in capabilities {
        sqlx::query("INSERT INTO product_capabilities (id, product_id, capability_key) VALUES (?, ?, ?)")
            .bind(new_id())
            .bind(&id)
            .bind(c)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    Ok(id)
}

pub async fn product_id(db: &SqlitePool, key: &str) -> AppResult<String> {
    let row: Option<(String,)> = sqlx::query_as("SELECT id FROM products WHERE product_key = ?").bind(key).fetch_optional(db).await?;
    row.map(|r| r.0).ok_or_else(|| AppError::not_found("Unknown product"))
}

// ---------- Installations ----------

const SELECT: &str = "SELECT i.id, p.product_key, i.display_name, i.executable_path, i.installation_path, i.version, \
    i.architecture, i.channel, i.launch_args, i.is_default, i.status, i.detected_at \
    FROM product_installations i JOIN products p ON p.id = i.product_id";

#[derive(sqlx::FromRow)]
struct Row {
    id: String,
    product_key: String,
    display_name: String,
    executable_path: String,
    installation_path: String,
    version: Option<String>,
    architecture: Option<String>,
    channel: Option<String>,
    launch_args: String,
    is_default: bool,
    status: String,
    detected_at: Option<String>,
}

impl From<Row> for InstallationDto {
    fn from(r: Row) -> Self {
        Self {
            id: r.id,
            product_key: r.product_key,
            display_name: r.display_name,
            executable_path: r.executable_path,
            installation_path: r.installation_path,
            version: r.version,
            architecture: r.architecture,
            channel: r.channel,
            launch_args: serde_json::from_str(&r.launch_args).unwrap_or_default(),
            is_default: r.is_default,
            status: r.status,
            detected_at: r.detected_at,
        }
    }
}

pub async fn list(db: &SqlitePool, product_key: Option<&str>) -> AppResult<Vec<InstallationDto>> {
    let rows: Vec<Row> = sqlx::query_as(AssertSqlSafe(format!(
        "{SELECT} WHERE (?1 IS NULL OR p.product_key = ?1) ORDER BY i.sort_order IS NULL, i.sort_order, p.product_key, i.is_default DESC, i.display_name"
    )))
    .bind(product_key)
    .fetch_all(db)
    .await?;
    Ok(rows.into_iter().map(Into::into).collect())
}

/// Stores the user's order of installations; ids not listed keep their default place after these.
pub async fn reorder(db: &SqlitePool, ids: &[String]) -> AppResult<()> {
    let mut tx = db.begin().await?;
    sqlx::query("UPDATE product_installations SET sort_order = NULL").execute(&mut *tx).await?;
    for (i, id) in ids.iter().enumerate() {
        sqlx::query("UPDATE product_installations SET sort_order = ? WHERE id = ?").bind(i as i64).bind(id).execute(&mut *tx).await?;
    }
    tx.commit().await?;
    Ok(())
}

pub async fn get(db: &SqlitePool, id: &str) -> AppResult<InstallationDto> {
    let row: Option<Row> = sqlx::query_as(AssertSqlSafe(format!("{SELECT} WHERE i.id = ?"))).bind(id).fetch_optional(db).await?;
    row.map(Into::into).ok_or_else(|| AppError::not_found("Installation not found"))
}

pub async fn default_for(db: &SqlitePool, product_key: &str) -> AppResult<Option<InstallationDto>> {
    let row: Option<Row> = sqlx::query_as(AssertSqlSafe(format!(
        "{SELECT} WHERE p.product_key = ? AND i.status != 'missing' ORDER BY i.is_default DESC, i.created_at LIMIT 1"
    )))
    .bind(product_key)
    .fetch_optional(db)
    .await?;
    Ok(row.map(Into::into))
}

pub async fn find_by_executable(db: &SqlitePool, exe: &str) -> AppResult<Option<InstallationDto>> {
    let row: Option<Row> =
        sqlx::query_as(AssertSqlSafe(format!("{SELECT} WHERE i.executable_path = ? COLLATE {}", super::path_collation())))
            .bind(exe)
            .fetch_optional(db)
            .await?;
    Ok(row.map(Into::into))
}

pub struct NewInstallation<'a> {
    pub product_key: &'a str,
    pub display_name: &'a str,
    pub executable_path: &'a str,
    pub installation_path: &'a str,
    pub version: Option<&'a str>,
    pub architecture: Option<&'a str>,
    pub channel: Option<&'a str>,
    /// `detected` (by discovery) or `registered` (added by the user).
    pub status: &'a str,
}

/// Inserts an installation or refreshes version/status of a known one (keyed by executable path).
/// User-edited fields (name, launch args, default) are preserved. Returns `(installation, is_new)`.
pub async fn upsert(db: &SqlitePool, n: &NewInstallation<'_>) -> AppResult<(InstallationDto, bool)> {
    let product_id = product_id(db, n.product_key).await?;
    let ts = now();
    let existing = find_by_executable(db, n.executable_path).await?;
    let is_new = existing.is_none();
    match existing {
        Some(e) => {
            // A user-registered installation keeps its status, otherwise it becomes `detected` again.
            sqlx::query(
                "UPDATE product_installations SET version = COALESCE(?, version), architecture = COALESCE(?, architecture), \
                 channel = COALESCE(?, channel), status = CASE WHEN status = 'registered' THEN status ELSE ? END, \
                 detected_at = ?, updated_at = ? WHERE id = ?",
            )
            .bind(n.version)
            .bind(n.architecture)
            .bind(n.channel)
            .bind(n.status)
            .bind(&ts)
            .bind(&ts)
            .bind(&e.id)
            .execute(db)
            .await?;
        }
        None => {
            sqlx::query(
                "INSERT INTO product_installations (id, product_id, display_name, executable_path, installation_path, version, \
                 architecture, channel, status, detected_at, created_at, updated_at) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
            )
            .bind(new_id())
            .bind(&product_id)
            .bind(n.display_name)
            .bind(n.executable_path)
            .bind(n.installation_path)
            .bind(n.version)
            .bind(n.architecture)
            .bind(n.channel)
            .bind(n.status)
            .bind((n.status == "detected").then_some(&ts))
            .bind(&ts)
            .bind(&ts)
            .execute(db)
            .await?;
        }
    }
    ensure_default(db, &product_id).await?;
    let inst = find_by_executable(db, n.executable_path).await?.ok_or_else(|| AppError::not_found("Installation not found"))?;
    Ok((inst, is_new))
}

/// Guarantees exactly one default per product when at least one installation exists.
async fn ensure_default(db: &SqlitePool, product_id: &str) -> AppResult<()> {
    sqlx::query(
        "UPDATE product_installations SET is_default = 1 WHERE id = ( \
            SELECT id FROM product_installations WHERE product_id = ?1 AND status != 'missing' ORDER BY created_at LIMIT 1) \
         AND NOT EXISTS (SELECT 1 FROM product_installations WHERE product_id = ?1 AND is_default = 1)",
    )
    .bind(product_id)
    .execute(db)
    .await?;
    Ok(())
}

pub async fn set_default(db: &SqlitePool, id: &str) -> AppResult<InstallationDto> {
    let mut tx = db.begin().await?;
    let row: Option<(String,)> =
        sqlx::query_as("SELECT product_id FROM product_installations WHERE id = ?").bind(id).fetch_optional(&mut *tx).await?;
    let (product_id,) = row.ok_or_else(|| AppError::not_found("Installation not found"))?;
    sqlx::query("UPDATE product_installations SET is_default = 0 WHERE product_id = ?").bind(&product_id).execute(&mut *tx).await?;
    sqlx::query("UPDATE product_installations SET is_default = 1, updated_at = ? WHERE id = ?")
        .bind(now())
        .bind(id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    get(db, id).await
}

pub async fn rename(db: &SqlitePool, id: &str, name: &str) -> AppResult<InstallationDto> {
    let name = name.trim();
    if name.is_empty() {
        return Err(AppError::validation("Name is required"));
    }
    sqlx::query("UPDATE product_installations SET display_name = ?, updated_at = ? WHERE id = ?")
        .bind(name)
        .bind(now())
        .bind(id)
        .execute(db)
        .await?;
    get(db, id).await
}

pub async fn set_launch_args(db: &SqlitePool, id: &str, args: &[String]) -> AppResult<InstallationDto> {
    let args: Vec<&str> = args.iter().map(|a| a.trim()).filter(|a| !a.is_empty()).collect();
    sqlx::query("UPDATE product_installations SET launch_args = ?, updated_at = ? WHERE id = ?")
        .bind(serde_json::to_string(&args)?)
        .bind(now())
        .bind(id)
        .execute(db)
        .await?;
    get(db, id).await
}

pub async fn set_version(db: &SqlitePool, id: &str, version: &str) -> AppResult<()> {
    sqlx::query("UPDATE product_installations SET version = ?, updated_at = ? WHERE id = ?")
        .bind(version)
        .bind(now())
        .bind(id)
        .execute(db)
        .await?;
    Ok(())
}

/// Points an installation at its new program file, for updates that install under a new name
/// (AppImages carry the version in it). A row that detection added for that file in the meantime
/// is dropped, so the installation keeps its name, launch arguments and default flag.
pub async fn set_executable(db: &SqlitePool, id: &str, exe: &str) -> AppResult<()> {
    if let Some(other) = find_by_executable(db, exe).await?.filter(|o| o.id != id) {
        remove(db, &other.id).await?;
    }
    sqlx::query("UPDATE product_installations SET executable_path = ?, updated_at = ? WHERE id = ?")
        .bind(exe)
        .bind(now())
        .bind(id)
        .execute(db)
        .await?;
    Ok(())
}

pub async fn set_missing(db: &SqlitePool, id: &str) -> AppResult<()> {
    sqlx::query("UPDATE product_installations SET status = 'missing', is_default = 0, updated_at = ? WHERE id = ?")
        .bind(now())
        .bind(id)
        .execute(db)
        .await?;
    let (product_id,): (String,) =
        sqlx::query_as("SELECT product_id FROM product_installations WHERE id = ?").bind(id).fetch_one(db).await?;
    ensure_default(db, &product_id).await
}

/// Forgets an installation (never uninstalls it from disk).
pub async fn remove(db: &SqlitePool, id: &str) -> AppResult<()> {
    let row: Option<(String,)> =
        sqlx::query_as("SELECT product_id FROM product_installations WHERE id = ?").bind(id).fetch_optional(db).await?;
    let (product_id,) = row.ok_or_else(|| AppError::not_found("Installation not found"))?;
    sqlx::query("DELETE FROM product_installations WHERE id = ?").bind(id).execute(db).await?;
    ensure_default(db, &product_id).await
}

pub async fn counts(db: &SqlitePool) -> AppResult<Vec<(String, i64)>> {
    let rows: Vec<(String, i64)> = sqlx::query_as(
        "SELECT p.product_key, COUNT(i.id) FROM products p LEFT JOIN product_installations i ON i.product_id = p.id GROUP BY p.product_key",
    )
    .fetch_all(db)
    .await?;
    Ok(rows)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::infrastructure::database::connect_memory;

    fn new<'a>(exe: &'a str, status: &'a str) -> NewInstallation<'a> {
        NewInstallation {
            product_key: "openidea",
            display_name: "OpenIDEA",
            executable_path: exe,
            installation_path: r"C:\x",
            version: Some("0.1.0"),
            architecture: Some("x64"),
            channel: Some("stable"),
            status,
        }
    }

    #[tokio::test]
    async fn single_default_and_preserved_user_fields() {
        let db = connect_memory().await.unwrap();
        sync_product(&db, "openidea", "OpenIDEA", "IDE", &["launch"]).await.unwrap();
        let (a, new_a) = upsert(&db, &new(r"C:\a\openidea.exe", "detected")).await.unwrap();
        let (b, _) = upsert(&db, &new(r"C:\b\openidea.exe", "registered")).await.unwrap();
        assert!(new_a && a.is_default && !b.is_default);

        rename(&db, &a.id, "Main").await.unwrap();
        let (again, is_new) = upsert(&db, &new(r"C:\a\openidea.exe", "detected")).await.unwrap();
        assert!(!is_new);
        assert_eq!(again.display_name, "Main");

        set_default(&db, &b.id).await.unwrap();
        let all = list(&db, Some("openidea")).await.unwrap();
        assert_eq!(all.iter().filter(|i| i.is_default).count(), 1);

        remove(&db, &b.id).await.unwrap();
        assert!(get(&db, &a.id).await.unwrap().is_default, "default moves to remaining installation");
        assert!(set_launch_args(&db, &a.id, &["--x".into(), " ".into()]).await.unwrap().launch_args == vec!["--x"]);
    }

    #[tokio::test]
    async fn executables_differing_in_case_are_one_installation_only_where_case_is_ignored() {
        let db = connect_memory().await.unwrap();
        sync_product(&db, "openidea", "OpenIDEA", "IDE", &["launch"]).await.unwrap();
        let (a, _) = upsert(&db, &new("/opt/OpenIDEA/openidea", "detected")).await.unwrap();
        let (b, is_new) = upsert(&db, &new("/opt/openidea/openidea", "detected")).await.unwrap();
        let sensitive = crate::infrastructure::platform::paths_case_sensitive();
        assert_eq!((is_new, a.id != b.id), (sensitive, sensitive));
        assert_eq!(list(&db, Some("openidea")).await.unwrap().len(), if sensitive { 2 } else { 1 });
    }

    #[tokio::test]
    async fn renamed_program_file_keeps_the_installation() {
        let db = connect_memory().await.unwrap();
        sync_product(&db, "openidea", "OpenIDEA", "IDE", &["launch"]).await.unwrap();
        let (old, _) = upsert(&db, &new("/apps/OpenIDEA_0.1.57_amd64.AppImage", "detected")).await.unwrap();
        rename(&db, &old.id, "Main").await.unwrap();
        set_launch_args(&db, &old.id, &["--x".into()]).await.unwrap();
        // Detection ran before the update finished and recorded the new file on its own.
        let (dup, _) = upsert(&db, &new("/apps/OpenIDEA_0.1.58_amd64.AppImage", "detected")).await.unwrap();

        set_executable(&db, &old.id, "/apps/OpenIDEA_0.1.58_amd64.AppImage").await.unwrap();

        let all = list(&db, Some("openidea")).await.unwrap();
        assert_eq!(all.len(), 1, "the duplicate row is gone");
        let inst = &all[0];
        assert_eq!(inst.id, old.id);
        assert_eq!(inst.executable_path, "/apps/OpenIDEA_0.1.58_amd64.AppImage");
        assert_eq!((inst.display_name.as_str(), inst.launch_args.as_slice(), inst.is_default), ("Main", &["--x".to_string()][..], true));
        assert!(get(&db, &dup.id).await.is_err());
    }

    #[tokio::test]
    async fn user_order_is_kept_and_new_installations_go_last() {
        let db = connect_memory().await.unwrap();
        sync_product(&db, "openidea", "OpenIDEA", "IDE", &["launch"]).await.unwrap();
        let (a, _) = upsert(&db, &new("C:/a/openidea.exe", "detected")).await.unwrap();
        let (b, _) = upsert(&db, &new("C:/b/openidea.exe", "detected")).await.unwrap();
        reorder(&db, &[b.id.clone(), a.id.clone()]).await.unwrap();
        let (c, _) = upsert(&db, &new("C:/c/openidea.exe", "detected")).await.unwrap();
        let ids: Vec<_> = list(&db, None).await.unwrap().into_iter().map(|i| i.id).collect();
        assert_eq!(ids, vec![b.id, a.id, c.id]);
    }
}
