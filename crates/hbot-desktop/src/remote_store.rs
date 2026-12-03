//! 远程 runtime 凭据：`<data_dir>/remote-credentials.json`。
//!
//! 只保存用户成功连接过的 `ws(s)://` 地址与 token，供桌面重启后从「最近项目」
//! 再次打开时自动重连。token 不写明文：Windows 上用当前用户范围的 DPAPI 加密，
//! 文件里只有 base64 密文。DPAPI 失败时整个保存失败，绝不降级成明文落盘。
//!
//! 与 `settings.rs` 同一条持久化纪律：原子写、Windows rename 重试、坏文件不覆盖。
//! 这个文件是**本机状态**，不属于任何项目，也不进项目仓库。

use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use base64::Engine;
use serde::{Deserialize, Serialize};

/// 凭据文件名（数据目录根下）。
pub const REMOTE_CREDENTIALS_FILE: &str = "remote-credentials.json";

/// 当前文件版本。
const VERSION: u32 = 1;

/// 密文前缀；以后换加密实现时可以按前缀拒绝旧格式，而不是误当明文。
const CIPHER_PREFIX: &str = "dpapi:v1:";

/// 原子写临时后缀。
const TEMP_SUFFIX: &str = ".tmp";

/// Windows 上 `rename` 撞到句柄时重试次数。
const RENAME_ATTEMPTS: u32 = 5;

/// rename 重试间隔。
const RENAME_BACKOFF: Duration = Duration::from_millis(40);

#[derive(Debug, Default, Serialize, Deserialize)]
struct StoredFile {
    #[serde(default)]
    version: u32,
    #[serde(default)]
    connections: Vec<StoredConnection>,
}

#[derive(Debug, Serialize, Deserialize)]
struct StoredConnection {
    url: String,
    /// `dpapi:v1:<base64>`；绝不写明文。
    token: String,
}

/// 进程内的凭据表。启动时解密一次；写入时重新加密全部条目。
pub(crate) struct RemoteCredentialStore {
    path: PathBuf,
    entries: Mutex<BTreeMap<String, String>>,
}

impl RemoteCredentialStore {
    /// 从数据目录读取；坏文件只记 warn，不阻止桌面启动。
    pub(crate) fn load(data_dir: &Path) -> Self {
        let path = data_dir.join(REMOTE_CREDENTIALS_FILE);
        let mut entries = BTreeMap::new();
        match std::fs::read_to_string(&path) {
            Ok(text) => match serde_json::from_str::<StoredFile>(&text) {
                Ok(file) => {
                    if file.version != VERSION {
                        tracing::warn!(
                            path = %path.display(),
                            version = file.version,
                            "远程凭据文件版本不认识，仍按当前格式尝试读取"
                        );
                    }
                    for connection in file.connections {
                        match decrypt_token(&connection.token) {
                            Ok(token) if !token.trim().is_empty() => {
                                entries.insert(connection.url, token);
                            }
                            Ok(_) => tracing::warn!(
                                url = %connection.url,
                                "远程凭据里的 token 为空，已跳过"
                            ),
                            Err(error) => tracing::warn!(
                                url = %connection.url,
                                %error,
                                "远程凭据解密失败，已跳过（不会删除文件）"
                            ),
                        }
                    }
                }
                Err(error) => tracing::warn!(
                    path = %path.display(),
                    %error,
                    "远程凭据文件不是合法 JSON，按空表启动（文件保持原样）"
                ),
            },
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => tracing::warn!(
                path = %path.display(),
                %error,
                "远程凭据文件读不动，按空表启动"
            ),
        }
        Self {
            path,
            entries: Mutex::new(entries),
        }
    }

    /// 保存一个 URL 的 token。加密或写盘失败会回滚内存，调用方只记 warn。
    pub(crate) fn remember(&self, url: &str, token: &str) -> anyhow::Result<()> {
        let url = url.trim();
        if url.is_empty() || token.trim().is_empty() {
            anyhow::bail!("远程凭据的 URL 与 token 都不能为空");
        }
        let mut entries = self.entries.lock().unwrap_or_else(PoisonError::into_inner);
        let previous = entries.insert(url.to_owned(), token.to_owned());
        if let Err(error) = persist(&self.path, &entries) {
            match previous {
                Some(token) => {
                    entries.insert(url.to_owned(), token);
                }
                None => {
                    entries.remove(url);
                }
            }
            return Err(error);
        }
        Ok(())
    }

