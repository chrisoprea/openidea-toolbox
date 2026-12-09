//! Settings stored as one JSON document under a single key; missing fields fall back to defaults.

use sqlx::SqlitePool;

use crate::{application::dto::SettingsDto, error::AppResult, shared::time::now};

const KEY: &str = "app";

pub async fn get(db: &SqlitePool) -> AppResult<SettingsDto> {
    let row: Option<(String,)> = sqlx::query_as("SELECT value FROM settings WHERE key = ?").bind(KEY).fetch_optional(db).await?;
    Ok(row.and_then(|(v,)| serde_json::from_str(&v).ok()).unwrap_or_default())
}

pub async fn save(db: &SqlitePool, settings: &SettingsDto) -> AppResult<()> {
    sqlx::query(
        "INSERT INTO settings (key, value, updated_at) VALUES (?, ?, ?) \
         ON CONFLICT(key) DO UPDATE SET value = excluded.value, updated_at = excluded.updated_at",
    )
    .bind(KEY)
    .bind(serde_json::to_string(settings)?)
    .bind(now())
    .execute(db)
    .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::infrastructure::database::connect_memory;

    #[tokio::test]
    async fn defaults_then_roundtrip() {
        let db = connect_memory().await.unwrap();
        let mut s = get(&db).await.unwrap();
        assert_eq!(s, SettingsDto::default());
        s.updates.channel = "nightly".into();
        save(&db, &s).await.unwrap();
        assert_eq!(get(&db).await.unwrap().updates.channel, "nightly");
    }
}
