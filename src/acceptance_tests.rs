use super::*;
use std::{
    io::{Read, Write},
    net::TcpListener,
    sync::{mpsc, Arc},
    thread,
};

const PASSWORD: &str = "KeyBox acceptance password";

#[path = "sync_settings_tests.rs"]
mod settings_tests;

struct DavServer {
    url: String,
    remote: Arc<Mutex<Option<Vec<u8>>>>,
    fail_get: Arc<std::sync::atomic::AtomicBool>,
    stopped: Arc<std::sync::atomic::AtomicBool>,
    worker: Option<thread::JoinHandle<()>>,
}

impl DavServer {
    fn new() -> Self {
        use std::sync::atomic::{AtomicBool, Ordering};
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let url = format!("http://{}/vault.keybox", listener.local_addr().unwrap());
        let remote: Arc<Mutex<Option<Vec<u8>>>> = Arc::new(Mutex::new(None));
        let stopped = Arc::new(AtomicBool::new(false));
        let fail_get = Arc::new(AtomicBool::new(false));
        let failing = fail_get.clone();
        let state = remote.clone();
        let stop = stopped.clone();
        let worker = thread::spawn(move || {
            let mut locked = false;
            while !stop.load(Ordering::Relaxed) {
                let (mut socket, _) = match listener.accept() {
                    Ok(connection) => connection,
                    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(5));
                        continue;
                    }
                    Err(error) => panic!("fixture server: {error}"),
                };
                socket.set_nonblocking(false).unwrap();
                let request = read_request(&mut socket).to_ascii_lowercase();
                assert!(request
                    .contains("authorization: basic zml4dhvyzs11c2vyomzpehr1cmutcgfzc3dvcmq="));
                let mut remote = state.lock().unwrap();
                let etag = remote
                    .as_ref()
                    .map(|bytes| format!("\"{:x}\"", Sha256::digest(bytes)));
                let mut body = Vec::new();
                let mut token_header = false;
                let status = if request.starts_with("lock ") {
                    let length: usize = request
                        .lines()
                        .find_map(|line| line.strip_prefix("content-length: "))
                        .unwrap()
                        .parse()
                        .unwrap();
                    socket.read_exact(&mut vec![0; length]).unwrap();
                    if locked {
                        "423 Locked"
                    } else {
                        locked = true;
                        token_header = true;
                        "200 OK"
                    }
                } else if request.starts_with("unlock ") {
                    assert!(request.contains("lock-token: <urn:uuid:keybox-fixture>"));
                    locked = false;
                    "204 No Content"
                } else if request.starts_with("get ") {
                    if failing.swap(false, Ordering::Relaxed) {
                        socket.write_all(b"HTTP/1.1 503 Service Unavailable\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").unwrap();
                        continue;
                    }
                    match remote.as_ref() {
                        Some(bytes) => {
                            body = bytes.clone();
                            "200 OK"
                        }
                        None => "404 Not Found",
                    }
                } else {
                    assert!(request.starts_with("put "));
                    let length: usize = request
                        .lines()
                        .find_map(|line| line.strip_prefix("content-length: "))
                        .unwrap()
                        .parse()
                        .unwrap();
                    let mut bytes = vec![0; length];
                    socket.read_exact(&mut bytes).unwrap();
                    let condition = locked && request.contains("if: (<urn:uuid:keybox-fixture>)");
                    if condition {
                        *remote = Some(bytes);
                        "201 Created"
                    } else {
                        "412 Precondition Failed"
                    }
                };
                write!(
                    socket,
                    "HTTP/1.1 {status}\r\nConnection: close\r\nContent-Length: {}\r\n",
                    body.len()
                )
                .unwrap();
                if let Some(etag) = etag {
                    write!(socket, "ETag: {etag}\r\n").unwrap();
                }
                if token_header {
                    socket
                        .write_all(b"Lock-Token: <urn:uuid:keybox-fixture>\r\n")
                        .unwrap();
                }
                socket.write_all(b"\r\n").unwrap();
                socket.write_all(&body).unwrap();
            }
        });
        Self {
            url,
            remote,
            fail_get,
            stopped,
            worker: Some(worker),
        }
    }

    fn config(&self) -> Dav {
        dav(self.url.clone())
    }
}

impl Drop for DavServer {
    fn drop(&mut self) {
        self.stopped
            .store(true, std::sync::atomic::Ordering::Relaxed);
        let result = self.worker.take().unwrap().join();
        if !thread::panicking() {
            result.unwrap();
        }
    }
}