    /// 取一个 URL 的 token（没有或已忘记时为 `None`）。
    pub(crate) fn token(&self, url: &str) -> Option<String> {
        self.entries
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(url)
            .cloned()
    }

    /// 是否保存过这个 URL（测试断言用）。
    #[cfg(test)]
    pub(crate) fn contains(&self, url: &str) -> bool {
        self.entries
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .contains_key(url)
    }

    /// 已保存的地址（给项目列表展示“已保存、可重连”的条目）。
    pub(crate) fn urls(&self) -> Vec<String> {
        self.entries
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .keys()
            .cloned()
            .collect()
    }

    /// 忘记一个 URL。写盘失败会回滚内存。
    pub(crate) fn forget(&self, url: &str) -> anyhow::Result<bool> {
        let mut entries = self.entries.lock().unwrap_or_else(PoisonError::into_inner);
        let Some(previous) = entries.remove(url) else {
            return Ok(false);
        };
        if let Err(error) = persist(&self.path, &entries) {
            entries.insert(url.to_owned(), previous);
            return Err(error);
        }
        Ok(true)
    }
}

fn persist(path: &Path, entries: &BTreeMap<String, String>) -> anyhow::Result<()> {
    let mut connections = Vec::with_capacity(entries.len());
    for (url, token) in entries {
        connections.push(StoredConnection {
            url: url.clone(),
            token: encrypt_token(token)?,
        });
    }
    let file = StoredFile {
        version: VERSION,
        connections,
    };
    let mut json = serde_json::to_string_pretty(&file)?;
    json.push('\n');

    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let temp = path.with_extension(format!("json{TEMP_SUFFIX}"));
    std::fs::write(&temp, json.as_bytes())?;

    let mut attempt = 0;
    loop {
        match std::fs::rename(&temp, path) {
            Ok(()) => return Ok(()),
            Err(error) if attempt + 1 < RENAME_ATTEMPTS && is_transient(&error) => {
                attempt += 1;
                std::thread::sleep(RENAME_BACKOFF);
            }
            Err(error) => {
                let _ = std::fs::remove_file(&temp);
                return Err(error.into());
            }
        }
    }
}

fn is_transient(error: &io::Error) -> bool {
    matches!(
        error.kind(),
        io::ErrorKind::PermissionDenied | io::ErrorKind::WouldBlock
    )
}

fn encrypt_token(token: &str) -> anyhow::Result<String> {
    let ciphertext = protect(token.as_bytes())?;
    Ok(format!(
        "{CIPHER_PREFIX}{}",
        base64::engine::general_purpose::STANDARD.encode(ciphertext)
    ))
}

fn decrypt_token(value: &str) -> anyhow::Result<String> {
    let encoded = value
        .strip_prefix(CIPHER_PREFIX)
        .ok_or_else(|| anyhow::anyhow!("凭据缺少 `{CIPHER_PREFIX}` 前缀"))?;
    let ciphertext = base64::engine::general_purpose::STANDARD
        .decode(encoded)
        .map_err(|error| anyhow::anyhow!("凭据不是合法 base64：{error}"))?;
    let plaintext = unprotect(&ciphertext)?;
    String::from_utf8(plaintext).map_err(|error| anyhow::anyhow!("凭据不是 UTF-8：{error}"))
}

#[cfg(windows)]
fn protect(plaintext: &[u8]) -> anyhow::Result<Vec<u8>> {
    use windows_sys::Win32::Foundation::LocalFree;
    use windows_sys::Win32::Security::Cryptography::{
        CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData,
    };

    let input = CRYPT_INTEGER_BLOB {
        cbData: plaintext.len() as u32,
        pbData: plaintext.as_ptr() as *mut u8,
    };
    let mut output = CRYPT_INTEGER_BLOB {
        cbData: 0,
        pbData: std::ptr::null_mut(),
    };
    let ok = unsafe {
        CryptProtectData(
            &input,
            std::ptr::null(),
            std::ptr::null(),
            std::ptr::null(),
            std::ptr::null(),
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut output,
        )
    };
    if ok == 0 {
        return Err(io::Error::last_os_error().into());
    }
    let bytes = unsafe {
        let bytes = std::slice::from_raw_parts(output.pbData, output.cbData as usize).to_vec();
        LocalFree(output.pbData as _);
        bytes
    };
    Ok(bytes)
}

