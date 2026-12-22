use crate::dav::{self, WebDav};
use crate::migration;
use crate::vault::{self, Dav, Entry, Key, Result, Settings, Vault, SETTINGS_MAGIC, VAULT_MAGIC};
use rand::{rngs::OsRng, seq::SliceRandom};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File, OpenOptions},
    path::{Path, PathBuf},
    sync::{Mutex, MutexGuard},
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use totp_rs::{Algorithm, Secret, TOTP};
use uuid::Uuid;
use zeroize::Zeroizing;

#[allow(dead_code)]
pub const APP_IDENTIFIER: &str = "zzjun4ai.keybox.desktop";

pub struct Session {
    pub id: Uuid,
    pub key: Key,
    pub vault: Vault,
}

pub struct Store {
    pub dir: PathBuf,
    pub session: Mutex<Option<Session>>,
    pub sync: Mutex<()>,
    pub _file_lock: File,
}

impl Store {
    #[allow(dead_code)]
    pub fn open_default() -> std::result::Result<Self, String> {
        let paths = crate::infra::paths::AppPaths::resolve(crate::infra::paths::APP_SLUG)
            .map_err(|e| e.to_string())?;
        Self::open_in(paths.root_dir)
    }

    pub fn open_in(dir: PathBuf) -> std::result::Result<Self, String> {
        fs::create_dir_all(&dir).map_err(|_| "无法创建应用数据目录".to_owned())?;
        let file = OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(dir.join("instance.lock"))
            .map_err(|_| "无法打开实例锁文件".to_owned())?;
        fs2::FileExt::try_lock_exclusive(&file)
            .map_err(|_| "KeyBox 已在运行或无法锁定数据目录".to_owned())?;
        migration::migrate_legacy(&dir).map_err(|err| err.to_string())?;
        Ok(Self {
            dir,
            session: Mutex::new(None),
            sync: Mutex::new(()),
            _file_lock: file,
        })
    }

    pub fn data_dir(&self) -> &Path {
        &self.dir
    }

    pub fn vault(&self) -> PathBuf {
        self.dir.join("vault.keybox")
    }

    pub fn settings(&self) -> PathBuf {
        self.dir.join("webdav.keybox")
    }

