use super::*;
use std::{
    io::{Read, Write},
    net::TcpListener,
    thread,
};

const COLLECTION: &str = r#"<d:multistatus xmlns:d="DAV:"><d:response><d:propstat><d:prop><d:resourcetype><d:collection/></d:resourcetype></d:prop><d:status>HTTP/1.1 200 OK</d:status></d:propstat></d:response></d:multistatus>"#;

fn server(steps: Vec<(&'static str, &'static str, &'static str)>) -> (Dav, thread::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let config = Dav {
        folder: false,
        url: format!(
            "http://{}/dav/new/nested/vault.keybox",
            listener.local_addr().unwrap()
        ),
        username: "fixture".into(),
        password: "fixture-password".into(),
    };
    let worker = thread::spawn(move || {
        for (expected, status, body) in steps {
            let (mut socket, _) = listener.accept().unwrap();
            socket
                .set_read_timeout(Some(Duration::from_secs(5)))
                .unwrap();
            let mut bytes = Vec::new();
            while !bytes.ends_with(b"\r\n\r\n") {
                let mut byte = [0];
                socket.read_exact(&mut byte).unwrap();
                bytes.push(byte[0]);
            }
            let request = String::from_utf8(bytes).unwrap();
            assert!(
                request.starts_with(expected),
                "expected {expected}, got {request}"
            );
            assert!(request
                .to_ascii_lowercase()
                .contains("authorization: basic "));
            if expected.starts_with("PROPFIND") {
                assert!(request.to_ascii_lowercase().contains("depth: 0"));
            }
            let len: usize = request
                .lines()
                .find_map(|line| {
                    line.to_ascii_lowercase()
                        .strip_prefix("content-length: ")
                        .and_then(|len| len.parse().ok())
                })
                .unwrap_or(0);
            socket.read_exact(&mut vec![0; len]).unwrap();
            let token = if expected.starts_with("LOCK") && status.starts_with("20") {
                "Lock-Token: <urn:uuid:fixture>\r\n"
            } else {
                ""
            };
            if expected.starts_with("PUT") {
                assert!(request.contains("(<urn:uuid:fixture>)"));
            }
            write!(
                socket,
                "HTTP/1.1 {status}\r\n{token}Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            )
            .unwrap();
        }
    });
    (config, worker)
}

#[test]
fn first_upload_creates_missing_parent_collections_before_locked_write() {
    let (config, worker) = server(vec![
        ("PROPFIND /dav/new/nested/ ", "404 Not Found", ""),
        ("PROPFIND /dav/new/ ", "404 Not Found", ""),
        ("PROPFIND /dav/ ", "207 Multi-Status", COLLECTION),
        ("MKCOL /dav/new/ ", "201 Created", ""),
        ("MKCOL /dav/new/nested/ ", "201 Created", ""),
        ("LOCK /dav/new/nested/vault.keybox ", "201 Created", ""),
        ("GET /dav/new/nested/vault.keybox ", "404 Not Found", ""),
        ("PUT /dav/new/nested/vault.keybox ", "201 Created", ""),
        ("UNLOCK /dav/new/nested/vault.keybox ", "204 No Content", ""),
    ]);
    WebDav::new(&config)
        .unwrap()
        .put(b"encrypted fixture".to_vec(), None)
        .unwrap();
    worker.join().unwrap();
}

#[test]
fn concurrent_directory_creation_is_verified_before_retrying_upload() {
    let (config, worker) = server(vec![
        ("PROPFIND /dav/new/nested/ ", "404 Not Found", ""),
        ("PROPFIND /dav/new/ ", "207 Multi-Status", COLLECTION),
        ("MKCOL /dav/new/nested/ ", "405 Method Not Allowed", ""),
        ("PROPFIND /dav/new/nested/ ", "207 Multi-Status", COLLECTION),
        ("LOCK /dav/new/nested/vault.keybox ", "201 Created", ""),
        ("GET /dav/new/nested/vault.keybox ", "404 Not Found", ""),
        ("PUT /dav/new/nested/vault.keybox ", "201 Created", ""),
        ("UNLOCK /dav/new/nested/vault.keybox ", "204 No Content", ""),
    ]);
    WebDav::new(&config)
        .unwrap()
        .put(b"encrypted fixture".to_vec(), None)
        .unwrap();
    worker.join().unwrap();
}

#[test]
fn errors_do_not_create_or_overwrite_remote_files() {
    let cases = [
        (
            vec![("LOCK /dav/new/nested/vault.keybox ", "403 Forbidden", "")],
            "权限不足",
        ),
        (
            vec![
                ("LOCK /dav/new/nested/vault.keybox ", "409 Conflict", ""),
                ("PROPFIND /dav/new/nested/ ", "403 Forbidden", ""),
            ],
            "权限不足",
        ),
        (
            vec![
                ("LOCK /dav/new/nested/vault.keybox ", "409 Conflict", ""),
                (
                    "PROPFIND /dav/new/nested/ ",
                    "207 Multi-Status",
                    r#"<d:multistatus xmlns:d="DAV:"><d:response><d:propstat><d:prop><d:resourcetype/></d:prop></d:propstat></d:response></d:multistatus>"#,
                ),
            ],
            "不是 WebDAV 文件夹",
        ),
        (
            vec![
                ("LOCK /dav/new/nested/vault.keybox ", "409 Conflict", ""),
                ("PROPFIND /dav/new/nested/ ", "404 Not Found", ""),
                ("PROPFIND /dav/new/ ", "207 Multi-Status", COLLECTION),
                ("MKCOL /dav/new/nested/ ", "403 Forbidden", ""),
            ],
            "权限不足",
        ),
        (
            vec![
                ("LOCK /dav/new/nested/vault.keybox ", "409 Conflict", ""),
                ("PROPFIND /dav/new/nested/ ", "404 Not Found", ""),
                ("PROPFIND /dav/new/ ", "207 Multi-Status", COLLECTION),
                ("MKCOL /dav/new/nested/ ", "405 Method Not Allowed", ""),
                ("PROPFIND /dav/new/nested/ ", "404 Not Found", ""),
            ],
            "无法创建 WebDAV 文件夹",
        ),
        (
            vec![
                ("LOCK /dav/new/nested/vault.keybox ", "409 Conflict", ""),
                ("PROPFIND /dav/new/nested/ ", "404 Not Found", ""),
                ("PROPFIND /dav/new/ ", "404 Not Found", ""),
                ("PROPFIND /dav/ ", "404 Not Found", ""),
                ("PROPFIND / ", "404 Not Found", ""),
            ],
            "根目录不存在",
        ),
    ];
    for (steps, expected) in cases {
        let (config, worker) = server(steps);
        assert!(WebDav::new(&config)
            .unwrap()
            .put(
                b"encrypted fixture".to_vec(),
                Some(&Remote {
                    bytes: b"previous encrypted vault".to_vec(),
                    etag: None
                })
            )
            .unwrap_err()
            .contains(expected));
        worker.join().unwrap();
    }
}

#[test]
fn existing_parent_and_encoded_directory_names_are_preserved() {
    let (config, worker) = server(vec![(
        "PROPFIND /dav/new/nested/ ",
        "207 Multi-Status",
        COLLECTION,
    )]);
    WebDav::new(&config)
        .unwrap()
        .ensure_parent_collections()
        .unwrap();
    worker.join().unwrap();
    let (mut config, worker) = server(vec![
        ("PROPFIND /dav/%E4%B8%AD/space%20dir/ ", "404 Not Found", ""),
        ("PROPFIND /dav/%E4%B8%AD/ ", "207 Multi-Status", COLLECTION),
        ("MKCOL /dav/%E4%B8%AD/space%20dir/ ", "201 Created", ""),
    ]);
    config.url = config
        .url
        .replace("/dav/new/nested/", "/dav/%E4%B8%AD/space%20dir/");
    WebDav::new(&config)
        .unwrap()
        .ensure_parent_collections()
        .unwrap();
    worker.join().unwrap();
}

#[test]
fn directory_discovery_validates_namespaces_and_xml() {
    assert!(is_collection(COLLECTION).unwrap());
    assert!(is_collection(
        r#"<multistatus xmlns="DAV:"><resourcetype><collection/></resourcetype></multistatus>"#
    )
    .unwrap());
    assert!(!is_collection(r#"<multistatus xmlns="DAV:"><resourcetype><x:collection xmlns:x="unrelated"/></resourcetype></multistatus>"#).unwrap());
    for xml in [
        "",
        "<html/>",
        r#"<d:multistatus xmlns:d="DAV:"><d:resourcetype><d:collection/>"#,
        "<!DOCTYPE x><x/>",
    ] {
        assert!(is_collection(xml).is_err());
    }
}

#[test]
fn read_only_requests_do_not_create_directories() {
    let (config, worker) = server(vec![(
        "GET /dav/new/nested/vault.keybox ",
        "404 Not Found",
        "",
    )]);
    assert!(WebDav::new(&config).unwrap().get().unwrap().is_none());
    worker.join().unwrap();
}

#[test]
fn a_remote_file_created_during_directory_setup_is_not_overwritten() {
    let (config, worker) = server(vec![
        ("PROPFIND /dav/new/nested/ ", "404 Not Found", ""),
        ("PROPFIND /dav/new/ ", "207 Multi-Status", COLLECTION),
        ("MKCOL /dav/new/nested/ ", "201 Created", ""),
        ("LOCK /dav/new/nested/vault.keybox ", "200 OK", ""),
        (
            "GET /dav/new/nested/vault.keybox ",
            "200 OK",
            "another encrypted vault",
        ),
        ("UNLOCK /dav/new/nested/vault.keybox ", "204 No Content", ""),
    ]);
    assert!(WebDav::new(&config)
        .unwrap()
        .put(b"encrypted fixture".to_vec(), None)
        .unwrap_err()
        .contains("发生变化"));
    worker.join().unwrap();
}

#[test]
fn folder_addresses_resolve_to_one_encrypted_vault_and_preserve_legacy_files() {
    let mut config = Dav {
        folder: true,
        url: "https://example.com/dav/Key%20Box".into(),
        username: String::new(),
        password: String::new(),
    };
    assert_eq!(
        endpoint(&config).unwrap().as_str(),
        "https://example.com/dav/Key%20Box/vault.keybox"
    );
    normalize(&mut config).unwrap();
    assert_eq!(config.url, "https://example.com/dav/Key%20Box/");
    assert_eq!(
        endpoint(&config).unwrap().as_str(),
        "https://example.com/dav/Key%20Box/vault.keybox"
    );
    config.folder = false;
    config.url = "https://example.com/dav/keybox".into();
    assert_eq!(
        endpoint(&config).unwrap().as_str(),
        "https://example.com/dav/keybox"
    );
    let legacy: Dav = serde_json::from_str(
        r#"{"url":"https://example.com/dav/keybox","username":"fixture","password":"fixture"}"#,
    )
    .unwrap();
    assert!(!legacy.folder);
    assert_eq!(
        endpoint(&legacy).unwrap().as_str(),
        "https://example.com/dav/keybox"
    );
}
