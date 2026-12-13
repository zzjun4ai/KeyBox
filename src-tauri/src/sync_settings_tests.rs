use super::*;

fn folder_config(server: &DavServer) -> Dav {
    let mut config = server.config();
    config.folder = true;
    config.url = reqwest::Url::parse(&config.url)
        .unwrap()
        .join(".")
        .unwrap()
        .to_string();
    config
}

#[test]
fn folder_settings_are_encrypted_and_automatic_upload_can_be_disabled() {
    let server = DavServer::new();
    let dir = tempfile::tempdir().unwrap();
    let store = test_store(dir.path());
    open_store(&store, PASSWORD, true).unwrap();
    let config = folder_config(&server);
    save_config(&store, config.clone(), false, true).unwrap();
    assert!(
        server.remote.lock().unwrap().is_none(),
        "saving settings must not upload"
    );
    assert!(
        !String::from_utf8_lossy(&vault::read(&store.settings()).unwrap())
            .contains("fixture-password")
    );
    add_note(&store, "automatic add");
    assert!(auto_sync_saved(&store).unwrap().unwrap().conflict.is_none());
    let uploaded = server.remote.lock().unwrap().clone();
    assert_eq!(
        uploaded.as_ref().unwrap(),
        &vault::read(&store.vault()).unwrap()
    );
    save_config(&store, config.clone(), false, false).unwrap();
    add_note(&store, "manual-only add");
    assert!(auto_sync_saved(&store).unwrap().is_none());
    assert_eq!(*server.remote.lock().unwrap(), uploaded);
    save_config(&store, config.clone(), false, true).unwrap();
    auto_sync_saved(&store).unwrap();
    assert_eq!(
        server.remote.lock().unwrap().as_ref().unwrap(),
        &vault::read(&store.vault()).unwrap()
    );
    let mut without_slash = config.clone();
    without_slash.url = without_slash.url.trim_end_matches('/').to_owned();
    without_slash.password.clear();
    let guard = store.session().unwrap();
    let session = unlocked(&guard).unwrap();
    let settings = settings_for(&store, &session.key, without_slash, true).unwrap();
    assert_eq!(settings.dav.password, "fixture-password");
    assert_eq!(
        settings.base,
        Some(hash(&vault::read(&store.vault()).unwrap()))
    );
    assert!(settings.auto_sync);
}

#[test]
fn failed_upload_preserves_local_changes_and_retries_after_reopen() {
    let server = DavServer::new();
    let dir = tempfile::tempdir().unwrap();
    let store = test_store(dir.path());
    open_store(&store, PASSWORD, true).unwrap();
    save_config(&store, folder_config(&server), false, true).unwrap();
    add_note(&store, "saved while offline");
    let local = vault::read(&store.vault()).unwrap();
    server
        .fail_get
        .store(true, std::sync::atomic::Ordering::Relaxed);
    assert!(auto_sync_saved(&store).is_err());
    assert_eq!(vault::read(&store.vault()).unwrap(), local);
    assert!(server.remote.lock().unwrap().is_none());
    *store.session().unwrap() = None;
    open_store(&store, PASSWORD, false).unwrap();
    assert!(auto_sync_saved(&store).unwrap().unwrap().conflict.is_none());
    assert_eq!(server.remote.lock().unwrap().as_ref().unwrap(), &local);
}

#[test]
fn automatic_upload_never_silently_downloads_or_resolves_conflicts() {
    let server = DavServer::new();
    let dir = tempfile::tempdir().unwrap();
    let store = test_store(dir.path());
    open_store(&store, PASSWORD, true).unwrap();
    add_note(&store, "baseline");
    let config = folder_config(&server);
    save_config(&store, config.clone(), false, true).unwrap();
    auto_sync_saved(&store).unwrap();
    let before = vault::read(&store.vault()).unwrap();
    let guard = store.session().unwrap();
    let session = unlocked(&guard).unwrap();
    let mut changed = session.vault.clone();
    changed.entries[0].notes = "remote edit".into();
    let remote = session.key.seal(VAULT_MAGIC, &changed).unwrap();
    drop(guard);
    *server.remote.lock().unwrap() = Some(remote.clone());
    assert!(auto_sync_saved(&store)
        .err()
        .unwrap()
        .contains("远端有更新"));
    assert_eq!(vault::read(&store.vault()).unwrap(), before);
    add_note(&store, "local edit too");
    let local = vault::read(&store.vault()).unwrap();
    assert!(auto_sync_saved(&store).unwrap().unwrap().conflict.is_some());
    assert_eq!(vault::read(&store.vault()).unwrap(), local);
    assert_eq!(server.remote.lock().unwrap().as_ref().unwrap(), &remote);
    let conflict = sync_store(&store, config.clone(), false, None).unwrap();
    sync_store(
        &store,
        config,
        false,
        Some(Resolution {
            token: conflict.conflict.unwrap(),
            choice: "remote".into(),
        }),
    )
    .unwrap();
    assert_eq!(vault::read(&store.vault()).unwrap(), remote);
    assert!(backups(&store, "local-")
        .iter()
        .any(|path| vault::read(path).unwrap() == local));
}

