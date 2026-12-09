//! SQLite repositories. Plain async functions over `SqlitePool`; multi-row writes use transactions.
pub mod products;
pub mod projects;
pub mod scan_roots;
pub mod settings;
pub mod updates;

/// Collation for comparing stored paths, case-insensitive where the filesystem is.
fn path_collation() -> &'static str {
    if crate::infrastructure::platform::paths_case_sensitive() {
        "BINARY"
    } else {
        "NOCASE"
    }
}
