//! SQLite repositories. Plain async functions over `SqlitePool`; multi-row writes use transactions.
pub mod products;
pub mod projects;
pub mod scan_roots;
pub mod settings;
pub mod updates;
