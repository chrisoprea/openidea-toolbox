//! Safe installation of portable product builds: zip and tar.gz archives, macOS `.app` bundles
//! and single-file programs (AppImage).
//! Entries are confined to the target (no `..`, no absolute paths, no links pointing outside);
//! the new build is extracted next to the target and swapped in only when complete, so a failure
//! never leaves half a product. Unix permissions and in-archive symlinks are kept (bundles and
//! Linux builds need their executable bits).

use std::{
    fs, io,
    path::{Component, Path, PathBuf},
};

use crate::error::{AppError, AppResult};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArchiveKind {
    Zip,
    TarGz,
}

/// Extracts an archive into `dest`, replacing a previous build. A single top-level folder in the
/// archive (`DotCraft/DotCraft.exe`) is flattened so the executable lands directly in `dest`.
pub fn install_archive(kind: ArchiveKind, archive: &Path, dest: &Path) -> AppResult<()> {
    let staging = extract_to_staging(kind, archive, dest)?;
    let root = single_child_dir(&staging).unwrap_or_else(|| staging.clone());
    let result = swap_in(&root, dest);
    let _ = fs::remove_dir_all(&staging);
    result
}

/// Installs the `.app` bundle an archive holds (at its top level or inside one folder) as
/// `dest_app`, replacing a previous version.
pub fn install_bundle(kind: ArchiveKind, archive: &Path, dest_app: &Path) -> AppResult<()> {
    let staging = extract_to_staging(kind, archive, dest_app)?;
    let result = match find_bundle(&staging) {
        Some(app) => swap_in(&app, dest_app),
        None => Err(AppError::update("The download contains no application bundle")),
    };
    let _ = fs::remove_dir_all(&staging);
    result
}

/// Installs a single-file program (AppImage) as `dest_dir/file_name`, executable, removing
/// older files of the same kind in that folder.
pub fn install_file(src: &Path, dest_dir: &Path, file_name: &str) -> AppResult<PathBuf> {
    fs::create_dir_all(dest_dir)?;
    let target = dest_dir.join(file_name);
    let part = dest_dir.join(format!("{file_name}.part"));
    fs::copy(src, &part)?;
    set_executable(&part)?;
    let ext = Path::new(file_name).extension().map(|e| e.to_ascii_lowercase());
    for old in fs::read_dir(dest_dir)?.filter_map(Result::ok).map(|e| e.path()) {
        if old != target && old != part && old.is_file() && old.extension().map(|e| e.to_ascii_lowercase()) == ext {
            let _ = fs::remove_file(&old);
        }
    }
    rename_retrying(&part, &target).map_err(|e| AppError::update("Could not install the new version").with_details(e))?;
    Ok(target)
}

fn extract_to_staging(kind: ArchiveKind, archive: &Path, dest: &Path) -> AppResult<PathBuf> {
    let staging = sibling(dest, "installing");
    let _ = fs::remove_dir_all(&staging);
    fs::create_dir_all(&staging)?;
    let extracted = match kind {
        ArchiveKind::Zip => extract_zip(archive, &staging),
        ArchiveKind::TarGz => extract_tar_gz(archive, &staging),
    };
    if let Err(e) = extracted {
        let _ = fs::remove_dir_all(&staging);
        return Err(e);
    }
    Ok(staging)
}

/// Replaces `dest` with `new` (a folder), restoring the previous one if that fails.
fn swap_in(new: &Path, dest: &Path) -> AppResult<()> {
    let old = sibling(dest, "old");
    let _ = fs::remove_dir_all(&old);
    if dest.exists() {
        // Fails while the product is running on Windows (its files are locked).
        rename_retrying(dest, &old).map_err(|e| AppError::update("Close the application before updating it").with_details(e))?;
    }
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent)?;
    }
    if let Err(e) = rename_retrying(new, dest) {
        // Put the previous build back.
        let _ = fs::rename(&old, dest);
        return Err(AppError::update("Could not install the new version").with_details(e));
    }
    let _ = fs::remove_dir_all(&old);
    Ok(())
}

