use directories::BaseDirs;
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use thiserror::Error;

pub const APP_SLUG: &str = "keybox";
pub const APP_IDENTIFIER: &str = "zzjun4ai.keybox.desktop";

#[derive(Debug, Error)]
pub enum PathError {
    #[error("路径解析失败: {0}")]
    Resolve(String),
    #[error("文件系统错误: {0}")]
    Io(#[from] std::io::Error),
}

/// 跨应用统一目录管理器（严格使用 zzjun4ai.<app>.desktop 命名空间）
#[derive(Debug, Clone)]
pub struct AppPaths {
    pub app_id: String,
    /// 核心数据根目录（Windows: %APPDATA%\zzjun4ai.keybox.desktop，保持与现有 vault.keybox 100% 兼容）
    pub root_dir: PathBuf,
    pub config_dir: PathBuf,
    pub themes_dir: PathBuf,
    pub state_dir: PathBuf,
    pub cache_dir: PathBuf,
    pub logs_dir: PathBuf,
    pub updates_dir: PathBuf,
    pub is_portable: bool,
}

impl AppPaths {
    pub fn resolve(app_slug: &str) -> Result<Self, PathError> {
        let slug = app_slug.trim().to_ascii_lowercase();
        if slug.is_empty() || !slug.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
            return Err(PathError::Resolve(format!("非法的应用短名: {app_slug}")));
        }
        let app_id = format!("zzjun4ai.{slug}.desktop");

        // 1. 环境变量覆盖（自动化测试 / 隔离运行）
        if let Ok(custom_home) = std::env::var("ZZJUN4AI_APP_HOME") {
            let trimmed = custom_home.trim();
            if !trimmed.is_empty() {
                let root = PathBuf::from(trimmed).join(&app_id);
                return Self::from_unified_root(app_id, root, true);
            }
        }

        // 2. 便携模式检测
        if let Ok(exe_path) = std::env::current_exe() {
            if let Some(exe_dir) = exe_path.parent() {
                let portable_flag = exe_dir.join("portable.flag");
                let portable_root = exe_dir.join(&app_id);
                if portable_flag.exists() || portable_root.exists() {
                    return Self::from_unified_root(app_id, portable_root, true);
                }
            }
        }

        // 3. 系统原生 BaseDirs + 字面目录名 zzjun4ai.<app>.desktop
        let base_dirs = BaseDirs::new()
            .ok_or_else(|| PathError::Resolve("无法获取操作系统用户目录".to_string()))?;

        #[cfg(target_os = "windows")]
        let (root_dir, local_root) = (
            base_dirs.config_dir().join(&app_id), // %APPDATA%\zzjun4ai.keybox.desktop
            base_dirs.cache_dir().join(&app_id),  // %LOCALAPPDATA%\zzjun4ai.keybox.desktop
        );

        #[cfg(target_os = "macos")]
        let (root_dir, local_root) = (
            base_dirs.data_dir().join(&app_id),  // ~/Library/Application Support/zzjun4ai.keybox.desktop
            base_dirs.cache_dir().join(&app_id), // ~/Library/Caches/zzjun4ai.keybox.desktop
        );

        #[cfg(all(unix, not(target_os = "macos")))]
        let (root_dir, local_root) = (
            base_dirs.data_dir().join(&app_id),  // ~/.local/share/zzjun4ai.keybox.desktop
            base_dirs.cache_dir().join(&app_id), // ~/.cache/zzjun4ai.keybox.desktop
        );

        let paths = Self {
            app_id,
            config_dir: root_dir.join("config"),
            themes_dir: root_dir.join("themes"),
            state_dir: root_dir.join("state"),
            cache_dir: local_root.join("cache"),
            logs_dir: local_root.join("logs"),
            updates_dir: local_root.join("updates"),
            root_dir,
            is_portable: false,
        };
        paths.ensure_dirs()?;
        Ok(paths)
    }

    pub fn from_unified_root(
        app_id: String,
        root: PathBuf,
        is_portable: bool,
    ) -> Result<Self, PathError> {
        let paths = Self {
            app_id,
            config_dir: root.join("config"),
            themes_dir: root.join("themes"),
            state_dir: root.join("state"),
            cache_dir: root.join("cache"),
            logs_dir: root.join("logs"),
            updates_dir: root.join("updates"),
            root_dir: root,
            is_portable,
        };
        paths.ensure_dirs()?;
        Ok(paths)
    }

