use crate::vault;
use std::{fs, fs::OpenOptions, io, path::Path};

pub fn migrate_legacy(dir: &Path) -> io::Result<()> {
    if dir.file_name().and_then(|name| name.to_str()) != Some("zzjun4ai.keybox.desktop")
        || dir.join("vault.keybox").try_exists()?
    {
        return Ok(());
    }
    let old = dir.with_file_name("com.keybox.desktop");
    if !old.join("vault.keybox").try_exists()? {
        return Ok(());
    }
    let lock = OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(old.join("instance.lock"))?;
    fs2::FileExt::try_lock_exclusive(&lock)
        .map_err(|error| io::Error::new(error.kind(), "请先退出旧版 KeyBox，再迁移保险库"))?;
    // Commit the vault last so an interrupted copy can be retried at the next start.
    for entry in fs::read_dir(&old)? {
        let entry = entry?;
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if name == "webdav.keybox"
            || ((name.starts_with("local-") || name.starts_with("remote-"))
                && name.ends_with(".keybox"))
        {
            copy_encrypted(&entry.path(), &dir.join(name.as_ref()))?;
        }
    }
    copy_encrypted(&old.join("vault.keybox"), &dir.join("vault.keybox"))
}

fn copy_encrypted(source: &Path, destination: &Path) -> io::Result<()> {
    let bytes = vault::read(source).map_err(io::Error::other)?;
    vault::write(destination, &bytes).map_err(io::Error::other)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn migrates_encrypted_files_keeps_originals_and_never_overwrites_new_vault() {
        let root = tempfile::tempdir().unwrap();
        let old = root.path().join("com.keybox.desktop");
        let new = root.path().join("zzjun4ai.keybox.desktop");
        fs::create_dir(&old).unwrap();
        fs::create_dir(&new).unwrap();
        for name in [
            "vault.keybox",
            "webdav.keybox",
            "local-backup.keybox",
            "remote-backup.keybox",
        ] {
            fs::write(old.join(name), name.as_bytes()).unwrap();
        }
        fs::write(old.join("unrelated.txt"), b"leave behind").unwrap();
        migrate_legacy(&new).unwrap();
        for name in [
            "vault.keybox",
            "webdav.keybox",
            "local-backup.keybox",
            "remote-backup.keybox",
        ] {
            assert_eq!(
                fs::read(new.join(name)).unwrap(),
                fs::read(old.join(name)).unwrap()
            );
        }
        assert!(!new.join("unrelated.txt").exists());
        fs::write(new.join("vault.keybox"), b"new revision").unwrap();
        fs::write(new.join("webdav.keybox"), b"new settings").unwrap();
        migrate_legacy(&new).unwrap();
        assert_eq!(fs::read(new.join("vault.keybox")).unwrap(), b"new revision");
        assert_eq!(
            fs::read(new.join("webdav.keybox")).unwrap(),
            b"new settings"
        );
    }

    #[test]
    fn refuses_running_legacy_instance_and_retries_after_failed_copy() {
        let root = tempfile::tempdir().unwrap();
        let old = root.path().join("com.keybox.desktop");
        let new = root.path().join("zzjun4ai.keybox.desktop");
        fs::create_dir(&old).unwrap();
        fs::create_dir(&new).unwrap();
        fs::write(old.join("vault.keybox"), b"encrypted vault").unwrap();
        let lock = fs::File::create(old.join("instance.lock")).unwrap();
        fs2::FileExt::try_lock_exclusive(&lock).unwrap();
        assert!(migrate_legacy(&new).is_err());
        assert!(!new.join("vault.keybox").exists());
        drop(lock);
        fs::write(old.join("webdav.keybox"), b"encrypted settings").unwrap();
        fs::create_dir(new.join("webdav.keybox")).unwrap();
        assert!(migrate_legacy(&new).is_err());
        assert!(!new.join("vault.keybox").exists());
        fs::remove_dir(new.join("webdav.keybox")).unwrap();
        migrate_legacy(&new).unwrap();
        assert_eq!(
            fs::read(new.join("vault.keybox")).unwrap(),
            b"encrypted vault"
        );
    }

    #[test]
    fn first_install_and_isolated_acceptance_do_not_import_legacy_data() {
        let root = tempfile::tempdir().unwrap();
        let new = root.path().join("zzjun4ai.keybox.desktop");
        fs::create_dir(&new).unwrap();
        migrate_legacy(&new).unwrap();
        assert!(!new.join("vault.keybox").exists());
        let old = root.path().join("com.keybox.desktop");
        fs::create_dir(&old).unwrap();
        fs::write(old.join("vault.keybox"), b"real vault").unwrap();
        let isolated = root.path().join("zzjun4ai.keybox.acceptance-test");
        fs::create_dir(&isolated).unwrap();
        migrate_legacy(&isolated).unwrap();
        assert!(!isolated.join("vault.keybox").exists());
    }
}
