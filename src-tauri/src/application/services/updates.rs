//! Product update check and verified installation.
//! Installers are only run after explicit user action, visibly (no silent flags, no elevation).

use std::{
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};

use sqlx::SqlitePool;

use crate::{
    application::{
        dto::{DownloadProgress, InstallationDto, UpdateStatusDto},
        events::{self, emit, EventSink},
    },
    domain::version::ProductVersion,
    error::{AppError, AppResult},
    infrastructure::{
        filesystem::archive,
        http::{
            download,
            releases::{self, Asset, GitHubReleases, Release},
        },
        process,
    },
    integrations::{self, Package, ProductDescriptor, ReleaseSource, Verify},
    persistence::{products, settings, updates},
    shared::{paths::AppPaths, time::now},
};

fn base_status(inst: &InstallationDto, channel: &str) -> UpdateStatusDto {
    UpdateStatusDto {
        installation_id: inst.id.clone(),
        product_key: inst.product_key.clone(),
        display_name: inst.display_name.clone(),
        installed_version: inst.version.clone(),
        available_version: None,
        channel: channel.into(),
        release_date: None,
        release_notes: None,
        release_url: None,
        can_install: false,
        status: "error".into(),
        checked_at: now(),
    }
}

/// Portable builds are only replaced when they live in the folder the Toolbox manages;
/// installer-based products can always be updated in place.
fn replaceable(d: &ProductDescriptor, inst: &InstallationDto) -> bool {
    match d.installer().map(|i| i.package) {
        Some(p) if p.is_managed() => d.managed_dir().is_some_and(|m| {
            let (a, b) = (Path::new(&inst.installation_path).to_string_lossy().into_owned(), m.to_string_lossy().into_owned());
            if cfg!(target_os = "linux") {
                a == b
            } else {
                a.eq_ignore_ascii_case(&b)
            }
        }),
        _ => true,
    }
}

/// Pure comparison step, separated for tests.
pub fn evaluate(inst: &InstallationDto, d: &ProductDescriptor, channel: &str, release: Option<&Release>) -> UpdateStatusDto {
    let mut s = base_status(inst, channel);
    let Some(r) = release else {
        s.status = "up_to_date".into();
        return s;
    };
    s.available_version = Some(r.version.as_str().into());
    s.release_date = r.date.clone();
    s.release_notes = r.notes.clone();
    s.release_url = Some(r.url.clone());
    let installed = inst.version.as_deref().and_then(ProductVersion::parse);
    s.status = match &installed {
        None => "unknown_version",
        Some(v) if r.version > *v => "available",
        Some(_) => "up_to_date",
    }
    .into();
    // Downgrades are never offered; portable (user-registered) copies are updated manually.
    let managed = replaceable(d, inst);
    s.can_install = s.status == "available"
        && inst.status == "detected"
        && managed
        && d.supports(integrations::UPDATE_INSTALL)
        && d.installer().is_some_and(|i| installer_assets(r, i).is_some());
    s
}

/// Where the integrity proof for an installer comes from.
enum Proof<'a> {
    /// Signature embedded in a Tauri manifest.
    Inline(&'a str),
    /// Separate asset to download (`.sig` or checksum list).
    Download(&'a str),
    /// Product publishes no proof (size check only).
    None,
}

/// `(installer asset, proof)` when the release ships both; never an installer without a proof.
fn installer_assets<'a>(r: &'a Release, i: &integrations::Installer) -> Option<(&'a Asset, Proof<'a>)> {
    let suffix = i.suffix()?;
    let setup = r.asset(|n| n.ends_with(suffix))?;
    let proof = match &i.verify {
        Verify::Minisign(_) => match &setup.signature {
            Some(sig) => Proof::Inline(sig),
            None => Proof::Download(&r.asset_named(&format!("{}.sig", setup.name))?.url),
        },
        Verify::Sha256Sums(name) => Proof::Download(&r.asset_named(name)?.url),
        Verify::ReleaseSize => Proof::None,
    };
    Some((setup, proof))
}

