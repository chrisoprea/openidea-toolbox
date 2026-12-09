//! Native notifications, sent only when the user enabled them and the popup is not
//! on screen (an open popup already shows the result).

use std::collections::HashSet;

use sqlx::SqlitePool;
use tauri::{AppHandle, Manager};
use tauri_plugin_notification::NotificationExt;

use crate::{application::dto::UpdateStatusDto, persistence};

async fn wanted(app: &AppHandle, db: &SqlitePool) -> bool {
    let enabled = persistence::settings::get(db).await.map(|s| s.general.notifications).unwrap_or(false);
    let visible = app.get_webview_window("main").and_then(|w| w.is_visible().ok()).unwrap_or(false);
    enabled && !visible
}

pub async fn send(app: &AppHandle, db: &SqlitePool, title: &str, body: &str) {
    if wanted(app, db).await {
        if let Err(e) = app.notification().builder().title(title).body(body).show() {
            tracing::warn!(error = %e, "notification failed");
        }
    }
}

/// Updates that are available now but were not before the check: `name version` lines.
pub fn new_updates(before: &[UpdateStatusDto], after: &[UpdateStatusDto]) -> Vec<String> {
    let key = |u: &UpdateStatusDto| (u.installation_id.clone(), u.available_version.clone());
    let known: HashSet<_> = before.iter().filter(|u| u.status == "available").map(key).collect();
    after
        .iter()
        .filter(|u| u.status == "available" && !known.contains(&key(u)))
        .map(|u| format!("{} {}", u.display_name, u.available_version.as_deref().unwrap_or("")).trim().to_string())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn status(id: &str, v: &str, status: &str) -> UpdateStatusDto {
        UpdateStatusDto {
            installation_id: id.into(),
            product_key: "openidea".into(),
            display_name: "OpenIDEA".into(),
            installed_version: Some("0.1.0".into()),
            available_version: Some(v.into()),
            channel: "stable".into(),
            release_date: None,
            release_notes: None,
            release_url: None,
            can_install: true,
            status: status.into(),
            checked_at: String::new(),
        }
    }

    #[test]
    fn reports_each_update_once() {
        let before = vec![status("a", "0.2.0", "available")];
        assert!(new_updates(&before, &before).is_empty());
        assert_eq!(new_updates(&before, &[status("a", "0.3.0", "available")]), vec!["OpenIDEA 0.3.0"]);
        assert!(new_updates(&[], &[status("a", "0.1.0", "up_to_date")]).is_empty());
    }
}
