use std::{
    collections::HashMap,
    sync::{atomic::AtomicBool, Arc, Mutex},
};

use sqlx::SqlitePool;

use crate::shared::paths::AppPaths;

/// Shared application state managed by Tauri.
pub struct AppState {
    pub db: SqlitePool,
    pub paths: AppPaths,
    pub http: reqwest::Client,
    /// Cancellation flags of running scans, by scan id.
    pub scans: Mutex<HashMap<String, Arc<AtomicBool>>>,
}

impl AppState {
    pub fn new(db: SqlitePool, paths: AppPaths) -> Self {
        Self { db, paths, http: crate::infrastructure::http::client(), scans: Mutex::default() }
    }
}