async fn latest(client: &reqwest::Client, d: &ProductDescriptor, channel: &str) -> AppResult<Option<Release>> {
    match &d.releases {
        None => Ok(None),
        Some(ReleaseSource::GitHub(repo)) => GitHubReleases::from_slug(repo).latest(client, channel).await,
        Some(ReleaseSource::TauriManifest { stable, nightly, stable_page, nightly_page }) => {
            let (url, page) = if channel == "nightly" { (nightly, nightly_page) } else { (stable, stable_page) };
            releases::tauri_manifest(client, url, page).await
        }
    }
}

pub async fn check_all(db: &SqlitePool, client: &reqwest::Client, sink: &dyn EventSink) -> AppResult<Vec<UpdateStatusDto>> {
    let channel = settings::get(db).await?.updates.channel;
    let installs: Vec<InstallationDto> = products::list(db, None).await?.into_iter().filter(|i| i.status != "missing").collect();
    let mut out = Vec::new();
    // One request per product, shared by its installations.
    for d in integrations::products() {
        let mine: Vec<&InstallationDto> = installs.iter().filter(|i| i.product_key == d.key).collect();
        if mine.is_empty() || !d.supports(integrations::UPDATE_CHECK) {
            continue;
        }
        let release = latest(client, d, &channel).await;
        for inst in mine {
            let status = match &release {
                Ok(r) => evaluate(inst, d, &channel, r.as_ref()),
                Err(e) => UpdateStatusDto { release_notes: Some(e.message.clone()), ..base_status(inst, &channel) },
            };
            updates::save(db, &products::product_id(db, &d.key).await?, &status).await?;
            out.push(status);
        }
    }
    emit(sink, events::UPDATE_CHECK_COMPLETED, &out);
    Ok(out)
}

/// Unpacks a verified package into the product's managed folder `target`. Returns the new program
/// file when the package is one (an AppImage, named after its release), since the installation
/// then has to follow it.
fn install_managed(package: Package, file: &Path, target: &Path, file_name: &str, version: &str) -> AppResult<Option<PathBuf>> {
    use archive::ArchiveKind::{TarGz, Zip};
    let program = match package {
        // Bundles keep their own version in Info.plist; writing into them breaks the signature.
        Package::AppZip => return archive::install_bundle(Zip, file, target).map(|_| None),
        Package::AppTarGz => return archive::install_bundle(TarGz, file, target).map(|_| None),
        // Canonical, as detection records it, so it does not count as a second installation.
        Package::AppImage => {
            let installed = archive::install_file(file, target, file_name)?;
            Some(dunce::canonicalize(&installed).unwrap_or(installed))
        }
        Package::TarGz => archive::install_archive(TarGz, file, target).map(|_| None)?,
        _ => archive::install_archive(Zip, file, target).map(|_| None)?,
    };
    // Portable builds often carry no version resource; remember what was installed.
    std::fs::write(target.join(crate::integrations::VERSION_MARKER), version)?;
    Ok(program)
}

