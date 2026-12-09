/// Current UTC timestamp in RFC3339.
pub fn now() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}

/// New time-ordered UUID identifier.
pub fn new_id() -> String {
    uuid::Uuid::now_v7().to_string()
}