    pub fn session(&self) -> Result<MutexGuard<'_, Option<Session>>> {
        self.session.lock().map_err(|_| "保险库状态不可用".into())
    }

    pub fn active_session(&self, id: Uuid) -> Result<MutexGuard<'_, Option<Session>>> {
        let session = self.session()?;
        if unlocked(&session)?.id != id {
            return Err("保险库会话已变化，请重新同步".into());
        }
        Ok(session)
    }

    pub fn clear_orphan_settings(&self) -> Result<()> {
        if !exists(&self.vault())? && exists(&self.settings())? {
            fs::remove_file(self.settings()).map_err(|_| "无法清理未完成恢复的同步设置")?;
        }
        Ok(())
    }

    pub fn load_settings(&self, key: &Key) -> Result<Option<Settings>> {
        let path = self.settings();
        if !exists(&path)? {
            return Ok(None);
        }
        key.open(SETTINGS_MAGIC, &vault::read(&path)?).map(Some)
    }

    pub fn save_settings(&self, key: &Key, settings: &Settings) -> Result<()> {
        vault::write(&self.settings(), &key.seal(SETTINGS_MAGIC, settings)?)
    }

    pub fn vault_exists(&self) -> Result<bool> {
        exists(&self.vault())
    }

    pub fn open_vault(&self, password: String, create: bool) -> Result<Vec<Summary>> {
        let password = Zeroizing::new(password);
        open_store(self, &password, create)
    }

    pub fn lock_vault(&self) -> Result<()> {
        *self.session()? = None;
        Ok(())
    }

    pub fn entry(&self, id: Uuid) -> Result<Entry> {
        let session = self.session()?;
        unlocked(&session)?
            .vault
            .entries
            .iter()
            .find(|entry| entry.id == id)
            .cloned()
            .ok_or_else(|| "条目已不存在".into())
    }

    pub fn save_entry(&self, mut value: Entry) -> Result<Vec<Summary>> {
        value.title = value.title.trim().to_owned();
        if value.title.is_empty() || value.title.chars().count() > 160 {
            return Err("条目名称需要 1 至 160 个字符".into());
        }
        if value
            .fields
            .iter()
            .any(|field| field.label.trim().is_empty())
        {
            return Err("请填写所有自定义字段的名称".into());
        }
        value.updated_at = timestamp();
        mutate(self, |vault| {
            if let Some(existing) = vault.entries.iter_mut().find(|entry| entry.id == value.id) {
                *existing = value;
            } else {
                vault.entries.push(value);
            }
            Ok(())
        })
    }

    pub fn remove_entry(&self, id: Uuid) -> Result<Vec<Summary>> {
        mutate(self, |vault| {
            let index = vault
                .entries
                .iter()
                .position(|entry| entry.id == id)
                .ok_or("条目已不存在")?;
            vault.entries.remove(index);
            Ok(())
        })
    }

    pub fn generate_password(&self, length: usize, symbols: bool) -> Result<String> {
        let session = self.session()?;
        unlocked(&session)?;
        if !(12..=128).contains(&length) {
            return Err("长度需要在 12 至 128 之间".into());
        }
        let mut groups: Vec<&[u8]> = vec![
            b"abcdefghijkmnopqrstuvwxyz",
            b"ABCDEFGHJKLMNPQRSTUVWXYZ",
            b"23456789",
        ];
        if symbols {
            groups.push(b"!@#$%^&*_-+=?");
        }
        let mut random = OsRng;
        let alphabet = groups.concat();
        let mut output: Vec<u8> = groups
            .iter()
            .map(|group| *group.choose(&mut random).unwrap())
            .collect();
        output.extend((output.len()..length).map(|_| *alphabet.choose(&mut random).unwrap()));
        output.shuffle(&mut random);
        String::from_utf8(output).map_err(|_| "无法生成密码".into())
    }

    pub fn totp(&self, id: Uuid) -> Result<String> {
        current_code(self, id)
    }

    pub fn copy_value(&self, value: String, secret: bool) -> Result<()> {
        let session = self.session()?;
        unlocked(&session)?;
        let value = Zeroizing::new(value);
        let mut clipboard = arboard::Clipboard::new().map_err(|_| "无法访问剪贴板")?;
        let setter = clipboard.set();
        #[cfg(windows)]
        let setter = {
            use arboard::SetExtWindows;
            if secret {
                setter.exclude_from_history().exclude_from_cloud()
            } else {
                setter
            }
        };
        setter.text(value.as_str()).map_err(|_| "无法写入剪贴板")?;
        if secret {
            let digest = hash(value.as_bytes());
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_secs(30));
                if let Ok(mut clipboard) = arboard::Clipboard::new() {
                    if let Ok(current) = clipboard.get_text() {
                        if hash(Zeroizing::new(current).as_bytes()) == digest {
                            let _ = clipboard.clear();
                        }
                    }
                }
            });
        }
        Ok(())
    }

    pub fn dav_config(&self) -> Result<Option<DavView>> {
        let session = self.session()?;
        let session = unlocked(&session)?;
        Ok(self.load_settings(&session.key)?.map(|settings| DavView {
            url: settings.dav.url.clone(),
            username: settings.dav.username.clone(),
            has_password: !settings.dav.password.is_empty(),
            folder: settings.dav.folder,
            auto_sync: settings.auto_sync,
        }))
    }

    pub fn save_dav_config(&self, dav: Dav, keep_password: bool, auto_sync: bool) -> Result<()> {
        save_config(self, dav, keep_password, auto_sync)
    }

    pub fn auto_sync_dav(&self) -> Result<Option<SyncResult>> {
        auto_sync_saved(self)
    }

    pub fn test_dav(&self, dav: Dav, keep_password: bool) -> Result<String> {
        test_connection(self, dav, keep_password)
    }

    pub fn sync_dav(
        &self,
        dav: Dav,
        keep_password: bool,
        resolution: Option<Resolution>,
    ) -> Result<SyncResult> {
        sync_store(self, dav, keep_password, resolution)
    }

    pub fn restore_dav(&self, dav: Dav, password: String) -> Result<Vec<Summary>> {
        let password = Zeroizing::new(password);
        restore_store(self, dav, &password)
    }

    pub fn connect_remote(
        &self,
        dav: Dav,
        keep_password: bool,
        password: String,
        auto_sync: bool,
        confirmed: bool,
    ) -> Result<SyncResult> {
        let password = Zeroizing::new(password);
        connect_store(self, dav, keep_password, &password, auto_sync, confirmed)
    }
}