/// Downloads the release's package, verifies it and installs it. Returns the new program file
/// when it has a new path (see `install_managed`).
/// `progress_key` identifies the row the UI shows progress on (installation id or product key).
async fn fetch_and_apply(
    client: &reqwest::Client,
    paths: &AppPaths,
    sink: Arc<dyn EventSink>,
    d: &ProductDescriptor,
    release: &Release,
    progress_key: &str,
    update: bool,
) -> AppResult<Option<PathBuf>> {
    let installer = d.installer().ok_or_else(|| AppError::unsupported("This product must be installed manually"))?;
    let (asset, proof) =
        installer_assets(release, installer).ok_or_else(|| AppError::update("The release has no package for this system"))?;

    // Asset names come from the network: keep only a safe file name with the expected type.
    let file_name: String = asset.name.chars().filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_')).collect();
    if file_name.starts_with('.') || !file_name.to_lowercase().ends_with(installer.package.extension()) {
        return Err(AppError::update("Unexpected package type"));
    }
    let dest = paths.cache.join(&file_name);
    let key = progress_key.to_string();
    download::to_file(client, &asset.url, &dest, |downloaded, total| {
        emit(sink.as_ref(), events::UPDATE_DOWNLOAD_PROGRESS, &DownloadProgress { installation_id: key.clone(), downloaded, total });
    })
    .await?;

    let result = async {
        let data = tokio::fs::read(&dest).await?;
        match (&installer.verify, proof) {
            (Verify::Minisign(key), Proof::Inline(sig)) => download::verify_minisign(key, sig, &data)?,
            (Verify::Minisign(key), Proof::Download(url)) => download::verify_minisign(key, &download::text(client, url).await?, &data)?,
            (Verify::Sha256Sums(_), Proof::Download(url)) => {
                download::verify_sha256(&download::text(client, url).await?, &asset.name, &data)?
            }
            (Verify::ReleaseSize, _) => {
                if asset.size > 0 && data.len() as u64 != asset.size {
                    return Err(AppError::update("Integrity check failed: download size does not match the release"));
                }
            }
            _ => return Err(AppError::update("Integrity check failed: no verification data")),
        }
        drop(data);
        match installer.package {
            package if package.is_managed() => {
                let target = d.managed_dir().ok_or_else(|| AppError::update("No local application folder"))?;
                let file = dest.clone();
                let version = release.version.as_str().to_string();
                let file_name = file_name.clone();
                tokio::task::spawn_blocking(move || install_managed(package, &file, &target, &file_name, &version))
                    .await
                    .map_err(|e| AppError::update("Installation failed").with_details(e))?
            }
            package => {
                if process::run_installer(&dest, package.installer_args(update), Duration::from_secs(20 * 60)).await? {
                    Ok(None)
                } else {
                    Err(AppError::update(format!("The {} installer failed or was cancelled", d.display_name)))
                }
            }
        }
    }
    .await;
    let _ = tokio::fs::remove_file(&dest).await;
    result
}

/// "Get": installs the latest release of a product that is not installed yet, then detects it.
pub async fn get(
    db: &SqlitePool,
    client: &reqwest::Client,
    paths: &AppPaths,
    sink: Arc<dyn EventSink>,
    product_key: &str,
) -> AppResult<Vec<InstallationDto>> {
    let d = integrations::descriptor(product_key)?;
    let channel = settings::get(db).await?.updates.channel;
    let release = latest(client, d, &channel).await?.ok_or_else(|| AppError::update("No release found"))?;
    fetch_and_apply(client, paths, sink.clone(), d, &release, &d.key, false).await?;
    super::products::detect_all(db, sink.as_ref()).await;
    let installed = products::list(db, Some(&d.key)).await?;
    if installed.is_empty() {
        return Err(AppError::update(format!("{} was installed but could not be found", d.display_name)));
    }
    Ok(installed)
}

/// Updates an existing installation (after the user confirmed) and refreshes its version.
pub async fn install(
    db: &SqlitePool,
    client: &reqwest::Client,
    paths: &AppPaths,
    sink: Arc<dyn EventSink>,
    installation_id: &str,
) -> AppResult<UpdateStatusDto> {
    let inst = products::get(db, installation_id).await?;
    let d = integrations::descriptor(&inst.product_key)?;
    d.require(integrations::UPDATE_INSTALL)?;
    let channel = settings::get(db).await?.updates.channel;
    let release = latest(client, d, &channel).await?.ok_or_else(|| AppError::update("No release found"))?;
    if !evaluate(&inst, d, &channel, Some(&release)).can_install {
        return Err(AppError::update("No installable update for this installation"));
    }
    let exe = match fetch_and_apply(client, paths, sink, d, &release, &inst.id, true).await? {
        Some(exe) => {
            products::set_executable(db, &inst.id, &exe.display().to_string()).await?;
            exe
        }
        None => PathBuf::from(&inst.executable_path),
    };

    let new_version = integrations::detect_version(d, &exe).await;
    if let Some(v) = &new_version {
        products::set_version(db, &inst.id, v.as_str()).await?;
    }
    let inst = products::get(db, &inst.id).await?;
    let final_status = evaluate(&inst, d, &channel, Some(&release));
    updates::save(db, &products::product_id(db, &d.key).await?, &final_status).await?;
    Ok(final_status)
}

