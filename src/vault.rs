use argon2::{Algorithm, Argon2, Params, Version};
use chacha20poly1305::{
    aead::{Aead, Payload},
    KeyInit, XChaCha20Poly1305, XNonce,
};
use rand::{rngs::OsRng, RngCore};
use serde::{Deserialize, Serialize};
use std::{
    fs::File,
    io::{Read, Write},
    path::Path,
};
use uuid::Uuid;
use zeroize::{Zeroize, ZeroizeOnDrop, Zeroizing};

pub type Result<T> = std::result::Result<T, String>;
pub const LIMIT: usize = 32 * 1024 * 1024;
pub const VAULT_MAGIC: &[u8; 8] = b"KEYBOX01";
pub const SETTINGS_MAGIC: &[u8; 8] = b"KEYSET01";
const HEADER: usize = 48;

#[derive(Clone, Serialize, Deserialize, Zeroize, ZeroizeOnDrop)]
#[serde(rename_all = "camelCase")]
pub struct Field {
    pub label: String,
    pub value: String,
    pub secret: bool,
}

#[derive(Clone, Serialize, Deserialize, Zeroize, ZeroizeOnDrop)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    #[zeroize(skip)]
    pub id: Uuid,
    pub kind: String,
    pub title: String,
    pub fields: Vec<Field>,
    pub tags: Vec<String>,
    pub notes: String,
    pub favorite: bool,
    pub updated_at: u64,
    #[serde(default)]
    pub icon: Option<String>,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Vault {
    pub id: Uuid,
    pub entries: Vec<Entry>,
}

#[derive(Clone, Serialize, Deserialize, Zeroize, ZeroizeOnDrop)]
pub struct Dav {
    #[serde(default)]
    pub folder: bool,
    pub url: String,
    pub username: String,
    pub password: String,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Settings {
    #[serde(default)]
    pub auto_sync: bool,
    pub dav: Dav,
    pub base: Option<[u8; 32]>,
}

pub struct Key {
    pub salt: [u8; 16],
    bytes: Zeroizing<[u8; 32]>,
}

impl Key {
    pub fn create(password: &str) -> Result<Self> {
        if password.chars().count() < 6 {
            return Err("主密码至少需要 6 个字符".into());
        }
        let mut salt = [0; 16];
        OsRng.fill_bytes(&mut salt);
        Self::derive(password, salt)
    }

    pub fn derive(password: &str, salt: [u8; 16]) -> Result<Self> {
        let params = Params::new(64 * 1024, 3, 4, Some(32)).map_err(|_| "密钥参数无效")?;
        let mut bytes = Zeroizing::new([0; 32]);
        Argon2::new(Algorithm::Argon2id, Version::V0x13, params)
            .hash_password_into(password.as_bytes(), &salt, bytes.as_mut())
            .map_err(|_| "无法派生保险库密钥")?;
        Ok(Self { salt, bytes })
    }

    pub fn seal<T: Serialize>(&self, magic: &[u8; 8], value: &T) -> Result<Vec<u8>> {
        let data = Zeroizing::new(serde_json::to_vec(value).map_err(|_| "无法编码保险库")?);
        if data.len() > LIMIT - HEADER - 16 {
            return Err("保险库超过 32 MiB".into());
        }
        let mut nonce = [0; 24];
        OsRng.fill_bytes(&mut nonce);
        let mut output = Vec::from(*magic);
        output.extend_from_slice(&self.salt);
        output.extend_from_slice(&nonce);
        let cipher = XChaCha20Poly1305::new((&*self.bytes).into());
        let encrypted = cipher
            .encrypt(
                XNonce::from_slice(&nonce),
                Payload {
                    msg: &data,
                    aad: &output,
                },
            )
            .map_err(|_| "无法加密保险库")?;
        output.extend(encrypted);
        Ok(output)
    }

