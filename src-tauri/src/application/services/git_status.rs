//! Branches change outside the Toolbox (checkout in a terminal or IDE), so the stored value is
//! refreshed from `.git/HEAD` whenever projects are listed. Reading HEAD is a couple of small
//! file reads per project.
use sqlx::SqlitePool;

use crate::{
    application::dto::ProjectDto, error::AppResult, infrastructure::filesystem::git, persistence::projects, shared::remote::is_remote,
};

pub async fn refresh(db: &SqlitePool, items: &mut [ProjectDto]) -> AppResult<()> {
    let paths: Vec<Option<String>> = items.iter().map(|p| (!p.missing && !is_remote(&p.path)).then(|| p.path.clone())).collect();
    let infos = tokio::task::spawn_blocking(move || {
        paths.into_iter().map(|p| p.map(|p| git::read(std::path::Path::new(&p)).unwrap_or_default())).collect::<Vec<_>>()
    })
    .await
    .unwrap_or_default();
    for (p, info) in items.iter_mut().zip(infos) {
        let Some(info) = info else { continue };
        if info.branch != p.git_branch || info.remote_url != p.git_remote_url {
            projects::set_git(db, &p.id, &info).await?;
            p.git_branch = info.branch;
            p.git_remote_url = info.remote_url;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{infrastructure::database::connect_memory, persistence::projects::Detected};

    #[tokio::test]
    async fn picks_up_a_checkout_made_elsewhere() {
        let db = connect_memory().await.unwrap();
        let dir = tempfile::tempdir().unwrap();
        let git_dir = dir.path().join(".git");
        std::fs::create_dir_all(&git_dir).unwrap();
        std::fs::write(git_dir.join("HEAD"), "ref: refs/heads/main\n").unwrap();
        let mut conn = db.acquire().await.unwrap();
        let d = Detected { path: dir.path(), technologies: &[], project_type: None, git: git::read(dir.path()) };
        projects::upsert_detected(&mut conn, &d).await.unwrap();
        drop(conn);

        std::fs::write(git_dir.join("HEAD"), "ref: refs/heads/feat/x\n").unwrap();
        let mut page = projects::list(&db, &Default::default()).await.unwrap();
        assert_eq!(page.items[0].git_branch.as_deref(), Some("main"));
        refresh(&db, &mut page.items).await.unwrap();
        assert_eq!(page.items[0].git_branch.as_deref(), Some("feat/x"));
        let stored = projects::get(&db, &page.items[0].id).await.unwrap();
        assert_eq!(stored.git_branch.as_deref(), Some("feat/x"));
    }
}