// The fixtures are Windows NSIS assets; Linux/macOS packages come with their installers.
#[cfg(all(test, windows))]
mod tests {
    use super::*;

    fn inst(version: Option<&str>, status: &str) -> InstallationDto {
        InstallationDto {
            id: "i".into(),
            product_key: "openidea".into(),
            display_name: "OpenIDEA".into(),
            executable_path: String::new(),
            installation_path: String::new(),
            version: version.map(Into::into),
            architecture: None,
            channel: None,
            launch_args: vec![],
            is_default: true,
            status: status.into(),
            detected_at: None,
        }
    }

    fn release(v: &str, signed: bool) -> Release {
        // Signed = inline manifest signature, as OpenIDEA publishes it.
        let assets = vec![Asset {
            name: format!("OpenIDEA_{v}_x64-setup.exe"),
            url: "https://x/a".into(),
            size: 1,
            signature: signed.then(|| "c2ln".into()),
        }];
        Release { version: ProductVersion::parse(v).unwrap(), prerelease: false, date: None, notes: None, url: "https://x".into(), assets }
    }

    #[test]
    fn evaluates_status_and_installability() {
        let d = integrations::descriptor("openidea").unwrap();
        let s = evaluate(&inst(Some("0.1.57"), "detected"), d, "stable", Some(&release("0.1.58", true)));
        assert_eq!((s.status.as_str(), s.can_install), ("available", true));

        let unsigned = evaluate(&inst(Some("0.1.57"), "detected"), d, "stable", Some(&release("0.1.58", false)));
        assert!(!unsigned.can_install, "never install without a signature");

        let portable = evaluate(&inst(Some("0.1.57"), "registered"), d, "stable", Some(&release("0.1.58", true)));
        assert!(!portable.can_install);

        let newer_local = evaluate(&inst(Some("0.1.60"), "detected"), d, "stable", Some(&release("0.1.58", true)));
        assert_eq!(newer_local.status, "up_to_date", "no downgrade");

        let unknown = evaluate(&inst(None, "detected"), d, "stable", Some(&release("0.1.58", true)));
        assert_eq!(unknown.status, "unknown_version");

        let data = integrations::descriptor("datacraft").unwrap();
        assert!(!evaluate(&inst(Some("1.0.0"), "detected"), data, "stable", Some(&release("2.0.0", true))).can_install);
    }
}

#[cfg(test)]
mod managed_tests {
    use super::*;

    #[test]
    fn appimage_update_reports_the_renamed_program() {
        let download = tempfile::tempdir().unwrap();
        let file = download.path().join("OpenIDEA_0.1.58_amd64.AppImage");
        std::fs::write(&file, "new").unwrap();
        let apps = tempfile::tempdir().unwrap();
        let target = apps.path().join("OpenIDEA");
        std::fs::create_dir_all(&target).unwrap();
        std::fs::write(target.join("OpenIDEA_0.1.57_amd64.AppImage"), "old").unwrap();

        let program = install_managed(Package::AppImage, &file, &target, "OpenIDEA_0.1.58_amd64.AppImage", "0.1.58").unwrap();

        let expected = dunce::canonicalize(target.join("OpenIDEA_0.1.58_amd64.AppImage")).unwrap();
        assert_eq!(program, Some(expected));
        assert!(!target.join("OpenIDEA_0.1.57_amd64.AppImage").exists());
        assert_eq!(std::fs::read_to_string(target.join(crate::integrations::VERSION_MARKER)).unwrap(), "0.1.58");
    }
}