pub fn exists(path: &Path) -> Result<bool> {
    path.try_exists().map_err(|_| "无法访问本地保险库".into())
}

pub fn unlocked(session: &Option<Session>) -> Result<&Session> {
    session.as_ref().ok_or_else(|| "请先解锁保险库".into())
}

pub fn timestamp() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Summary {
    pub id: Uuid,
    pub title: String,
    pub kind: String,
    pub subtitle: String,
    pub tags: Vec<String>,
    pub favorite: bool,
    pub icon: Option<String>,
}

pub fn summaries(vault: &Vault) -> Vec<Summary> {
    let mut entries: Vec<_> = vault
        .entries
        .iter()
        .map(|entry| Summary {
            id: entry.id,
            title: entry.title.clone(),
            kind: entry.kind.clone(),
            subtitle: entry
                .fields
                .iter()
                .find(|f| !f.secret && !f.value.is_empty())
                .map(|f| f.value.chars().take(160).collect())
                .unwrap_or_default(),
            tags: entry.tags.clone(),
            favorite: entry.favorite,
            icon: crate::icons::resolve_entry_icon(entry),
        })
        .collect();
    entries.sort_by_cached_key(|entry| entry.title.to_lowercase());
    entries
}

pub fn open_store(store: &Store, password: &str, create: bool) -> Result<Vec<Summary>> {
    let mut session = store.session()?;
    let path = store.vault();
    let (key, vault) = if create {
        if exists(&path)? {
            return Err("保险库已存在".into());
        }
        let key = Key::create(password)?;
        store.clear_orphan_settings()?;
        let vault = Vault {
            id: Uuid::new_v4(),
            entries: Vec::new(),
        };
        vault::write(&path, &key.seal(VAULT_MAGIC, &vault)?)?;
        (key, vault)
    } else {
        let bytes = vault::read(&path)?;
        let key = Key::derive(password, vault::salt(VAULT_MAGIC, &bytes)?)?;
        let vault = key.open(VAULT_MAGIC, &bytes)?;
        (key, vault)
    };
    let list = summaries(&vault);
    *session = Some(Session {
        id: Uuid::new_v4(),
        key,
        vault,
    });
    Ok(list)
}

pub fn mutate(
    store: &Store,
    change: impl FnOnce(&mut Vault) -> Result<()>,
) -> Result<Vec<Summary>> {
    let mut session = store.session()?;
    let session = session.as_mut().ok_or("请先解锁保险库")?;
    let mut vault = session.vault.clone();
    change(&mut vault)?;
    vault::write(&store.vault(), &session.key.seal(VAULT_MAGIC, &vault)?)?;
    session.vault = vault;
    Ok(summaries(&session.vault))
}