/// `fs::rename`, retried for a few seconds: right after extraction (or after the product
/// exits) antivirus scanners and the search indexer briefly hold the files open.
fn rename_retrying(from: &Path, to: &Path) -> std::io::Result<()> {
    let mut attempt = 0;
    loop {
        match fs::rename(from, to) {
            Ok(()) => return Ok(()),
            Err(e) if attempt < 15 && e.kind() == std::io::ErrorKind::PermissionDenied => {
                attempt += 1;
                std::thread::sleep(std::time::Duration::from_millis(200));
            }
            Err(e) => return Err(e),
        }
    }
}

fn sibling(dest: &Path, suffix: &str) -> PathBuf {
    let name = dest.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    dest.with_file_name(format!("{name}.{suffix}"))
}

fn single_child_dir(dir: &Path) -> Option<PathBuf> {
    let entries: Vec<_> = fs::read_dir(dir).ok()?.filter_map(Result::ok).collect();
    match entries.as_slice() {
        [only] if only.path().is_dir() => Some(only.path()),
        _ => None,
    }
}

fn is_bundle(p: &Path) -> bool {
    p.is_dir() && p.extension().is_some_and(|e| e.eq_ignore_ascii_case("app"))
}

/// The one `.app` at the top of `dir`, or inside its single folder.
fn find_bundle(dir: &Path) -> Option<PathBuf> {
    let bundles = |d: &Path| -> Vec<PathBuf> {
        fs::read_dir(d).map(|rd| rd.filter_map(Result::ok).map(|e| e.path()).filter(|p| is_bundle(p)).collect()).unwrap_or_default()
    };
    match bundles(dir).as_slice() {
        [one] => Some(one.clone()),
        [] => single_child_dir(dir).filter(|d| !is_bundle(d)).and_then(|d| match bundles(&d).as_slice() {
            [one] => Some(one.clone()),
            _ => None,
        }),
        _ => None,
    }
}

/// A relative path made only of normal components (no `..`, root or prefix).
fn safe_relative(p: &Path) -> bool {
    p.components().all(|c| matches!(c, Component::Normal(_) | Component::CurDir)) && p.components().next().is_some()
}

/// Whether a symlink at `link` (relative to the extraction root) pointing to `target` stays
/// inside the root, judged lexically.
fn link_stays_inside(link: &Path, target: &Path) -> bool {
    if target.is_absolute() {
        return false;
    }
    let mut depth: i64 = link.parent().map_or(0, |p| p.components().count() as i64);
    for c in target.components() {
        match c {
            Component::ParentDir => depth -= 1,
            Component::Normal(_) => depth += 1,
            Component::CurDir => {}
            _ => return false,
        }
        if depth < 0 {
            return false;
        }
    }
    true
}

#[cfg(unix)]
fn set_mode(path: &Path, mode: u32) -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(path, fs::Permissions::from_mode(mode & 0o777))
}

#[cfg(unix)]
fn set_executable(path: &Path) -> io::Result<()> {
    set_mode(path, 0o755)
}

#[cfg(not(unix))]
fn set_executable(_: &Path) -> io::Result<()> {
    Ok(())
}

#[cfg(unix)]
fn make_symlink(target: &Path, link: &Path) -> io::Result<()> {
    std::os::unix::fs::symlink(target, link)
}

#[cfg(not(unix))]
fn make_symlink(_: &Path, _: &Path) -> io::Result<()> {
    Err(io::Error::new(io::ErrorKind::Unsupported, "symbolic links in archives are not supported here"))
}

fn extract_zip(zip_path: &Path, into: &Path) -> AppResult<()> {
    let file = fs::File::open(zip_path)?;
    let mut archive = zip::ZipArchive::new(file).map_err(|e| AppError::update("The download is not a valid archive").with_details(e))?;
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).map_err(|e| AppError::update("Corrupt archive").with_details(e))?;
        // `enclosed_name` rejects absolute paths and `..` components (zip-slip).
        let Some(rel) = entry.enclosed_name() else {
            return Err(AppError::update("Archive contains an unsafe path"));
        };
        let out = into.join(&rel);
        if entry.is_dir() {
            fs::create_dir_all(&out)?;
            continue;
        }
        if let Some(parent) = out.parent() {
            fs::create_dir_all(parent)?;
        }
        let mode = entry.unix_mode();
        if mode.is_some_and(|m| m & 0o170000 == 0o120000) {
            let mut target = String::new();
            io::Read::read_to_string(&mut entry, &mut target)?;
            let target = PathBuf::from(target);
            if !link_stays_inside(&rel, &target) {
                return Err(AppError::update("Archive contains a link outside the application"));
            }
            make_symlink(&target, &out)?;
            continue;
        }
        let mut f = fs::File::create(&out)?;
        io::copy(&mut entry, &mut f)?;
        #[cfg(unix)]
        if let Some(m) = mode {
            set_mode(&out, m)?;
        }
    }
    Ok(())
}