    pub fn ensure_dirs(&self) -> Result<(), PathError> {
        for dir in [
            &self.root_dir,
            &self.config_dir,
            &self.themes_dir,
            &self.state_dir,
            &self.cache_dir,
            &self.logs_dir,
            &self.updates_dir.join("staging"),
            &self.updates_dir.join("backup"),
        ] {
            fs::create_dir_all(dir)?;
        }
        Ok(())
    }

    pub fn updater_file(&self) -> PathBuf {
        self.config_dir.join("updater.toml")
    }

    pub fn window_state_file(&self) -> PathBuf {
        self.state_dir.join("window.json")
    }

    pub fn updates_staging_dir(&self) -> PathBuf {
        self.updates_dir.join("staging")
    }

    pub fn updates_backup_dir(&self) -> PathBuf {
        self.updates_dir.join("backup")
    }
}

/// 原子写入：先写同目录临时文件并 fsync，再 rename 覆盖目标，防止断电损坏配置
pub fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), PathError> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let tmp_name = format!(
        ".{}.tmp.{}",
        path.file_name().and_then(|n| n.to_str()).unwrap_or("file"),
        std::process::id()
    );
    let tmp_path = path.with_file_name(tmp_name);

    {
        let mut file = fs::File::create(&tmp_path)?;
        file.write_all(bytes)?;
        file.sync_all()?;
    }
    // Windows 上 rename 覆盖已存在文件可能报错，先尝试 rename，失败则移除旧文件后重试
    if let Err(err) = fs::rename(&tmp_path, path) {
        if path.exists() {
            let _ = fs::remove_file(path);
            fs::rename(&tmp_path, path)?;
        } else {
            let _ = fs::remove_file(&tmp_path);
            return Err(err.into());
        }
    }
    Ok(())
}

/// 窗口状态持久化（state/window.json，不参与云同步）
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct WindowState {
    pub width: f32,
    pub height: f32,
    pub maximized: bool,
}

impl Default for WindowState {
    fn default() -> Self {
        Self {
            width: 1200.0,
            height: 780.0,
            maximized: false,
        }
    }
}

impl WindowState {
    pub fn load(path: &Path) -> Self {
        fs::read_to_string(path)
            .ok()
            .and_then(|raw| serde_json::from_str::<Self>(&raw).ok())
            .map(Self::clamped)
            .unwrap_or_default()
    }

    pub fn save(&self, path: &Path) {
        if let Ok(json) = serde_json::to_vec_pretty(&self.clamped()) {
            let _ = write_atomic(path, &json);
        }
    }

    pub fn clamped(self) -> Self {
        Self {
            width: self.width.clamp(760.0, 3840.0),
            height: self.height.clamp(520.0, 2160.0),
            maximized: self.maximized,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unified_root_creates_all_standard_subdirs_and_atomic_writes() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join(APP_IDENTIFIER);
        let paths = AppPaths::from_unified_root(APP_IDENTIFIER.to_string(), root.clone(), true)
            .unwrap();
        assert!(paths.config_dir.is_dir());
        assert!(paths.themes_dir.is_dir());
        assert!(paths.state_dir.is_dir());
        assert!(paths.cache_dir.is_dir());
        assert!(paths.logs_dir.is_dir());
        assert!(paths.updates_staging_dir().is_dir());
        assert!(paths.updates_backup_dir().is_dir());

        let target = paths.config_dir.join("test.toml");
        write_atomic(&target, b"v1").unwrap();
        write_atomic(&target, b"v2").unwrap();
        assert_eq!(fs::read(&target).unwrap(), b"v2");
    }

    #[test]
    fn window_state_roundtrip_and_clamps() {
        let temp = tempfile::tempdir().unwrap();
        let file = temp.path().join("window.json");
        let state = WindowState {
            width: 300.0,
            height: 9999.0,
            maximized: true,
        };
        state.save(&file);
        let loaded = WindowState::load(&file);
        assert_eq!(loaded.width, 760.0);
        assert_eq!(loaded.height, 2160.0);
        assert!(loaded.maximized);
    }
}