fn add_note(store: &Store, title: &str) {
    mutate(store, |vault| {
        vault.entries.push(Entry {
            id: Uuid::new_v4(),
            kind: "note".into(),
            title: title.into(),
            fields: Vec::new(),
            tags: vec!["acceptance".into()],
            notes: "fixture secret note".into(),
            favorite: false,
            updated_at: timestamp(),
            icon: None,
        });
        Ok(())
    })
    .unwrap();
}

fn backups(store: &Store, prefix: &str) -> Vec<PathBuf> {
    fs::read_dir(&store.dir)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| {
            path.file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with(prefix)
        })
        .collect()
}

#[test]
fn two_devices_restore_push_pull_conflicts_and_recover_encrypted_backups() {
    let server = DavServer::new();
    let first_dir = tempfile::tempdir().unwrap();
    let second_dir = tempfile::tempdir().unwrap();
    let first = test_store(first_dir.path());
    let second = test_store(second_dir.path());
    open_store(&first, PASSWORD, true).unwrap();
    add_note(&first, "first note");
    assert!(sync_store(&first, server.config(), false, None)
        .unwrap()
        .conflict
        .is_none());
    let uploaded = server.remote.lock().unwrap().clone().unwrap();
    assert!(!String::from_utf8_lossy(&uploaded).contains("fixture secret note"));
    assert!(restore_store(&second, server.config(), "wrong password").is_err());
    assert!(!second.settings().exists());
    assert!(!second.vault().exists());
    assert_eq!(
        restore_store(&second, server.config(), PASSWORD)
            .unwrap()
            .len(),
        1
    );
    assert!(restore_store(&second, server.config(), PASSWORD).is_err());
    add_note(&first, "first device edit");
    sync_store(&first, server.config(), false, None).unwrap();
    assert_eq!(
        sync_store(&second, server.config(), false, None)
            .unwrap()
            .entries
            .unwrap()
            .len(),
        2
    );
    assert_eq!(backups(&second, "local-").len(), 1);

    add_note(&first, "local conflict edit");
    add_note(&second, "remote conflict edit");
    sync_store(&second, server.config(), false, None).unwrap();
    let conflict = sync_store(&first, server.config(), false, None).unwrap();
    assert!(conflict.can_pull);
    let remote_before = server.remote.lock().unwrap().clone().unwrap();
    let resolution = Resolution {
        token: conflict.conflict.unwrap(),
        choice: "local".into(),
    };
    sync_store(&first, server.config(), false, Some(resolution)).unwrap();
    let saved = backups(&first, "remote-");
    assert_eq!(saved.len(), 1);
    assert_eq!(vault::read(&saved[0]).unwrap(), remote_before);
    // Both kinds of conflict backup can be reopened with the user's master password.
    for path in saved.into_iter().chain(backups(&second, "local-")) {
        let bytes = vault::read(&path).unwrap();
        let key = Key::derive(PASSWORD, vault::salt(VAULT_MAGIC, &bytes).unwrap()).unwrap();
        assert!(!key
            .open::<Vault>(VAULT_MAGIC, &bytes)
            .unwrap()
            .entries
            .is_empty());
    }
    add_note(&second, "second conflict edit");
    let conflict = sync_store(&second, server.config(), false, None).unwrap();
    let local_before = vault::read(&second.vault()).unwrap();
    sync_store(
        &second,
        server.config(),
        false,
        Some(Resolution {
            token: conflict.conflict.unwrap(),
            choice: "remote".into(),
        }),
    )
    .unwrap();
    assert!(backups(&second, "local-")
        .iter()
        .any(|path| vault::read(path).unwrap() == local_before));
    assert_eq!(
        vault::read(&first.vault()).unwrap(),
        vault::read(&second.vault()).unwrap()
    );
    *second.session().unwrap() = None;
    assert!(open_store(&second, "wrong password", false).is_err());
    assert_eq!(open_store(&second, PASSWORD, false).unwrap().len(), 3);
    *server.remote.lock().unwrap() = None;
    let deleted = sync_store(&second, server.config(), false, None).unwrap();
    assert!(!deleted.can_pull);
    assert!(server.remote.lock().unwrap().is_none());
    sync_store(
        &second,
        server.config(),
        false,
        Some(Resolution {
            token: deleted.conflict.unwrap(),
            choice: "local".into(),
        }),
    )
    .unwrap();
    assert!(server.remote.lock().unwrap().is_some());
}