pub fn current_code(store: &Store, id: Uuid) -> Result<String> {
    let session = store.session()?;
    let value = unlocked(&session)?
        .vault
        .entries
        .iter()
        .find(|entry| entry.id == id)
        .and_then(|entry| entry.fields.iter().find(|f| f.label == "TOTP 密钥"))
        .ok_or("条目缺少 TOTP 密钥")?;
    let input = Zeroizing::new(
        value
            .value
            .split_whitespace()
            .collect::<String>()
            .to_ascii_uppercase(),
    );
    let bytes = Secret::Encoded(input.to_string())
        .to_bytes()
        .map_err(|_| "TOTP 密钥需使用 Base32 编码")?;
    let totp =
        TOTP::new(Algorithm::SHA1, 6, 1, 30, bytes).map_err(|_| "TOTP 密钥至少需要 128 位")?;
    totp.generate_current()
        .map_err(|_| "无法读取系统时间".into())
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DavView {
    pub url: String,
    pub username: String,
    pub has_password: bool,
    pub folder: bool,
    pub auto_sync: bool,
}

pub fn hash(bytes: &[u8]) -> [u8; 32] {
    Sha256::digest(bytes).into()
}

pub fn settings_for(
    store: &Store,
    key: &Key,
    mut dav: Dav,
    keep_password: bool,
) -> Result<Settings> {
    dav::normalize(&mut dav)?;
    let previous = store.load_settings(key)?.filter(|old| {
        old.dav.url == dav.url && old.dav.folder == dav.folder && old.dav.username == dav.username
    });
    if keep_password && dav.password.is_empty() {
        if let Some(old) = previous
            .as_ref()
            .filter(|old| old.dav.username == dav.username)
        {
            dav.password = old.dav.password.clone();
        }
    }
    Ok(Settings {
        auto_sync: previous.as_ref().is_some_and(|old| old.auto_sync),
        dav,
        base: previous.and_then(|old| old.base),
    })
}

pub fn save_config(store: &Store, dav: Dav, keep_password: bool, auto_sync: bool) -> Result<()> {
    let _sync = store
        .sync
        .try_lock()
        .map_err(|_| "同步正在进行，请稍后重试")?;
    let guard = store.session()?;
    let session = unlocked(&guard)?;
    let mut settings = settings_for(store, &session.key, dav, keep_password)?;
    settings.auto_sync = auto_sync;
    store.save_settings(&session.key, &settings)
}

pub fn auto_sync_saved(store: &Store) -> Result<Option<SyncResult>> {
    let _sync = store
        .sync
        .try_lock()
        .map_err(|_| "同步正在进行，请稍后重试")?;
    let dav = {
        let guard = store.session()?;
        let session = unlocked(&guard)?;
        match store.load_settings(&session.key)? {
            Some(settings) if settings.auto_sync => settings.dav.clone(),
            _ => return Ok(None),
        }
    };
    sync_locked(store, dav, false, None, true).map(Some)
}

pub fn test_connection(store: &Store, dav: Dav, keep_password: bool) -> Result<String> {
    let (settings, id) = {
        let guard = store.session()?;
        let session = unlocked(&guard)?;
        (
            settings_for(store, &session.key, dav, keep_password)?,
            session.id,
        )
    };
    let remote = WebDav::new(&settings.dav)?.get()?;
    let guard = store.active_session(id)?;
    if let Some(remote) = &remote {
        validate_remote(unlocked(&guard)?, &remote.bytes)?;
    }
    Ok(if remote.is_some() {
        "连接成功，找到远端文件"
    } else {
        "连接成功，远端文件尚未建立"
    }
    .into())
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncResult {
    pub message: String,
    pub entries: Option<Vec<Summary>>,
    pub conflict: Option<String>,
    pub can_pull: bool,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Resolution {
    pub token: String,
    pub choice: String,
}

#[derive(PartialEq, Debug)]
pub enum SyncAction {
    Same,
    Push,
    Pull,
    Conflict,
}

pub fn sync_action(
    local: [u8; 32],
    remote: Option<[u8; 32]>,
    base: Option<[u8; 32]>,
) -> SyncAction {
    if remote == Some(local) {
        SyncAction::Same
    } else if remote == base {
        SyncAction::Push
    } else if base == Some(local) && remote.is_some() {
        SyncAction::Pull
    } else {
        SyncAction::Conflict
    }
}

pub fn validate_remote(session: &Session, bytes: &[u8]) -> Result<Vault> {
    let salt = vault::salt(VAULT_MAGIC, bytes)
        .map_err(|_| "远端内容不是有效的 KeyBox 保险库，请检查地址和文件格式")?;
    if salt != session.key.salt {
        return Err(
            "远端是另一座保险库，请使用连接已有保险库并输入远端主密码，或选择新的同步文件夹".into(),
        );
    }
    let opened: Vault = session
        .key
        .open(VAULT_MAGIC, bytes)
        .map_err(|_| "远端保险库验证失败，文件可能损坏，请从备份恢复")?;
    if opened.id != session.vault.id {
        return Err("远端文件属于另一座保险库，请检查同步地址".into());
    }
    Ok(opened)
}

pub fn sync_store(
    store: &Store,
    dav: Dav,
    keep_password: bool,
    resolution: Option<Resolution>,
) -> Result<SyncResult> {
    let _sync = store
        .sync
        .try_lock()
        .map_err(|_| "同步正在进行，请稍后重试")?;
    sync_locked(store, dav, keep_password, resolution, false)
}

pub fn sync_locked(
    store: &Store,
    dav: Dav,
    keep_password: bool,
    resolution: Option<Resolution>,
    automatic: bool,
) -> Result<SyncResult> {
    let (mut settings, local, id) = {
        let guard = store.session()?;
        let session = unlocked(&guard)?;
        (
            settings_for(store, &session.key, dav, keep_password)?,
            vault::read(&store.vault())?,
            session.id,
        )
    };
    let client = WebDav::new(&settings.dav)?;
    let local_hash = hash(&local);
    let remote = client.get()?;
    let mut guard = store.active_session(id)?;
    if hash(&vault::read(&store.vault())?) != local_hash {
        return Err("本地保险库在同步期间发生变化，请重新同步".into());
    }
    let remote_hash = remote.as_ref().map(|remote| hash(&remote.bytes));
    if let Some(remote) = &remote {
        validate_remote(unlocked(&guard)?, &remote.bytes)?;
    }
    let mut action = sync_action(local_hash, remote_hash, settings.base);
    if automatic && action == SyncAction::Pull {
        return Err("远端有更新，请打开 WebDAV 同步下载最新版本".into());
    }
    let mut entries = None;
    if action == SyncAction::Conflict {
        let etag = remote.as_ref().and_then(|remote| remote.etag.as_deref());
        let token =
            serde_json::to_string(&(settings.dav.url.as_str(), local_hash, remote_hash, etag))
                .map_err(|_| "无法确认同步版本")?;
        match resolution {
            Some(ref resolution) if resolution.token == token => {
                action = match resolution.choice.as_str() {
                    "local" => SyncAction::Push,
                    "remote" if remote.is_some() => SyncAction::Pull,
                    _ => return Err("此同步操作不可用".into()),
                };
                if action == SyncAction::Push {
                    if let Some(remote) = &remote {
                        vault::write(
                            &store.dir.join(format!("remote-{}.keybox", Uuid::new_v4())),
                            &remote.bytes,
                        )?;
                    }
                }
            }
            _ => {
                return Ok(SyncResult {
                    message: if remote.is_some() {
                        "本地和远端版本不同，请选择要保留的版本"
                    } else {
                        "远端文件已删除，请确认是否重新上传本地版本"
                    }
                    .into(),
                    entries,
                    conflict: Some(token),
                    can_pull: remote.is_some(),
                })
            }
        }
    } else if resolution.is_some() {
        return Err("同步状态已变化，请重新同步".into());
    }
    let message = match action {
        SyncAction::Same => "保险库已是最新版本",
        SyncAction::Push => {
            // Only encrypted bytes cross the network; lock must not wait for HTTP.
            drop(guard);
            client.put(local, remote.as_ref())?;
            guard = store.active_session(id)?;
            "本地版本已上传"
        }
        SyncAction::Pull => {
            let remote = remote.as_ref().ok_or("远端文件不存在")?;
            let session = guard.as_mut().ok_or("请先解锁保险库")?;
            let opened: Vault = session.key.open(VAULT_MAGIC, &remote.bytes)?;
            vault::write(
                &store.dir.join(format!("local-{}.keybox", Uuid::new_v4())),
                &local,
            )?;
            vault::write(&store.vault(), &remote.bytes)?;
            entries = Some(summaries(&opened));
            session.vault = opened;
            "远端版本已下载，原本地版本已备份"
        }
        SyncAction::Conflict => unreachable!(),
    };
    settings.base = if action == SyncAction::Pull {
        remote_hash
    } else {
        Some(local_hash)
    };
    // A settings-write error must not hide an already-applied pull from the UI.
    let session = unlocked(&guard)?;
    let message = if store.save_settings(&session.key, &settings).is_err() {
        format!("{message}。同步设置保存失败，请重新同步")
    } else {
        message.into()
    };
    Ok(SyncResult {
        message,
        entries,
        conflict: None,
        can_pull: false,
    })
}

pub fn restore_store(store: &Store, mut dav: Dav, password: &str) -> Result<Vec<Summary>> {
    dav::normalize(&mut dav)?;
    let _sync = store
        .sync
        .try_lock()
        .map_err(|_| "同步正在进行，请稍后重试")?;
    if exists(&store.vault())? {
        return Err("本地保险库已存在，请在解锁后同步".into());
    }
    let remote = WebDav::new(&dav)?.get()?.ok_or("远端保险库不存在")?;
    let key = Key::derive(password, vault::salt(VAULT_MAGIC, &remote.bytes)?)?;
    let vault = key.open(VAULT_MAGIC, &remote.bytes)?;
    let mut session = store.session()?;
    if exists(&store.vault())? {
        return Err("本地保险库已存在，请在解锁后同步".into());
    }
    store.clear_orphan_settings()?;
    install_restored(store, &mut session, key, vault, &remote.bytes, dav)
}

pub fn install_restored(
    store: &Store,
    session: &mut Option<Session>,
    key: Key,
    vault: Vault,
    bytes: &[u8],
    dav: Dav,
) -> Result<Vec<Summary>> {
    store.save_settings(
        &key,
        &Settings {
            auto_sync: false,
            dav,
            base: Some(hash(bytes)),
        },
    )?;
    if let Err(error) = vault::write(&store.vault(), bytes) {
        fs::remove_file(store.settings())
            .map_err(|_| format!("{error}；无法清理未完成恢复的同步设置"))?;
        return Err(error);
    }
    let list = summaries(&vault);
    *session = Some(Session {
        id: Uuid::new_v4(),
        key,
        vault,
    });
    Ok(list)
}

pub fn connect_store(
    store: &Store,
    dav: Dav,
    keep_password: bool,
    password: &str,
    auto_sync: bool,
    confirmed: bool,
) -> Result<SyncResult> {
    if !confirmed {
        return Err("请先确认备份本地并连接远端保险库".into());
    }
    let _sync = store
        .sync
        .try_lock()
        .map_err(|_| "同步正在进行，请稍后重试")?;
    let (mut settings, id, local) = {
        let guard = store.session()?;
        let session = unlocked(&guard)?;
        (
            settings_for(store, &session.key, dav, keep_password)?,
            session.id,
            vault::read(&store.vault())?,
        )
    };
    let remote = WebDav::new(&settings.dav)?
        .get()?
        .ok_or("远端保险库不存在")?;
    let key = Key::derive(password, vault::salt(VAULT_MAGIC, &remote.bytes)?)?;
    let vault: Vault = key.open(VAULT_MAGIC, &remote.bytes)?;
    let mut guard = store.active_session(id)?;
    if hash(&vault::read(&store.vault())?) != hash(&local) {
        return Err("本地保险库在同步期间发生变化，请重新同步".into());
    }
    // Keep encrypted copies before switching keys; the old password still opens them.
    vault::write(
        &store.dir.join(format!("local-{}.keybox", Uuid::new_v4())),
        &local,
    )?;
    let old_settings = if exists(&store.settings())? {
        Some(vault::read(&store.settings())?)
    } else {
        None
    };
    if let Some(bytes) = &old_settings {
        vault::write(
            &store
                .dir
                .join(format!("local-settings-{}.keybox", Uuid::new_v4())),
            bytes,
        )?;
        fs::remove_file(store.settings()).map_err(|_| "无法备份并切换同步设置")?;
    }
    if let Err(error) = vault::write(&store.vault(), &remote.bytes) {
        if let Some(bytes) = &old_settings {
            let _ = vault::write(&store.settings(), bytes);
        }
        return Err(error);
    }
    settings.base = Some(hash(&remote.bytes));
    settings.auto_sync = auto_sync;
    let entries = Some(summaries(&vault));
    let message = if store.save_settings(&key, &settings).is_ok() {
        "已连接远端保险库，原本地保险库已加密备份"
    } else {
        "已连接远端保险库，本地已备份；同步设置保存失败，请重新保存设置"
    };
    *guard = Some(Session {
        id: Uuid::new_v4(),
        key,
        vault,
    });
    Ok(SyncResult {
        message: message.into(),
        entries,
        conflict: None,
        can_pull: false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_both_sides_to_last_synced_revision() {
        let old = hash(b"old");
        let local = hash(b"local");
        let remote = hash(b"remote");
        assert_eq!(sync_action(local, None, None), SyncAction::Push);
        assert_eq!(sync_action(local, Some(local), None), SyncAction::Same);
        assert_eq!(sync_action(local, Some(old), Some(old)), SyncAction::Push);
        assert_eq!(sync_action(old, Some(remote), Some(old)), SyncAction::Pull);
        assert_eq!(
            sync_action(local, Some(remote), Some(old)),
            SyncAction::Conflict
        );
        assert_eq!(sync_action(old, None, Some(old)), SyncAction::Conflict);
    }
}

#[cfg(test)]
#[path = "acceptance_tests.rs"]
mod acceptance_tests;
