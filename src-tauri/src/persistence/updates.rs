//! Last known update status per installation (one row each). `payload` holds the full DTO as JSON
//! so release notes survive restarts without re-fetching.

use sqlx::SqlitePool;

use crate::{application::dto::UpdateStatusDto, error::AppResult, shared::time::new_id};

pub async fn list(db: &SqlitePool) -> AppResult<Vec<UpdateStatusDto>> {
    let rows: Vec<(Option<String>,)> = sqlx::query_as(
        "SELECT u.payload FROM updates u JOIN product_installations i ON i.id = u.installation_id ORDER BY u.checked_at DESC",
    )
    .fetch_all(db)
    .await?;
    Ok(rows.into_iter().filter_map(|(s,)| s.and_then(|s| serde_json::from_str(&s).ok())).collect())
}

/// Stores the latest status for an installation, replacing the previous one.
pub async fn save(db: &SqlitePool, product_id: &str, s: &UpdateStatusDto) -> AppResult<()> {
    let mut tx = db.begin().await?;
    sqlx::query("DELETE FROM updates WHERE installation_id = ?").bind(&s.installation_id).execute(&mut *tx).await?;
    sqlx::query(
        "INSERT INTO updates (id, product_id, installation_id, installed_version, available_version, release_channel, \
         release_url, checked_at, status, payload) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(new_id())
    .bind(product_id)
    .bind(&s.installation_id)
    .bind(&s.installed_version)
    .bind(&s.available_version)
    .bind(&s.channel)
    .bind(&s.release_url)
    .bind(&s.checked_at)
    .bind(&s.status)
    .bind(serde_json::to_string(s)?)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(())
}