#[test]
fn orphan_settings_are_cleared_before_new_vault_and_failed_save_preserves_state() {
    let dir = tempfile::tempdir().unwrap();
    let store = test_store(dir.path());
    vault::write(&store.settings(), b"settings from an interrupted restore").unwrap();
    assert!(open_store(&store, "short", true).is_err());
    open_store(&store, PASSWORD, true).unwrap();
    assert!(!store.settings().exists());
    let before = vault::read(&store.vault()).unwrap();
    let count = unlocked(&store.session().unwrap())
        .unwrap()
        .vault
        .entries
        .len();
    let oversized = "x".repeat(vault::LIMIT);
    assert!(mutate(&store, |vault| {
        vault.entries.push(Entry {
            id: Uuid::new_v4(),
            kind: "note".into(),
            title: "oversize".into(),
            fields: Vec::new(),
            tags: Vec::new(),
            notes: oversized,
            favorite: false,
            updated_at: 0,
            icon: None,
        });
        Ok(())
    })
    .is_err());
    assert_eq!(vault::read(&store.vault()).unwrap(), before);
    assert_eq!(
        unlocked(&store.session().unwrap())
            .unwrap()
            .vault
            .entries
            .len(),
        count
    );
    *store.session().unwrap() = None;
    assert!(mutate(&store, |_| Ok(())).is_err());
}

#[test]
fn empty_lock_placeholder_is_recoverable_without_overwriting_an_existing_vault() {
    let server = DavServer::new();
    let dir = tempfile::tempdir().unwrap();
    let store = test_store(dir.path());
    open_store(&store, PASSWORD, true).unwrap();
    *server.remote.lock().unwrap() = Some(Vec::new());
    sync_store(&store, server.config(), false, None).unwrap();
    *server.remote.lock().unwrap() = Some(Vec::new());
    let missing = sync_store(&store, server.config(), false, None).unwrap();
    assert!(!missing.can_pull && missing.conflict.is_some());
    sync_store(
        &store,
        server.config(),
        false,
        Some(Resolution {
            token: missing.conflict.unwrap(),
            choice: "local".into(),
        }),
    )
    .unwrap();
    assert_eq!(
        server.remote.lock().unwrap().as_ref().unwrap(),
        &vault::read(&store.vault()).unwrap()
    );
}

fn test_store(dir: &Path) -> Store {
    Store {
        dir: dir.to_owned(),
        session: Mutex::new(None),
        sync: Mutex::new(()),
        _file_lock: File::create(dir.join("instance.lock")).unwrap(),
    }
}

fn create(store: &Store) -> Vec<u8> {
    let key = Key::create("KeyBox acceptance password").unwrap();
    let vault = Vault {
        id: Uuid::new_v4(),
        entries: Vec::new(),
    };
    let bytes = key.seal(VAULT_MAGIC, &vault).unwrap();
    vault::write(&store.vault(), &bytes).unwrap();
    *store.session().unwrap() = Some(Session {
        id: Uuid::new_v4(),
        key,
        vault,
    });
    bytes
}

fn dav(url: String) -> Dav {
    Dav {
        folder: false,
        url,
        username: "fixture-user".into(),
        password: "fixture-password".into(),
    }
}

fn read_request(socket: &mut std::net::TcpStream) -> String {
    socket
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    let mut bytes = Vec::new();
    while !bytes.ends_with(b"\r\n\r\n") {
        let mut byte = [0];
        socket.read_exact(&mut byte).unwrap();
        bytes.push(byte[0]);
    }
    String::from_utf8(bytes).unwrap()
}

fn paused_get(
    bytes: Vec<u8>,
) -> (
    Dav,
    mpsc::Receiver<()>,
    mpsc::Sender<()>,
    thread::JoinHandle<()>,
) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let config = dav(format!(
        "http://{}/vault.keybox",
        listener.local_addr().unwrap()
    ));
    let (started, waiting) = mpsc::channel();
    let (release, resume) = mpsc::channel();
    let server = thread::spawn(move || {
        let (mut socket, _) = listener.accept().unwrap();
        assert!(read_request(&mut socket).starts_with("GET "));
        started.send(()).unwrap();
        resume.recv_timeout(Duration::from_secs(10)).unwrap();
        write!(
            socket,
            "HTTP/1.1 200 OK\r\nETag: \"v1\"\r\nContent-Length: {}\r\n\r\n",
            bytes.len()
        )
        .unwrap();
        socket.write_all(&bytes).unwrap();
    });
    (config, waiting, release, server)
}