#[test]
fn connecting_an_independent_vault_requires_confirmation_password_and_backup() {
    let server = DavServer::new();
    let remote_dir = tempfile::tempdir().unwrap();
    let remote_store = test_store(remote_dir.path());
    open_store(&remote_store, PASSWORD, true).unwrap();
    add_note(&remote_store, "remote vault entry");
    let remote = vault::read(&remote_store.vault()).unwrap();
    *server.remote.lock().unwrap() = Some(remote.clone());
    let dir = tempfile::tempdir().unwrap();
    let store = test_store(dir.path());
    open_store(&store, PASSWORD, true).unwrap();
    add_note(&store, "local vault entry");
    let config = folder_config(&server);
    save_config(&store, config.clone(), false, true).unwrap();
    let local = vault::read(&store.vault()).unwrap();
    let old_settings = vault::read(&store.settings()).unwrap();
    assert!(sync_store(&store, config.clone(), false, None)
        .err()
        .unwrap()
        .contains("另一座保险库"));
    assert!(test_connection(&store, config.clone(), false)
        .err()
        .unwrap()
        .contains("另一座保险库"));
    assert!(connect_store(&store, config.clone(), false, PASSWORD, true, false).is_err());
    assert!(connect_store(&store, config.clone(), false, "wrong password", true, true).is_err());
    assert_eq!(vault::read(&store.vault()).unwrap(), local);
    assert_eq!(vault::read(&store.settings()).unwrap(), old_settings);
    let result = connect_store(&store, config, false, PASSWORD, true, true).unwrap();
    assert_eq!(result.entries.unwrap()[0].title, "remote vault entry");
    assert_eq!(vault::read(&store.vault()).unwrap(), remote);
    assert_eq!(server.remote.lock().unwrap().as_ref().unwrap(), &remote);
    assert!(backups(&store, "local-")
        .iter()
        .any(|path| vault::read(path).unwrap() == local));
    assert!(backups(&store, "local-settings-")
        .iter()
        .any(|path| vault::read(path).unwrap() == old_settings));
    let old_key = Key::derive(PASSWORD, vault::salt(VAULT_MAGIC, &local).unwrap()).unwrap();
    assert_eq!(
        old_key.open::<Vault>(VAULT_MAGIC, &local).unwrap().entries[0].title,
        "local vault entry"
    );
    assert!(auto_sync_saved(&store).unwrap().unwrap().conflict.is_none());
}

#[test]
fn old_settings_default_to_legacy_manual_mode_and_invalid_remote_is_diagnosed() {
    let old: Settings = serde_json::from_str(r#"{"dav":{"url":"https://example.com/dav/keybox","username":"user","password":"fixture"},"base":null}"#).unwrap();
    assert!(!old.auto_sync && !old.dav.folder);
    let server = DavServer::new();
    let dir = tempfile::tempdir().unwrap();
    let store = test_store(dir.path());
    create(&store);
    let before = vault::read(&store.vault()).unwrap();
    *server.remote.lock().unwrap() = Some(b"<html>not a vault</html>".to_vec());
    assert!(sync_store(&store, server.config(), false, None)
        .err()
        .unwrap()
        .contains("不是有效"));
    let mut corrupt = before.clone();
    *corrupt.last_mut().unwrap() ^= 1;
    *server.remote.lock().unwrap() = Some(corrupt);
    assert!(sync_store(&store, server.config(), false, None)
        .err()
        .unwrap()
        .contains("文件可能损坏"));
    assert_eq!(vault::read(&store.vault()).unwrap(), before);
}

#[test]
fn connect_rejects_local_edits_during_download() {
    let dir = tempfile::tempdir().unwrap();
    let store = Arc::new(test_store(dir.path()));
    let original = create(&store);
    let (config, waiting, release, server) = paused_get(original);
    let worker_store = store.clone();
    let worker =
        thread::spawn(move || connect_store(&worker_store, config, false, PASSWORD, true, true));
    waiting.recv_timeout(Duration::from_secs(5)).unwrap();
    add_note(&store, "new local edit");
    let current = vault::read(&store.vault()).unwrap();
    release.send(()).unwrap();
    assert!(worker
        .join()
        .unwrap()
        .err()
        .unwrap()
        .contains("本地保险库在同步期间发生变化"));
    server.join().unwrap();
    assert_eq!(vault::read(&store.vault()).unwrap(), current);
    assert!(backups(&store, "local-").is_empty());
}
