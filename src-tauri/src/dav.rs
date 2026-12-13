use crate::vault::{read_limited, Dav, Result};
use reqwest::{
    blocking::{Client, RequestBuilder},
    header, StatusCode, Url,
};
use std::time::Duration;

#[cfg(test)]
#[path = "dav_collection_tests.rs"]
mod collection_tests;

pub struct Remote {
    pub bytes: Vec<u8>,
    pub etag: Option<String>,
}

pub struct WebDav<'a> {
    client: Client,
    url: Url,
    config: &'a Dav,
}

impl<'a> WebDav<'a> {
    pub fn new(config: &'a Dav) -> Result<Self> {
        let url = endpoint(config)?;
        let loopback = matches!(url.host_str(), Some("127.0.0.1" | "[::1]" | "localhost"));
        let builder = Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .connect_timeout(Duration::from_secs(6))
            .timeout(Duration::from_secs(15));
        let client = if loopback {
            builder.no_proxy()
        } else {
            builder
        }
        .build()
        .map_err(|_| "无法初始化 WebDAV 客户端")?;
        Ok(Self {
            client,
            url,
            config,
        })
    }

    fn auth(&self, request: RequestBuilder) -> RequestBuilder {
        if self.config.username.is_empty() && self.config.password.is_empty() {
            return request;
        }
        request.basic_auth(&self.config.username, Some(&self.config.password))
    }

    pub fn get(&self) -> Result<Option<Remote>> {
        let response = self
            .auth(
                self.client
                    .get(self.url.clone())
                    .header(header::CACHE_CONTROL, "no-cache"),
            )
            .send()
            .map_err(network_error)?;
        match response.status() {
            StatusCode::NOT_FOUND => Ok(None),
            StatusCode::OK => {
                let etag = response
                    .headers()
                    .get(header::ETAG)
                    .and_then(|value| value.to_str().ok())
                    .filter(|tag| strong_etag(tag))
                    .map(str::to_owned);
                let bytes = read_limited(response)?;
                // LOCK on a missing resource can leave an empty placeholder after a crash.
                Ok((!bytes.is_empty()).then_some(Remote { bytes, etag }))
            }
            status => Err(status_error(status)),
        }
    }