#[test]
fn slow_sync_does_not_block_lock_or_restore_a_locked_session() {
    let dir = tempfile::tempdir().unwrap();
    let store = Arc::new(test_store(dir.path()));
    let bytes = create(&store);
    let (config, waiting, release, server) = paused_get(bytes.clone());
    let worker_store = store.clone();
    let worker = thread::spawn(move || sync_store(&worker_store, config, false, None));
    waiting.recv_timeout(Duration::from_secs(5)).unwrap();
    let locked = match store.session.try_lock() {
        Ok(mut session) => {
            *session = None;
            true
        }
        Err(_) => false,
    };
    release.send(()).unwrap();
    let result = worker.join().unwrap();
    server.join().unwrap();
    assert!(locked, "network request held the vault session lock");
    assert!(
        result.is_err(),
        "a result from before lock must be rejected"
    );
    assert!(store.session().unwrap().is_none());
    assert_eq!(vault::read(&store.vault()).unwrap(), bytes);
    assert!(!store.settings().exists());
}

#[test]
fn delayed_download_rejects_new_sessions_edits_and_overlapping_syncs() {
    for reopen in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        let store = Arc::new(test_store(dir.path()));
        let original = create(&store);
        let (config, waiting, release, server) = paused_get(original.clone());
        let second_config = config.clone();
        let worker_store = store.clone();
        let worker = thread::spawn(move || sync_store(&worker_store, config, false, None));
        waiting.recv_timeout(Duration::from_secs(5)).unwrap();
        assert!(sync_store(&store, second_config, false, None)
            .err()
            .unwrap()
            .contains("同步正在进行"));
        if reopen {
            *store.session().unwrap() = None;
            open_store(&store, PASSWORD, false).unwrap();
        } else {
            add_note(&store, "edit made during download");
        }
        let current = vault::read(&store.vault()).unwrap();
        release.send(()).unwrap();
        assert!(worker.join().unwrap().is_err());
        server.join().unwrap();
        assert_eq!(vault::read(&store.vault()).unwrap(), current);
        assert!(!store.settings().exists());
    }
}

#[test]
fn slow_connection_test_releases_session_lock() {
    let dir = tempfile::tempdir().unwrap();
    let store = Arc::new(test_store(dir.path()));
    let (config, waiting, release, server) = paused_get(create(&store));
    let worker_store = store.clone();
    let worker = thread::spawn(move || test_connection(&worker_store, config, false));
    waiting.recv_timeout(Duration::from_secs(5)).unwrap();
    let locked = match store.session.try_lock() {
        Ok(mut session) => {
            *session = None;
            true
        }
        Err(_) => false,
    };
    release.send(()).unwrap();
    assert!(worker.join().unwrap().is_err());
    server.join().unwrap();
    assert!(locked);
}