fn extract_tar_gz(path: &Path, into: &Path) -> AppResult<()> {
    let file = fs::File::open(path)?;
    let mut archive = tar::Archive::new(flate2::read::GzDecoder::new(file));
    archive.set_preserve_permissions(true);
    archive.set_overwrite(true);
    let entries = archive.entries().map_err(|e| AppError::update("The download is not a valid archive").with_details(e))?;
    for entry in entries {
        let mut entry = entry.map_err(|e| AppError::update("Corrupt archive").with_details(e))?;
        let rel = entry.path().map_err(|e| AppError::update("Corrupt archive").with_details(e))?.into_owned();
        if !safe_relative(&rel) {
            return Err(AppError::update("Archive contains an unsafe path"));
        }
        match entry.header().entry_type() {
            tar::EntryType::Regular | tar::EntryType::Directory | tar::EntryType::Continuous => {}
            tar::EntryType::Symlink | tar::EntryType::Link => {
                let target = entry.link_name().ok().flatten().map(|t| t.into_owned()).unwrap_or_default();
                let inside = match entry.header().entry_type() {
                    tar::EntryType::Symlink => link_stays_inside(&rel, &target),
                    _ => safe_relative(&target), // hard links name a path from the root
                };
                if !inside {
                    return Err(AppError::update("Archive contains a link outside the application"));
                }
            }
            // Devices, FIFOs and the like have no place in an application.
            _ => continue,
        }
        let unpacked = entry.unpack_in(into).map_err(|e| AppError::update("Could not extract the download").with_details(e))?;
        if !unpacked {
            return Err(AppError::update("Archive contains an unsafe path"));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn make_zip(path: &Path, files: &[(&str, &str)]) {
        let mut w = zip::ZipWriter::new(fs::File::create(path).unwrap());
        for (name, body) in files {
            w.start_file(*name, zip::write::SimpleFileOptions::default().unix_permissions(0o755)).unwrap();
            w.write_all(body.as_bytes()).unwrap();
        }
        w.finish().unwrap();
    }

    fn make_tar_gz(path: &Path, files: &[(&str, &str, u32)]) {
        let gz = flate2::write::GzEncoder::new(fs::File::create(path).unwrap(), flate2::Compression::fast());
        let mut b = tar::Builder::new(gz);
        for (name, body, mode) in files {
            let mut h = tar::Header::new_gnu();
            h.set_size(body.len() as u64);
            h.set_mode(*mode);
            h.set_cksum();
            b.append_data(&mut h, name, body.as_bytes()).unwrap();
        }
        b.into_inner().unwrap().finish().unwrap();
    }

    #[test]
    fn flattens_single_folder_and_replaces_previous_build() {
        let dir = tempfile::tempdir().unwrap();
        let dest = dir.path().join("Programs").join("DotCraft");
        let z = dir.path().join("a.zip");
        make_zip(&z, &[("DotCraft/DotCraft.exe", "v1"), ("DotCraft/lib/x.dll", "")]);
        install_archive(ArchiveKind::Zip, &z, &dest).unwrap();
        assert_eq!(fs::read_to_string(dest.join("DotCraft.exe")).unwrap(), "v1");

        make_zip(&z, &[("DotCraft/DotCraft.exe", "v2")]);
        install_archive(ArchiveKind::Zip, &z, &dest).unwrap();
        assert_eq!(fs::read_to_string(dest.join("DotCraft.exe")).unwrap(), "v2");
        assert!(!dest.join("lib").exists(), "old build fully replaced");
        assert!(!sibling(&dest, "old").exists() && !sibling(&dest, "installing").exists());
    }

    #[test]
    fn rejects_zip_slip_and_keeps_existing_build() {
        let dir = tempfile::tempdir().unwrap();
        let dest = dir.path().join("App");
        fs::create_dir_all(&dest).unwrap();
        fs::write(dest.join("App.exe"), "keep").unwrap();
        let z = dir.path().join("bad.zip");
        make_zip(&z, &[("../evil.exe", "x")]);
        assert!(install_archive(ArchiveKind::Zip, &z, &dest).is_err());
        assert!(!dir.path().join("evil.exe").exists());
        assert_eq!(fs::read_to_string(dest.join("App.exe")).unwrap(), "keep");
    }

    #[test]
    fn installs_tar_gz_keeping_executable_bits() {
        let dir = tempfile::tempdir().unwrap();
        let dest = dir.path().join("apps").join("CrabCraft");
        let t = dir.path().join("c.tar.gz");
        make_tar_gz(&t, &[("CrabCraft-0.7.0/crabcraft", "bin", 0o755), ("CrabCraft-0.7.0/LICENSE-MIT", "mit", 0o644)]);
        install_archive(ArchiveKind::TarGz, &t, &dest).unwrap();
        assert_eq!(fs::read_to_string(dest.join("crabcraft")).unwrap(), "bin");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(fs::metadata(dest.join("crabcraft")).unwrap().permissions().mode() & 0o111, 0o111);
        }
    }

    #[test]
    fn installs_app_bundles_from_zip_and_tar_gz() {
        let dir = tempfile::tempdir().unwrap();
        let dest = dir.path().join("Applications").join("CrabCraft.app");
        let z = dir.path().join("mac.zip");
        make_zip(&z, &[("CrabCraft.app/Contents/MacOS/crabcraft", "v1"), ("CrabCraft.app/Contents/Info.plist", "")]);
        install_bundle(ArchiveKind::Zip, &z, &dest).unwrap();
        assert_eq!(fs::read_to_string(dest.join("Contents/MacOS/crabcraft")).unwrap(), "v1");

        let t = dir.path().join("mac.tar.gz");
        make_tar_gz(&t, &[("OpenIDEA.app/Contents/MacOS/crabcraft", "v2", 0o755)]);
        install_bundle(ArchiveKind::TarGz, &t, &dest).unwrap();
        assert_eq!(fs::read_to_string(dest.join("Contents/MacOS/crabcraft")).unwrap(), "v2", "installed under the product's name");

        make_zip(&z, &[("readme.txt", "no bundle")]);
        assert!(install_bundle(ArchiveKind::Zip, &z, &dest).is_err());
        assert!(dest.join("Contents/MacOS/crabcraft").exists(), "previous version kept");
    }

    #[test]
    fn installs_single_file_programs_replacing_older_ones() {
        let dir = tempfile::tempdir().unwrap();
        let dest = dir.path().join("OpenIDEA");
        let src = dir.path().join("dl");
        fs::write(&src, "new").unwrap();
        fs::create_dir_all(&dest).unwrap();
        fs::write(dest.join("OpenIDEA_0.1.57_amd64.AppImage"), "old").unwrap();
        let installed = install_file(&src, &dest, "OpenIDEA_0.1.58_amd64.AppImage").unwrap();
        assert_eq!(fs::read_to_string(&installed).unwrap(), "new");
        assert!(!dest.join("OpenIDEA_0.1.57_amd64.AppImage").exists());
    }

    #[test]
    fn judges_links_lexically() {
        assert!(link_stays_inside(Path::new("A.app/Contents/Frameworks/X"), Path::new("Versions/Current/X")));
        assert!(link_stays_inside(Path::new("A.app/Contents/x"), Path::new("../Resources/y")));
        assert!(!link_stays_inside(Path::new("A.app/x"), Path::new("../../etc/passwd")));
        assert!(!link_stays_inside(Path::new("x"), Path::new("/etc/passwd")));
        assert!(!safe_relative(Path::new("../x")) && !safe_relative(Path::new("/x")) && safe_relative(Path::new("a/b")));
    }
}