    fn lock(&self) -> Result<reqwest::blocking::Response> {
        self.auth(self.client.request(reqwest::Method::from_bytes(b"LOCK").unwrap(), self.url.clone())
            .header(header::CONTENT_TYPE, "application/xml; charset=utf-8")
            .header("Depth", "0")
            .header("Timeout", "Second-120")
            .body(r#"<d:lockinfo xmlns:d="DAV:"><d:lockscope><d:exclusive/></d:lockscope><d:locktype><d:write/></d:locktype></d:lockinfo>"#))
            .send().map_err(network_error)
    }

    fn collection_exists(&self, url: &Url) -> Result<bool> {
        let response = self.auth(self.client.request(reqwest::Method::from_bytes(b"PROPFIND").unwrap(), url.clone())
            .header("Depth", "0")
            .header(header::CONTENT_TYPE, "application/xml; charset=utf-8")
            .body(r#"<d:propfind xmlns:d="DAV:"><d:prop><d:resourcetype/></d:prop></d:propfind>"#))
            .send().map_err(network_error)?;
        match response.status() {
            StatusCode::NOT_FOUND => Ok(false),
            StatusCode::MULTI_STATUS => {
                let bytes = read_limited(response)?;
                let xml =
                    std::str::from_utf8(&bytes).map_err(|_| "服务器返回的 WebDAV 目录信息无效")?;
                if is_collection(xml)? {
                    Ok(true)
                } else {
                    Err("远端父路径不是 WebDAV 文件夹，请检查文件地址".into())
                }
            }
            status => Err(status_error(status)),
        }
    }

    fn ensure_parent_collections(&self) -> Result<()> {
        let mut parent = self
            .url
            .join(".")
            .map_err(|_| "请输入完整的 WebDAV 文件地址")?;
        let mut missing = Vec::new();
        while !self.collection_exists(&parent)? {
            if parent.path() == "/" {
                return Err("WebDAV 根目录不存在，请检查服务器地址".into());
            }
            missing.push(parent.clone());
            parent = parent
                .join("..")
                .map_err(|_| "请输入完整的 WebDAV 文件地址")?;
        }
        for url in missing.into_iter().rev() {
            let response = self
                .auth(
                    self.client
                        .request(reqwest::Method::from_bytes(b"MKCOL").unwrap(), url.clone()),
                )
                .send()
                .map_err(network_error)?;
            match response.status() {
                StatusCode::CREATED => (),
                // Another client may have created the same folder since PROPFIND.
                StatusCode::METHOD_NOT_ALLOWED if self.collection_exists(&url)? => (),
                StatusCode::METHOD_NOT_ALLOWED | StatusCode::NOT_IMPLEMENTED => {
                    return Err(
                        "服务器无法创建 WebDAV 文件夹，请检查目录创建权限或手动创建父目录".into(),
                    )
                }
                status => return Err(status_error(status)),
            }
        }
        Ok(())
    }

    pub fn put(&self, bytes: Vec<u8>, remote: Option<&Remote>) -> Result<()> {
        // Some servers return 500 rather than 409 when LOCK's parent is missing.
        if remote.is_none()
            && self
                .url
                .join(".")
                .map_err(|_| "请输入完整的 WebDAV 文件地址")?
                .path()
                != "/"
        {
            self.ensure_parent_collections()?;
        }
        let mut response = self.lock()?;
        if matches!(
            response.status(),
            StatusCode::NOT_FOUND | StatusCode::CONFLICT
        ) {
            self.ensure_parent_collections()?;
            response = self.lock()?;
        }
        if matches!(
            response.status(),
            StatusCode::METHOD_NOT_ALLOWED | StatusCode::NOT_IMPLEMENTED
        ) {
            return Err("服务器不支持 WebDAV 独占写锁，无法安全上传".into());
        }
        if !matches!(response.status(), StatusCode::OK | StatusCode::CREATED) {
            return Err(status_error(response.status()));
        }
        let token = response
            .headers()
            .get("Lock-Token")
            .and_then(|value| value.to_str().ok())
            .filter(|value| valid_lock_token(value))
            .ok_or("服务器未返回有效的 WebDAV 写锁令牌")?
            .to_owned();
        let result = (|| {
            let current = self.get()?;
            if current.as_ref().map(|value| &value.bytes) != remote.map(|value| &value.bytes) {
                return Err("远端文件在同步期间发生变化，请重新同步".into());
            }
            let response = self
                .auth(
                    self.client
                        .put(self.url.clone())
                        .header(header::CONTENT_TYPE, "application/octet-stream")
                        .header("If", format!("({token})"))
                        .body(bytes),
                )
                .send()
                .map_err(network_error)?;
            match response.status() {
                StatusCode::OK | StatusCode::CREATED | StatusCode::NO_CONTENT => Ok(()),
                StatusCode::PRECONDITION_FAILED | StatusCode::CONFLICT => {
                    Err("远端文件在同步期间发生变化，请重新同步".into())
                }
                status => Err(status_error(status)),
            }
        })();
        // Always release the server lock, including rejected stale writes and HTTP errors.
        let unlock = self
            .auth(
                self.client
                    .request(
                        reqwest::Method::from_bytes(b"UNLOCK").unwrap(),
                        self.url.clone(),
                    )
                    .header("Lock-Token", &token),
            )
            .send()
            .map_err(network_error)
            .and_then(|response| {
                if response.status().is_success() {
                    Ok(())
                } else {
                    Err(status_error(response.status()))
                }
            });
        match (result, unlock) {
            (Err(error), _) => Err(error),
            (Ok(()), Err(_)) => Err("保险库已上传，但远端写锁释放失败，请稍后重新同步".into()),
            (Ok(()), Ok(())) => Ok(()),
        }
    }
}

pub fn normalize(config: &mut Dav) -> Result<()> {
    let file = endpoint(config)?;
    config.url = if config.folder {
        file.join(".").map_err(|_| "WebDAV 地址无效")?.to_string()
    } else {
        file.to_string()
    };
    Ok(())
}

fn endpoint(config: &Dav) -> Result<Url> {
    let mut url = Url::parse(config.url.trim()).map_err(|_| "请输入完整的 WebDAV 地址")?;
    let loopback = matches!(url.host_str(), Some("127.0.0.1" | "[::1]" | "localhost"));
    if !(url.scheme() == "https" || url.scheme() == "http" && loopback)
        || url.host_str().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return Err("请输入 HTTPS WebDAV 地址，凭据单独填写".into());
    }
    if config.folder {
        if !url.path().ends_with('/') {
            url.set_path(&format!("{}/", url.path()));
        }
        url.join("vault.keybox")
            .map_err(|_| "WebDAV 地址无效".into())
    } else if url.path().ends_with('/') {
        Err("旧版文件地址必须包含文件名，请改用文件夹地址".into())
    } else {
        Ok(url)
    }
}

fn is_collection(xml: &str) -> Result<bool> {
    use quick_xml::{
        events::Event,
        name::{Namespace, ResolveResult},
        reader::NsReader,
    };
    let mut reader = NsReader::from_str(xml);
    reader.config_mut().expand_empty_elements = true;
    let mut depth = 0;
    let mut roots = 0;
    let mut resource_depth = None;
    let mut collection = false;
    let invalid = || "服务器返回的 WebDAV 目录信息无效".to_string();
    loop {
        let (namespace, event) = reader.read_resolved_event().map_err(|_| invalid())?;
        let dav = namespace == ResolveResult::Bound(Namespace("DAV:"));
        match event {
            Event::Start(element) => {
                if depth == 0 {
                    roots += 1;
                    if roots != 1 || !dav || element.local_name().as_ref() != "multistatus" {
                        return Err(invalid());
                    }
                }
                depth += 1;
                if dav && element.local_name().as_ref() == "resourcetype" {
                    resource_depth = Some(depth);
                }
                if dav
                    && element.local_name().as_ref() == "collection"
                    && resource_depth == Some(depth - 1)
                {
                    collection = true;
                }
            }
            Event::End(_) => {
                if depth == 0 {
                    return Err(invalid());
                }
                if resource_depth == Some(depth) {
                    resource_depth = None;
                }
                depth -= 1;
            }
            Event::DocType(_) => return Err(invalid()),
            Event::Eof if depth == 0 && roots == 1 => return Ok(collection),
            Event::Eof => return Err(invalid()),
            _ => (),
        }
    }
}

fn valid_lock_token(value: &str) -> bool {
    value.len() > 2
        && value.starts_with('<')
        && value.ends_with('>')
        && !value[1..value.len() - 1]
            .chars()
            .any(|ch| ch.is_whitespace() || ch == '<' || ch == '>' || ch == '(' || ch == ')')
        && value[1..value.len() - 1]
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"-._~:/?#[]@!$&'*+,;=%".contains(&byte))
}

fn strong_etag(value: &str) -> bool {
    value.len() >= 2
        && value.starts_with('"')
        && value.ends_with('"')
        && value.as_bytes()[1..value.len() - 1]
            .iter()
            .all(|byte| *byte == 0x21 || (0x23..=0x7e).contains(byte))
}

fn network_error(error: reqwest::Error) -> String {
    if error.is_timeout() {
        "WebDAV 请求超时，请检查连接后重试".into()
    } else {
        "无法连接 WebDAV，请检查地址、网络与服务器证书".into()
    }
}

fn status_error(status: StatusCode) -> String {
    match status {
        StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => "WebDAV 身份验证失败或权限不足".into(),
        StatusCode::LOCKED => "WebDAV 文件已被服务器锁定".into(),
        _ => format!("WebDAV 请求失败（HTTP {}）", status.as_u16()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        io::{Read, Write},
        net::TcpListener,
        thread,
    };

    #[test]
    fn conditional_requests_protect_remote_file() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/vault.keybox", listener.local_addr().unwrap());
        let server = thread::spawn(move || {
            for (expected, response) in [
                (
                    "GET /vault.keybox",
                    "200 OK\r\nETag: \"rev1\"\r\nContent-Length: 3\r\n\r\nold",
                ),
                (
                    "LOCK /vault.keybox",
                    "200 OK\r\nLock-Token: <urn:uuid:fixture>\r\nContent-Length: 0\r\n\r\n",
                ),
                (
                    "GET /vault.keybox",
                    "200 OK\r\nETag: \"rev2\"\r\nContent-Length: 7\r\n\r\nchanged",
                ),
                (
                    "Lock-Token: <urn:uuid:fixture>",
                    "204 No Content\r\nContent-Length: 0\r\n\r\n",
                ),
                (
                    "LOCK /vault.keybox",
                    "201 Created\r\nLock-Token: <urn:uuid:fixture>\r\nContent-Length: 0\r\n\r\n",
                ),
                ("GET /vault.keybox", "200 OK\r\nContent-Length: 0\r\n\r\n"),
                (
                    "If: (<urn:uuid:fixture>)",
                    "201 Created\r\nContent-Length: 0\r\n\r\n",
                ),
                (
                    "UNLOCK /vault.keybox",
                    "204 No Content\r\nContent-Length: 0\r\n\r\n",
                ),
            ] {
                let (mut socket, _) = listener.accept().unwrap();
                socket
                    .set_read_timeout(Some(Duration::from_secs(5)))
                    .unwrap();
                let mut request = Vec::new();
                while !request.ends_with(b"\r\n\r\n") {
                    let mut byte = [0];
                    socket.read_exact(&mut byte).unwrap();
                    request.push(byte[0]);
                }
                let request = String::from_utf8(request).unwrap();
                assert!(request
                    .to_ascii_lowercase()
                    .contains(&expected.to_ascii_lowercase()));
                let body_len = request
                    .lines()
                    .find_map(|line| {
                        line.to_ascii_lowercase()
                            .strip_prefix("content-length: ")
                            .and_then(|len| len.parse::<usize>().ok())
                    })
                    .unwrap_or(0);
                socket.read_exact(&mut vec![0; body_len]).unwrap();
                socket
                    .write_all(format!("HTTP/1.1 {response}").as_bytes())
                    .unwrap();
            }
        });
        let config = Dav {
            folder: false,
            url,
            username: "test".into(),
            password: "test".into(),
        };
        let dav = WebDav::new(&config).unwrap();
        let remote = dav.get().unwrap().unwrap();
        assert_eq!(remote.bytes, b"old");
        assert!(dav
            .put(b"new".to_vec(), Some(&remote))
            .unwrap_err()
            .contains("发生变化"));
        dav.put(b"new".to_vec(), None).unwrap();
        server.join().unwrap();
    }

    #[test]
    fn rejects_unsupported_lock_and_invalid_tokens() {
        for token in [
            "",
            "<>",
            "<urn:uuid:a> <urn:uuid:b>",
            "<urn:uuid:a)>",
            "token",
        ] {
            assert!(!valid_lock_token(token), "invalid token accepted: {token}");
        }
        assert!(valid_lock_token("<urn:uuid:fixture>"));
        assert!(valid_lock_token("<176000000000000001>"));
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let config = Dav {
            folder: false,
            url: format!("http://{}/vault.keybox", listener.local_addr().unwrap()),
            username: String::new(),
            password: String::new(),
        };
        let server = thread::spawn(move || {
            let (mut socket, _) = listener.accept().unwrap();
            let mut bytes = [0; 2048];
            let count = socket.read(&mut bytes).unwrap();
            assert!(String::from_utf8_lossy(&bytes[..count]).starts_with("LOCK "));
            socket.write_all(b"HTTP/1.1 405 Method Not Allowed\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").unwrap();
        });
        assert!(WebDav::new(&config)
            .unwrap()
            .put(b"new".to_vec(), None)
            .unwrap_err()
            .contains("不支持"));
        server.join().unwrap();
    }
}