#[test]
fn slow_upload_can_finish_encrypted_transfer_but_cannot_unlock_or_commit_settings() {
    let dir = tempfile::tempdir().unwrap();
    let store = Arc::new(test_store(dir.path()));
    let original = create(&store);
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let config = dav(format!(
        "http://{}/vault.keybox",
        listener.local_addr().unwrap()
    ));
    let (started, waiting) = mpsc::channel();
    let (release, resume) = mpsc::channel();
    let server = thread::spawn(move || {
        let (mut socket, _) = listener.accept().unwrap();
        assert!(read_request(&mut socket).starts_with("GET "));
        socket
            .write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
            .unwrap();
        drop(socket);
        let (mut socket, _) = listener.accept().unwrap();
        let request = read_request(&mut socket).to_ascii_lowercase();
        assert!(request.starts_with("lock "));
        let length: usize = request
            .lines()
            .find_map(|line| line.strip_prefix("content-length: "))
            .unwrap()
            .parse()
            .unwrap();
        socket.read_exact(&mut vec![0; length]).unwrap();
        socket.write_all(b"HTTP/1.1 201 Created\r\nLock-Token: <urn:uuid:fixture>\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").unwrap();
        drop(socket);
        let (mut socket, _) = listener.accept().unwrap();
        assert!(read_request(&mut socket).starts_with("GET "));
        socket
            .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
            .unwrap();
        drop(socket);
        let (mut socket, _) = listener.accept().unwrap();
        let request = read_request(&mut socket).to_ascii_lowercase();
        assert!(request.starts_with("put ") && request.contains("if: (<urn:uuid:fixture>)"));
        let length: usize = request
            .lines()
            .find_map(|line| line.strip_prefix("content-length: "))
            .unwrap()
            .parse()
            .unwrap();
        let mut bytes = vec![0; length];
        socket.read_exact(&mut bytes).unwrap();
        started.send(()).unwrap();
        resume.recv_timeout(Duration::from_secs(10)).unwrap();
        socket
            .write_all(b"HTTP/1.1 201 Created\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
            .unwrap();
        drop(socket);
        let (mut socket, _) = listener.accept().unwrap();
        assert!(read_request(&mut socket).starts_with("UNLOCK "));
        socket
            .write_all(b"HTTP/1.1 204 No Content\r\nContent-Length: 0\r\n\r\n")
            .unwrap();
        bytes
    });
    let worker_store = store.clone();
    let worker = thread::spawn(move || sync_store(&worker_store, config, false, None));
    waiting.recv_timeout(Duration::from_secs(5)).unwrap();
    let locked = match store.session.try_lock() {
        Ok(mut session) => {
            *session = None;
            true
        }
        Err(_) => false,
    };
    release.send(()).unwrap();
    assert!(worker.join().unwrap().is_err());
    assert_eq!(server.join().unwrap(), original);
    assert!(locked);
    assert!(store.session().unwrap().is_none());
    assert!(!store.settings().exists());
}

#[test]
fn failed_restore_does_not_leave_settings_for_another_key() {
    let dir = tempfile::tempdir().unwrap();
    let store = test_store(dir.path());
    let key = Key::create("KeyBox acceptance password").unwrap();
    let vault = Vault {
        id: Uuid::new_v4(),
        entries: Vec::new(),
    };
    let bytes = key.seal(VAULT_MAGIC, &vault).unwrap();
    // A destination that cannot be replaced reproduces a failed vault commit.
    fs::create_dir(store.vault()).unwrap();
    let result = install_restored(
        &store,
        &mut None,
        key,
        vault,
        &bytes,
        dav("https://example.test/vault.keybox".into()),
    );
    assert!(result.is_err());
    assert!(
        !store.settings().exists(),
        "failed restore left encrypted settings behind"
    );
    assert!(store.session().unwrap().is_none());
}

struct RemoteCollection {
    client: reqwest::blocking::Client,
    dav: Dav,
    created: bool,
}

impl RemoteCollection {
    fn delete(&mut self) -> bool {
        let result = self
            .client
            .delete(&self.dav.url)
            .basic_auth(&self.dav.username, Some(&self.dav.password))
            .send();
        if let Ok(response) = result {
            if response.status().is_success() || response.status() == reqwest::StatusCode::NOT_FOUND
            {
                self.created = false;
                return true;
            }
        }
        false
    }
}

impl Drop for RemoteCollection {
    fn drop(&mut self) {
        if self.created && !self.delete() {
            eprintln!(
                "Could not clean up the acceptance collection: {}",
                self.dav.url
            );
        }
    }
}

#[test]
#[ignore = "Requires an explicitly authorized HTTPS WebDAV test account"]
fn real_https_webdav_acceptance() {
    let base = std::env::var("KEYBOX_ACCEPTANCE_DAV_URL").expect("missing test URL");
    let url = format!(
        "{}/keybox-acceptance-{}/",
        base.trim_end_matches('/'),
        Uuid::new_v4()
    );
    assert!(url.starts_with("https://"));
    let mut collection = RemoteCollection {
        client: reqwest::blocking::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_secs(30))
            .build()
            .unwrap(),
        dav: Dav {
            folder: false,
            url,
            username: std::env::var("KEYBOX_ACCEPTANCE_DAV_USER").expect("missing test user"),
            password: std::env::var("KEYBOX_ACCEPTANCE_DAV_PASSWORD")
                .expect("missing test password"),
        },
        created: false,
    };
    let response = collection
        .client
        .request(
            reqwest::Method::from_bytes(b"MKCOL").unwrap(),
            &collection.dav.url,
        )
        .basic_auth(&collection.dav.username, Some(&collection.dav.password))
        .send()
        .unwrap();
    assert_eq!(
        response.status(),
        reqwest::StatusCode::CREATED,
        "cannot create isolated acceptance directory"
    );
    collection.created = true;
    let mut config = collection.dav.clone();
    config.folder = true;
    config.url = format!("{}keybox/nested/", collection.dav.url);
    let first_dir = tempfile::tempdir().unwrap();
    let second_dir = tempfile::tempdir().unwrap();
    let first = test_store(first_dir.path());
    let second = test_store(second_dir.path());
    open_store(&first, PASSWORD, true).unwrap();
    add_note(&first, "real HTTPS fixture");
    assert!(test_connection(&first, config.clone(), false)
        .unwrap()
        .contains("尚未建立"));
    sync_store(&first, config.clone(), false, None).unwrap();
    let client = WebDav::new(&config).unwrap();
    let original = client.get().unwrap().unwrap();
    assert!(
        original.etag.is_some(),
        "strong ETag required for safe updates"
    );
    assert_eq!(original.bytes, vault::read(&first.vault()).unwrap());
    assert!(!String::from_utf8_lossy(&original.bytes).contains("fixture secret note"));
    assert!(restore_store(&second, config.clone(), "wrong password").is_err());
    assert_eq!(
        restore_store(&second, config.clone(), PASSWORD)
            .unwrap()
            .len(),
        1
    );

    add_note(&first, "first device HTTPS edit");
    sync_store(&first, config.clone(), false, None).unwrap();
    let updated = client.get().unwrap().unwrap();
    println!(
        "Remote revision check: initial ETag {:?}, updated ETag {:?}, contents changed {}",
        original.etag,
        updated.etag,
        original.bytes != updated.bytes
    );
    assert!(
        client.put(original.bytes.clone(), Some(&original)).is_err(),
        "a stale snapshot must not overwrite a newer remote revision"
    );
    assert!(
        client.put(original.bytes, None).is_err(),
        "a missing-file snapshot must not overwrite an existing file"
    );
    assert_eq!(
        sync_store(&second, config.clone(), false, None)
            .unwrap()
            .entries
            .unwrap()
            .len(),
        2
    );
    add_note(&first, "HTTPS local conflict");
    add_note(&second, "HTTPS remote conflict");
    sync_store(&second, config.clone(), false, None).unwrap();
    let conflict = sync_store(&first, config.clone(), false, None).unwrap();
    sync_store(
        &first,
        config.clone(),
        false,
        Some(Resolution {
            token: conflict.conflict.unwrap(),
            choice: "local".into(),
        }),
    )
    .unwrap();
    assert_eq!(backups(&first, "remote-").len(), 1);
    add_note(&second, "second HTTPS conflict");
    let conflict = sync_store(&second, config.clone(), false, None).unwrap();
    sync_store(
        &second,
        config.clone(),
        false,
        Some(Resolution {
            token: conflict.conflict.unwrap(),
            choice: "remote".into(),
        }),
    )
    .unwrap();
    assert_eq!(
        vault::read(&first.vault()).unwrap(),
        vault::read(&second.vault()).unwrap()
    );
    for path in backups(&first, "remote-")
        .into_iter()
        .chain(backups(&second, "local-"))
    {
        let bytes = vault::read(&path).unwrap();
        let key = Key::derive(PASSWORD, vault::salt(VAULT_MAGIC, &bytes).unwrap()).unwrap();
        assert!(!key
            .open::<Vault>(VAULT_MAGIC, &bytes)
            .unwrap()
            .entries
            .is_empty());
    }
    save_config(&first, config.clone(), false, true).unwrap();
    add_note(&first, "automatic folder upload");
    assert!(auto_sync_saved(&first).unwrap().unwrap().conflict.is_none());
    let third_dir = tempfile::tempdir().unwrap();
    let third = test_store(third_dir.path());
    open_store(&third, "third local master password", true).unwrap();
    add_note(&third, "preserved before connecting");
    let third_before = vault::read(&third.vault()).unwrap();
    assert!(connect_store(&third, config.clone(), false, "wrong password", true, true).is_err());
    assert_eq!(vault::read(&third.vault()).unwrap(), third_before);
    connect_store(&third, config.clone(), false, PASSWORD, true, true).unwrap();
    assert_eq!(
        vault::read(&third.vault()).unwrap(),
        vault::read(&first.vault()).unwrap()
    );
    assert!(backups(&third, "local-")
        .iter()
        .any(|path| vault::read(path).unwrap() == third_before));
    assert!(
        collection.delete(),
        "failed to clean up the isolated acceptance directory"
    );
    println!("HTTPS, certificate validation, Basic Auth, conditional PUT, two-device restore/push/pull, both conflict choices, encrypted backups and remote cleanup passed");
}
