//! Backend → frontend events. Services emit through `EventSink` so they can be
//! tested without a running Tauri app.

use serde::Serialize;
use tauri::{AppHandle, Emitter};

pub const SCAN_PROGRESS: &str = "project-scan-progress";
pub const SCAN_COMPLETED: &str = "project-scan-completed";
pub const SCAN_FAILED: &str = "project-scan-failed";
pub const DETECTION_COMPLETED: &str = "product-detection-completed";
pub const UPDATE_CHECK_COMPLETED: &str = "update-check-completed";
pub const UPDATE_DOWNLOAD_PROGRESS: &str = "update-download-progress";
pub const PROCESS_STARTED: &str = "process-started";
/// Project list changed outside a user action (e.g. imported from OpenIDEA).
pub const PROJECTS_CHANGED: &str = "projects-changed";
pub const INSTALLATIONS_CHANGED: &str = "installations-changed";

pub trait EventSink: Send + Sync {
    fn emit_json(&self, event: &str, payload: serde_json::Value);
}

pub fn emit<T: Serialize>(sink: &dyn EventSink, event: &str, payload: &T) {
    match serde_json::to_value(payload) {
        Ok(v) => sink.emit_json(event, v),
        Err(e) => tracing::warn!(event, error = %e, "unserializable event payload"),
    }
}

impl EventSink for AppHandle {
    fn emit_json(&self, event: &str, payload: serde_json::Value) {
        if let Err(e) = Emitter::emit(self, event, payload) {
            tracing::warn!(event, error = %e, "failed to emit event");
        }
    }
}

/// Collects events in memory (tests).
#[cfg(test)]
#[derive(Default)]
pub struct Recorder(pub std::sync::Mutex<Vec<(String, serde_json::Value)>>);

#[cfg(test)]
impl EventSink for Recorder {
    fn emit_json(&self, event: &str, payload: serde_json::Value) {
        self.0.lock().unwrap().push((event.to_string(), payload));
    }
}

#[cfg(test)]
impl Recorder {
    pub fn names(&self) -> Vec<String> {
        self.0.lock().unwrap().iter().map(|e| e.0.clone()).collect()
    }
}