    pub fn open<T: serde::de::DeserializeOwned>(&self, magic: &[u8; 8], data: &[u8]) -> Result<T> {
        if salt(magic, data)? != self.salt {
            return Err("文件使用了不同的保险库密钥".into());
        }
        let cipher = XChaCha20Poly1305::new((&*self.bytes).into());
        let clear = Zeroizing::new(
            cipher
                .decrypt(
                    XNonce::from_slice(&data[24..HEADER]),
                    Payload {
                        msg: &data[HEADER..],
                        aad: &data[..HEADER],
                    },
                )
                .map_err(|_| "主密码错误，或加密文件已损坏")?,
        );
        serde_json::from_slice(&clear).map_err(|_| "无法读取保险库内容".into())
    }
}

pub fn salt(magic: &[u8; 8], data: &[u8]) -> Result<[u8; 16]> {
    if !(HEADER + 16..=LIMIT).contains(&data.len()) || !data.starts_with(magic) {
        return Err("KeyBox 文件格式无效或版本不受支持".into());
    }
    let mut salt = [0; 16];
    salt.copy_from_slice(&data[8..24]);
    Ok(salt)
}

pub fn read_limited(input: impl Read) -> Result<Vec<u8>> {
    let mut data = Vec::new();
    input
        .take((LIMIT + 1) as u64)
        .read_to_end(&mut data)
        .map_err(|_| "无法读取文件")?;
    if data.len() > LIMIT {
        return Err("文件超过 32 MiB".into());
    }
    Ok(data)
}

pub fn read(path: &Path) -> Result<Vec<u8>> {
    read_limited(File::open(path).map_err(|_| "无法打开本地文件")?)
}

pub fn write(path: &Path, data: &[u8]) -> Result<()> {
    let parent = path.parent().ok_or("本地存储路径无效")?;
    let mut file = tempfile::NamedTempFile::new_in(parent).map_err(|_| "无法创建本地临时文件")?;
    file.write_all(data)
        .and_then(|_| file.as_file().sync_all())
        .map_err(|_| "无法保存本地文件")?;
    file.persist(path).map_err(|_| "无法替换本地文件")?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn master_password_requires_six_characters_and_reopens_existing_vault() {
        for password in ["", "12345", "一二三四五"] {
            assert!(Key::create(password).is_err());
        }
        for password in ["123456", "一二三四五六", "a longer master password"] {
            let key = Key::create(password).unwrap();
            let vault = Vault {
                id: Uuid::new_v4(),
                entries: Vec::new(),
            };
            let encrypted = key.seal(VAULT_MAGIC, &vault).unwrap();
            let reopened = Key::derive(password, salt(VAULT_MAGIC, &encrypted).unwrap()).unwrap();
            assert_eq!(
                reopened.open::<Vault>(VAULT_MAGIC, &encrypted).unwrap().id,
                vault.id
            );
        }
    }

    #[test]
    fn encrypted_vault_reopens_and_authenticates_every_byte() {
        let key = Key::create("a long test password").unwrap();
        let vault = Vault {
            id: Uuid::new_v4(),
            entries: Vec::new(),
        };
        let encrypted = key.seal(VAULT_MAGIC, &vault).unwrap();
        let reopened = Key::derive(
            "a long test password",
            salt(VAULT_MAGIC, &encrypted).unwrap(),
        )
        .unwrap();
        assert_eq!(
            reopened.open::<Vault>(VAULT_MAGIC, &encrypted).unwrap().id,
            vault.id
        );
        assert_ne!(encrypted, key.seal(VAULT_MAGIC, &vault).unwrap());
        assert!(reopened.open::<Vault>(SETTINGS_MAGIC, &encrypted).is_err());
        let wrong = Key::derive("incorrect password", key.salt).unwrap();
        assert!(wrong.open::<Vault>(VAULT_MAGIC, &encrypted).is_err());
        let mut corrupt = encrypted;
        corrupt[HEADER] ^= 1;
        assert!(key.open::<Vault>(VAULT_MAGIC, &corrupt).is_err());
    }

    #[test]
    fn atomic_replacement_preserves_latest_contents() {
        let temp = tempfile::tempdir().unwrap();
        let file = temp.path().join("vault.keybox");
        write(&file, b"old").unwrap();
        write(&file, b"new").unwrap();
        assert_eq!(read(&file).unwrap(), b"new");
    }
}