#[cfg(windows)]
fn unprotect(ciphertext: &[u8]) -> anyhow::Result<Vec<u8>> {
    use windows_sys::Win32::Foundation::LocalFree;
    use windows_sys::Win32::Security::Cryptography::{
        CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptUnprotectData,
    };

    let input = CRYPT_INTEGER_BLOB {
        cbData: ciphertext.len() as u32,
        pbData: ciphertext.as_ptr() as *mut u8,
    };
    let mut output = CRYPT_INTEGER_BLOB {
        cbData: 0,
        pbData: std::ptr::null_mut(),
    };
    let ok = unsafe {
        CryptUnprotectData(
            &input,
            std::ptr::null_mut(),
            std::ptr::null(),
            std::ptr::null(),
            std::ptr::null(),
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut output,
        )
    };
    if ok == 0 {
        return Err(io::Error::last_os_error().into());
    }
    let bytes = unsafe {
        let bytes = std::slice::from_raw_parts(output.pbData, output.cbData as usize).to_vec();
        LocalFree(output.pbData as _);
        bytes
    };
    Ok(bytes)
}

#[cfg(not(windows))]
fn protect(_plaintext: &[u8]) -> anyhow::Result<Vec<u8>> {
    anyhow::bail!("当前系统没有可用的安全凭据存储：远程 token 不会落盘")
}

#[cfg(not(windows))]
fn unprotect(_ciphertext: &[u8]) -> anyhow::Result<Vec<u8>> {
    anyhow::bail!("当前系统没有可用的安全凭据存储")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(label: &str) -> PathBuf {
        use std::sync::atomic::{AtomicU64, Ordering};

        static SEQ: AtomicU64 = AtomicU64::new(0);
        let seq = SEQ.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "hbot-remote-credentials-{label}-{}-{seq}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).expect("创建测试目录");
        path
    }

    #[cfg(windows)]
    #[test]
    fn remembers_tokens_encrypted_and_restores_them_after_a_new_load() {
        let dir = temp_dir("roundtrip");
        let token = "remote-loopback-token-秘钥";
        let store = RemoteCredentialStore::load(&dir);
        store
            .remember("ws://127.0.0.1:8790/ws", token)
            .expect("remember");

        let disk = std::fs::read_to_string(dir.join(REMOTE_CREDENTIALS_FILE)).expect("凭据文件");
        assert!(!disk.contains(token), "token 不能明文落盘：{disk}");
        assert!(disk.contains(CIPHER_PREFIX));

        let reloaded = RemoteCredentialStore::load(&dir);
        assert_eq!(
            reloaded.token("ws://127.0.0.1:8790/ws").as_deref(),
            Some(token)
        );
        assert!(reloaded.contains("ws://127.0.0.1:8790/ws"));
        assert!(reloaded.forget("ws://127.0.0.1:8790/ws").expect("forget"));
        assert!(
            RemoteCredentialStore::load(&dir)
                .token("ws://127.0.0.1:8790/ws")
                .is_none()
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[cfg(windows)]
    #[test]
    fn corrupt_file_does_not_block_startup_or_get_overwritten_by_reading() {
        let dir = temp_dir("corrupt");
        let path = dir.join(REMOTE_CREDENTIALS_FILE);
        std::fs::write(&path, b"{not-json").expect("bad file");

        let store = RemoteCredentialStore::load(&dir);
        assert!(store.urls().is_empty());
        assert_eq!(std::fs::read(&path).unwrap(), b"{not-json");

        store
            .remember("ws://127.0.0.1:8790/ws", "new-token")
            .expect("rewrite");
        assert!(RemoteCredentialStore::load(&dir).contains("ws://127.0.0.1:8790/ws"));
        let _ = std::fs::remove_dir_all(dir);
    }
}
