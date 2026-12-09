//! User-configured scan roots.

use sqlx::SqlitePool;

use crate::{
    application::dto::ScanRootDto,
    error::{AppError, AppResult},
    shared::time::{new_id, now},
};

#[derive(sqlx::FromRow)]
struct Row {
    id: String,
    path: String,
    enabled: bool,
}

impl From<Row> for ScanRootDto {
    fn from(r: Row) -> Self {
        Self { id: r.id, path: r.path, enabled: r.enabled }
    }
}

pub async fn list(db: &SqlitePool) -> AppResult<Vec<ScanRootDto>> {
    let rows: Vec<Row> = sqlx::query_as("SELECT id, path, enabled FROM scan_roots ORDER BY created_at").fetch_all(db).await?;
    Ok(rows.into_iter().map(Into::into).collect())
}

pub async fn add(db: &SqlitePool, path: &str) -> AppResult<ScanRootDto> {
    let exists: Option<(String,)> =
        sqlx::query_as("SELECT id FROM scan_roots WHERE path = ? COLLATE NOCASE").bind(path).fetch_optional(db).await?;
    if exists.is_some() {
        return Err(AppError::validation("Scan root already exists"));
    }
    let id = new_id();
    sqlx::query("INSERT INTO scan_roots (id, path, enabled, created_at) VALUES (?, ?, 1, ?)")
        .bind(&id)
        .bind(path)
        .bind(now())
        .execute(db)
        .await?;
    Ok(ScanRootDto { id, path: path.to_string(), enabled: true })
}

pub async fn remove(db: &SqlitePool, id: &str) -> AppResult<()> {
    sqlx::query("DELETE FROM scan_roots WHERE id = ?").bind(id).execute(db).await?;
    Ok(())
}

pub async fn set_enabled(db: &SqlitePool, id: &str, enabled: bool) -> AppResult<ScanRootDto> {
    sqlx::query("UPDATE scan_roots SET enabled = ? WHERE id = ?").bind(enabled).bind(id).execute(db).await?;
    let row: Option<Row> = sqlx::query_as("SELECT id, path, enabled FROM scan_roots WHERE id = ?").bind(id).fetch_optional(db).await?;
    row.map(Into::into).ok_or_else(|| AppError::not_found("Scan root not found"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::infrastructure::database::connect_memory;

    #[tokio::test]
    async fn add_rejects_duplicates_and_toggles() {
        let db = connect_memory().await.unwrap();
        let r = add(&db, r"D:\Work").await.unwrap();
        assert!(add(&db, r"d:\work").await.is_err());
        assert!(!set_enabled(&db, &r.id, false).await.unwrap().enabled);
        remove(&db, &r.id).await.unwrap();
        assert!(list(&db).await.unwrap().is_empty());
    }
}
