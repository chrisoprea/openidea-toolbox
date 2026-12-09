//! HTTPS-only client, GitHub Releases provider, verified downloads.

pub mod download;
pub mod releases;

use std::time::Duration;

pub fn client() -> reqwest::Client {
    reqwest::Client::builder()
        .user_agent(concat!("OpenIDEA-Toolbox/", env!("CARGO_PKG_VERSION")))
        .https_only(!cfg!(test))
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(600))
        .build()
        .expect("http client")
}
