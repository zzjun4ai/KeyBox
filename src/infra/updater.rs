use crate::infra::paths::write_atomic;
use futures_util::StreamExt;
use reqwest::header::{ETAG, IF_NONE_MATCH, USER_AGENT};
use semver::Version;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::fs;
use std::path::Path;
use thiserror::Error;
use tokio::io::AsyncWriteExt;

pub const DEFAULT_GITHUB_OWNER: &str = "zzjun4ai";
pub const DEFAULT_GITHUB_REPO: &str = "KeyBox";

#[derive(Debug, Error)]
pub enum UpdateError {
    #[error("更新配置错误: {0}")]
    Config(String),
    #[error("网络请求失败: {0}")]
    Network(#[from] reqwest::Error),
    #[error("文件读写失败: {0}")]
    Io(#[from] std::io::Error),
    #[error("更新检查或安装失败: {0}")]
    Update(String),
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum UpdateChannel {
    #[default]
    Stable,
    Beta,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdaterConfig {
    #[serde(default = "default_schema_version")]
    pub schema_version: u32,
    #[serde(default = "default_true")]
    pub auto_check: bool,
    #[serde(default)]
    pub channel: UpdateChannel,
    #[serde(default)]
    pub mirror_prefix: Option<String>,
    #[serde(default)]
    pub skipped_versions: Vec<String>,
    #[serde(default)]
    pub last_etag: Option<String>,
}

fn default_schema_version() -> u32 {
    1
}

fn default_true() -> bool {
    true
}

impl Default for UpdaterConfig {
    fn default() -> Self {
        Self {
            schema_version: 1,
            auto_check: true,
            channel: UpdateChannel::Stable,
            mirror_prefix: None,
            skipped_versions: Vec::new(),
            last_etag: None,
        }
    }
}

impl UpdaterConfig {
    pub fn load(path: &Path) -> Self {
        fs::read_to_string(path)
            .ok()
            .and_then(|raw| toml::from_str(&raw).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, path: &Path) -> Result<(), UpdateError> {
        let content =
            toml::to_string_pretty(self).map_err(|e| UpdateError::Config(e.to_string()))?;
        write_atomic(path, content.as_bytes()).map_err(|e| UpdateError::Config(e.to_string()))
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct GhRelease {
    pub tag_name: String,
    pub name: Option<String>,
    pub body: Option<String>,
    pub prerelease: bool,
    pub draft: bool,
    pub assets: Vec<GhAsset>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct GhAsset {
    pub name: String,
    pub browser_download_url: String,
    pub size: u64,
}

#[allow(dead_code)]
#[derive(Debug, Clone, Deserialize)]
pub struct ReleaseManifest {
    pub schema_version: u32,
    pub app_id: String,
    pub version: String,
    pub channel: String,
    #[serde(default)]
    pub notes_markdown: String,
    #[serde(default)]
    pub components: Vec<ManifestComponent>,
}

#[allow(dead_code)]
#[derive(Debug, Clone, Deserialize)]
pub struct ManifestComponent {
    pub id: String,
    pub label: String,
    #[serde(default)]
    pub required: bool,
    #[serde(default)]
    pub default_checked: bool,
    pub version: String,
    #[serde(default)]
    pub install_subdir: Option<String>,
    #[serde(default)]
    pub targets: HashMap<String, ManifestAsset>,
    #[serde(default)]
    pub asset: Option<ManifestAsset>,
}

#[allow(dead_code)]
#[derive(Debug, Clone, Deserialize)]
pub struct ManifestAsset {
    pub url: String,
    pub size_bytes: u64,
    pub sha256: String,
}

#[derive(Debug, Clone)]
pub enum CheckResult {
    NotModified,
    UpToDate,
    Available(Vec<GhRelease>, Option<String>),
}

/// 当前构建的目标平台三元组
pub fn current_target_triple() -> &'static str {
    #[cfg(all(target_os = "windows", target_arch = "x86_64"))]
    {
        "x86_64-pc-windows-msvc"
    }
    #[cfg(all(target_os = "windows", target_arch = "aarch64"))]
    {
        "aarch64-pc-windows-msvc"
    }
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    {
        "aarch64-apple-darwin"
    }
    #[cfg(all(target_os = "macos", target_arch = "x86_64"))]
    {
        "x86_64-apple-darwin"
    }
    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    {
        "x86_64-unknown-linux-gnu"
    }
    #[cfg(not(any(
        all(target_os = "windows", target_arch = "x86_64"),
        all(target_os = "windows", target_arch = "aarch64"),
        all(target_os = "macos", target_arch = "aarch64"),
        all(target_os = "macos", target_arch = "x86_64"),
        all(target_os = "linux", target_arch = "x86_64"),
    )))]
    {
        "unknown"
    }
}

/// 纯函数过滤候选 Release（支持频道、跳过版本与语义版本比较）
pub fn filter_candidate_releases(
    releases: Vec<GhRelease>,
    current_version: &str,
    cfg: &UpdaterConfig,
) -> Result<Vec<GhRelease>, UpdateError> {
    let current = Version::parse(current_version.trim_start_matches('v'))
        .map_err(|e| UpdateError::Update(format!("本地版本号无效: {e}")))?;

    Ok(releases
        .into_iter()
        .filter(|r| !r.draft)
        .filter(|r| cfg.channel == UpdateChannel::Beta || !r.prerelease)
        .filter(|r| !cfg.skipped_versions.contains(&r.tag_name))
        .filter(|r| {
            Version::parse(r.tag_name.trim_start_matches('v'))
                .map(|v| v > current)
                .unwrap_or(false)
        })
        .collect())
}

/// 检查 GitHub Releases（携带 ETag 条件请求节省 API 配额）
pub async fn fetch_candidate_releases(
    owner: &str,
    repo: &str,
    current_version: &str,
    cfg: &UpdaterConfig,
) -> Result<CheckResult, UpdateError> {
    let url = format!("https://api.github.com/repos/{owner}/{repo}/releases?per_page=10");
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(15))
        .build()?;

    let mut req = client.get(url).header(
        USER_AGENT,
        format!("zzjun4ai-{repo}-updater/{current_version}"),
    );

    if let Some(etag) = &cfg.last_etag {
        req = req.header(IF_NONE_MATCH, etag);
    }

    let resp = req.send().await?;
    if resp.status() == reqwest::StatusCode::NOT_MODIFIED {
        return Ok(CheckResult::NotModified);
    }
    if !resp.status().is_success() {
        return Err(UpdateError::Update(format!(
            "GitHub API 返回 HTTP {}",
            resp.status()
        )));
    }

    let new_etag = resp
        .headers()
        .get(ETAG)
        .and_then(|v| v.to_str().ok())
        .map(ToOwned::to_owned);

    let releases: Vec<GhRelease> = resp.json().await?;
    let candidates = filter_candidate_releases(releases, current_version, cfg)?;

    if candidates.is_empty() {
        Ok(CheckResult::UpToDate)
    } else {
        Ok(CheckResult::Available(candidates, new_etag))
    }
}

/// 为当前平台匹配 Release 资产（当未附带 release-manifest.json 时的自动回退策略）
pub fn match_platform_asset(release: &GhRelease) -> Option<&GhAsset> {
    let triple = current_target_triple();
    release
        .assets
        .iter()
        .find(|a| a.name.contains(triple) && !a.name.ends_with(".sha256"))
        .or_else(|| {
            #[cfg(target_os = "windows")]
            {
                release
                    .assets
                    .iter()
                    .find(|a| a.name.ends_with(".exe") || a.name.ends_with(".zip"))
            }
            #[cfg(not(target_os = "windows"))]
            {
                release
                    .assets
                    .iter()
                    .find(|a| a.name.ends_with(".tar.gz"))
            }
        })
}

/// 改写下载镜像 URL
pub fn apply_mirror(raw_url: &str, mirror_prefix: Option<&str>) -> String {
    match mirror_prefix.map(str::trim).filter(|p| !p.is_empty()) {
        Some(prefix) => {
            if prefix.ends_with('/') {
                format!("{prefix}{raw_url}")
            } else {
                format!("{prefix}/{raw_url}")
            }
        }
        None => raw_url.to_string(),
    }
}

/// 流式下载资产并强制校验 SHA-256（若镜像失败自动回退直连）
pub async fn download_and_verify(
    raw_url: &str,
    mirror_prefix: Option<&str>,
    dest_path: &Path,
    expected_sha256: Option<&str>,
    on_progress: impl Fn(u64, u64) + Send,
) -> Result<String, UpdateError> {
    let client = reqwest::Client::builder()
        .connect_timeout(std::time::Duration::from_secs(10))
        .build()?;

    let primary_url = apply_mirror(raw_url, mirror_prefix);
    let resp = match client.get(&primary_url).send().await {
        Ok(r) if r.status().is_success() => r,
        _ if primary_url != raw_url => {
            let fallback = client.get(raw_url).send().await?;
            if !fallback.status().is_success() {
                return Err(UpdateError::Update(format!(
                    "下载失败 HTTP {}",
                    fallback.status()
                )));
            }
            fallback
        }
        Ok(r) => {
            return Err(UpdateError::Update(format!("下载失败 HTTP {}", r.status())));
        }
        Err(e) => return Err(UpdateError::Network(e)),
    };

    let total = resp.content_length().unwrap_or(0);
    let mut file = tokio::fs::File::create(dest_path).await?;
    let mut hasher = Sha256::new();
    let mut downloaded: u64 = 0;
    let mut stream = resp.bytes_stream();

    while let Some(chunk) = stream.next().await {
        let bytes = chunk?;
        hasher.update(&bytes);
        file.write_all(&bytes).await?;
        downloaded += bytes.len() as u64;
        on_progress(downloaded, total);
    }
    file.flush().await?;

    let actual_sha256 = format!("{:x}", hasher.finalize());
    if let Some(expected) = expected_sha256.map(str::trim).filter(|s| !s.is_empty()) {
        if !actual_sha256.eq_ignore_ascii_case(expected) {
            let _ = tokio::fs::remove_file(dest_path).await;
            return Err(UpdateError::Update(format!(
                "SHA-256 校验不匹配（期望 {expected}，实际 {actual_sha256}）"
            )));
        }
    }
    Ok(actual_sha256)
}

/// 跨平台安全替换当前正在运行的可执行文件（兼容 Windows 文件锁）
pub fn apply_binary_update(new_exe_path: &Path, backup_dir: &Path) -> Result<(), UpdateError> {
    let current_exe = std::env::current_exe()
        .map_err(|e| UpdateError::Update(format!("无法定位当前可执行文件: {e}")))?;
    let _ = fs::create_dir_all(backup_dir);
    let backup_path = backup_dir.join(
        current_exe
            .file_name()
            .unwrap_or_else(|| std::ffi::OsStr::new("keybox.bak")),
    );
    let _ = fs::copy(&current_exe, &backup_path);

    self_replace::self_replace(new_exe_path)
        .map_err(|e| UpdateError::Update(format!("自替换二进制失败: {e}")))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_release(tag: &str, prerelease: bool, draft: bool) -> GhRelease {
        GhRelease {
            tag_name: tag.to_string(),
            name: Some(tag.to_string()),
            body: Some("notes".to_string()),
            prerelease,
            draft,
            assets: vec![GhAsset {
                name: format!("keybox-{tag}-x86_64-pc-windows-msvc.zip"),
                browser_download_url: format!("https://example.com/{tag}.zip"),
                size: 1024,
            }],
        }
    }

    #[test]
    fn filters_releases_by_channel_semver_and_skipped() {
        let releases = vec![
            sample_release("v0.2.0", false, false),
            sample_release("v0.2.1", false, false),
            sample_release("v0.3.0-beta.1", true, false),
            sample_release("v0.3.0", false, false),
            sample_release("v0.4.0", false, true),
        ];

        let mut cfg = UpdaterConfig::default();
        let stable = filter_candidate_releases(releases.clone(), "0.2.1", &cfg).unwrap();
        assert_eq!(stable.len(), 1);
        assert_eq!(stable[0].tag_name, "v0.3.0");

        cfg.channel = UpdateChannel::Beta;
        cfg.skipped_versions.push("v0.3.0".to_string());
        let beta = filter_candidate_releases(releases, "0.2.1", &cfg).unwrap();
        assert_eq!(beta.len(), 1);
        assert_eq!(beta[0].tag_name, "v0.3.0-beta.1");
    }

    #[test]
    fn config_roundtrip_and_mirror_rewrite() {
        let temp = tempfile::tempdir().unwrap();
        let file = temp.path().join("updater.toml");
        let cfg = UpdaterConfig {
            channel: UpdateChannel::Beta,
            mirror_prefix: Some("https://mirror.example.com".to_string()),
            skipped_versions: vec!["v0.2.2".to_string()],
            ..Default::default()
        };
        cfg.save(&file).unwrap();
        let loaded = UpdaterConfig::load(&file);
        assert_eq!(loaded.channel, UpdateChannel::Beta);
        assert_eq!(loaded.skipped_versions, vec!["v0.2.2"]);
        assert_eq!(
            apply_mirror(
                "https://github.com/a/b.zip",
                loaded.mirror_prefix.as_deref()
            ),
            "https://mirror.example.com/https://github.com/a/b.zip"
        );
    }
}
