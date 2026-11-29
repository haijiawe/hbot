//! 本地密钥与会话文件的静态保护。
//!
//! Windows 用 DPAPI（当前用户作用域）把 API key 和 Agent 会话 JSON 包一层；其它平台
//! **没有假装加密**：API key 会退回 `agent.json` 的明文存储，并在设置页明确显示
//! `apiKeyStorage: "file"`。这样“是否真的受系统保护”是可见的，而不是一个听起来
//! 很安全、实际仍可被同机读取的布尔。
//!
//! 设计约束：
//!
//! - DPAPI 只在 `cfg(windows)` 编译；Linux/macOS 不引入额外依赖，也不产生“能打开
//!   但内容已损坏”的假象。
//! - 任何错误都不带明文；密钥不进日志、不进错误、不进 `Debug`。
//! - secret 文件放在 `<data_dir>/agent.key`，`.hbot/.gitignore` 已整体忽略运行数据。
//! - 会话文件用 magic 前缀区分“DPAPI 封装”和旧版明文 JSON；旧文件在第一次读取后
//!   由持久化层重写为封装格式（迁移失败不会删旧文件）。

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use hbot_core::HbotError;

/// API key 的独立文件名（不是 `agent.json`，避免与用户可手改的配置混在一起）。
pub(crate) const API_KEY_FILE: &str = "agent.key";

/// API key 文件的 magic；出现它表示后面是 DPAPI 密文。
pub(crate) const API_KEY_MAGIC: &[u8] = b"HBOT-SECRET-DPAPI-V1\0";

/// API key 在 DPAPI 里的熵（purpose）。换这个值等于让旧 key 全部失效，不要改。
const API_KEY_SCOPE: &str = "hbot.agent.api-key.v1";

/// 会话文件在 DPAPI 里的熵；与 API key 分开，避免两个文件互相解。
pub(crate) const SESSION_SCOPE: &str = "hbot.agent.session.v1";

/// 封装方式；调用方据此决定是“删掉 `agent.json` 的 `apiKey`”还是“写入明文”。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SealKind {
    /// 当前平台有系统级保护（Windows DPAPI）。
    Dpapi,
    /// 当前平台没有系统级保护；调用方必须显式降级。
    Plaintext,
}

/// 一次封装的输出。`kind` 不是“猜测”，是加密路径的真实结果。
pub(crate) struct Sealed {
    pub(crate) bytes: Vec<u8>,
    pub(crate) kind: SealKind,
}

/// 封装字节。Windows 走 DPAPI；其它平台原样返回并标记 `Plaintext`。
pub(crate) fn seal(scope: &str, plaintext: &[u8]) -> Result<Sealed, HbotError> {
    platform::seal(scope, plaintext)
}

/// 解开字节。只有当调用方确认数据是 DPAPI 封装时才应调用；Linux 上会明确报错。
pub(crate) fn unseal(scope: &str, sealed: &[u8]) -> Result<Vec<u8>, HbotError> {
    platform::unseal(scope, sealed)
}

/// API key 文件路径。
pub(crate) fn api_key_path(data_dir: &Path) -> PathBuf {
    data_dir.join(API_KEY_FILE)
}

/// API key 文件是否存在。
pub(crate) fn api_key_file_exists(data_dir: &Path) -> bool {
    api_key_path(data_dir).is_file()
}

/// 写入 API key。
///
/// Windows 成功时写 `agent.key`（DPAPI 密文），返回 [`SealKind::Dpapi`]；非 Windows
// 返回 [`SealKind::Plaintext`] 且**不写文件**，由调用方把 key 写回 `agent.json`。
/// 任何失败都不会回退到明文 —— 宁可让设置页报错，也不把“加密失败”伪装成成功。
pub(crate) fn write_api_key(data_dir: &Path, key: &str) -> Result<SealKind, HbotError> {
    let sealed = seal(API_KEY_SCOPE, key.as_bytes())?;
    if sealed.kind == SealKind::Plaintext {
        return Ok(SealKind::Plaintext);
    }
    let mut bytes = API_KEY_MAGIC.to_vec();
    bytes.extend_from_slice(&sealed.bytes);
    write_atomic(&api_key_path(data_dir), &bytes)?;
    Ok(SealKind::Dpapi)
}

/// 读取 API key；没有文件返回 `None`，有文件但损坏/跨平台无法解密则报错。
pub(crate) fn read_api_key(data_dir: &Path) -> Result<Option<String>, HbotError> {
    let path = api_key_path(data_dir);
    let bytes = match fs::read(&path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => {
            return Err(HbotError::internal(format!(
                "读取 `{}` 失败：{error}",
                path.display()
            )));
        }
    };
    let Some(ciphertext) = bytes.strip_prefix(API_KEY_MAGIC) else {
        return Err(HbotError::invalid(format!(
            "`{}` 不是 hbot 的密钥文件（缺少 magic）",
            path.display()
        )));
    };
    let plaintext = unseal(API_KEY_SCOPE, ciphertext).map_err(|error| {
        HbotError::invalid(format!(
            "API key 无法解密（可能复制到了另一台 Windows 机器或另一个用户）：{error}"
        ))
    })?;
    let key = String::from_utf8(plaintext)
        .map_err(|_| HbotError::invalid("API key 解密后不是 UTF-8 文本"))?;
    let trimmed = key.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    Ok(Some(trimmed.to_owned()))
}

/// 删除 API key 文件；不存在也算成功。
pub(crate) fn delete_api_key(data_dir: &Path) -> Result<(), HbotError> {
    let path = api_key_path(data_dir);
    match fs::remove_file(&path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(HbotError::internal(format!(
            "删除 `{}` 失败：{error}",
            path.display()
        ))),
    }
}

pub(crate) fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), HbotError> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|error| {
            HbotError::internal(format!("创建 `{}` 失败：{error}", parent.display()))
        })?;
    }
    // 唯一临时名：API key 与多个 Bot key 可能并发写，固定 `key.tmp` 会互相覆盖。
    let tmp = path.with_extension(format!("tmp-{}", uuid::Uuid::new_v4()));
    fs::write(&tmp, bytes)
        .map_err(|error| HbotError::internal(format!("写 `{}` 失败：{error}", tmp.display())))?;
    match fs::rename(&tmp, path) {
        Ok(()) => Ok(()),
        Err(error) => {
            let _ = fs::remove_file(&tmp);
            Err(HbotError::internal(format!(
                "替换 `{}` 失败：{error}",
                path.display()
            )))
        }
    }
}

#[cfg(windows)]
mod platform {
    use std::ffi::c_void;
    use std::ptr;

    use hbot_core::HbotError;
    use windows_sys::Win32::Foundation::LocalFree;
    use windows_sys::Win32::Security::Cryptography::{
        CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData,
    };

    use super::{SealKind, Sealed};

    fn blob(bytes: &[u8]) -> CRYPT_INTEGER_BLOB {
        CRYPT_INTEGER_BLOB {
            cbData: bytes.len() as u32,
            pbData: bytes.as_ptr() as *mut u8,
        }
    }

    fn take_blob(out: CRYPT_INTEGER_BLOB) -> Vec<u8> {
        if out.pbData.is_null() {
            return Vec::new();
        }
        // SAFETY: `out` 由 CryptProtectData/CryptUnprotectData 分配，`cbData` 是它的
        // 有效长度；复制到 Rust 所有权后立刻 LocalFree，不能把指针带出函数。
        let bytes = unsafe { std::slice::from_raw_parts(out.pbData, out.cbData as usize) }.to_vec();
        // SAFETY: 同一个 Crypt32 分配块，只释放一次；返回值在这里不需要。
        unsafe {
            LocalFree(out.pbData as *mut c_void);
        }
        bytes
    }

    fn scope_entropy(scope: &str) -> Vec<u8> {
        // DPAPI 的 entropy 是任意字节串；直接用 scope 的 UTF-8 字节，保证 API key
        // 与会话文件即使被互换也解不开。不要改成宽字符转换，字节含义会变。
        scope.as_bytes().to_vec()
    }

    pub(super) fn seal(scope: &str, plaintext: &[u8]) -> Result<Sealed, HbotError> {
        let entropy_bytes = scope_entropy(scope);
        let in_blob = blob(plaintext);
        let entropy = blob(&entropy_bytes);
        let mut out = CRYPT_INTEGER_BLOB {
            cbData: 0,
            pbData: ptr::null_mut(),
        };
        // SAFETY: 两个输入 blob 指向本函数栈上的有效切片，`out` 由 API 填写并在
        // 成功后由 `take_blob` 释放；没有 UI 提示，调用线程不需要窗口。
        let ok = unsafe {
            CryptProtectData(
                &in_blob,
                ptr::null(),
                &entropy,
                ptr::null(),
                ptr::null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out,
            )
        };
        if ok == 0 {
            return Err(HbotError::internal(format!(
                "Windows DPAPI 加密失败：{}",
                std::io::Error::last_os_error()
            )));
        }
        Ok(Sealed {
            bytes: take_blob(out),
            kind: SealKind::Dpapi,
        })
    }

    pub(super) fn unseal(scope: &str, sealed: &[u8]) -> Result<Vec<u8>, HbotError> {
        let entropy_bytes = scope_entropy(scope);
        let in_blob = blob(sealed);
        let entropy = blob(&entropy_bytes);
        let mut out = CRYPT_INTEGER_BLOB {
            cbData: 0,
            pbData: ptr::null_mut(),
        };
        // SAFETY: 输入指向本函数栈上的有效切片；`out` 在成功后由 `take_blob` 释放。
        // `ppszDataDescr` 传 null，避免 API 再分配一个描述字符串。
        let ok = unsafe {
            CryptUnprotectData(
                &in_blob,
                ptr::null_mut(),
                &entropy,
                ptr::null(),
                ptr::null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out,
            )
        };
        if ok == 0 {
            return Err(HbotError::invalid(format!(
                "Windows DPAPI 解密失败：{}",
                std::io::Error::last_os_error()
            )));
        }
        Ok(take_blob(out))
    }
}

#[cfg(not(windows))]
mod platform {
    use hbot_core::HbotError;

    use super::{SealKind, Sealed};

    pub(super) fn seal(_scope: &str, plaintext: &[u8]) -> Result<Sealed, HbotError> {
        Ok(Sealed {
            bytes: plaintext.to_vec(),
            kind: SealKind::Plaintext,
        })
    }

    pub(super) fn unseal(_scope: &str, _sealed: &[u8]) -> Result<Vec<u8>, HbotError> {
        // 明文路径没有 magic，正常不会走到这里；真走到说明文件来自 Windows DPAPI，
        // 必须明确拒绝，不能把密文当明文“成功”返回。
        Err(HbotError::invalid(
            "当前平台没有 DPAPI，无法解密 Windows 生成的密钥/会话文件",
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::test_support::TempDir;

    #[test]
    fn api_key_round_trips_and_clears() {
        let dir = TempDir::new("secret-api-key");
        assert!(!api_key_file_exists(dir.path()));
        assert_eq!(read_api_key(dir.path()).expect("no key"), None);

        let sealed = write_api_key(dir.path(), "sk-test-value").expect("write key");
        #[cfg(windows)]
        {
            assert_eq!(sealed, SealKind::Dpapi);
            assert!(api_key_file_exists(dir.path()));
            assert_eq!(
                read_api_key(dir.path()).expect("read key").as_deref(),
                Some("sk-test-value")
            );
        }
        #[cfg(not(windows))]
        {
            // 非 Windows 明确不落文件，由 `settings::write` 写回 agent.json。
            assert_eq!(sealed, SealKind::Plaintext);
            assert!(!api_key_file_exists(dir.path()));
            assert_eq!(read_api_key(dir.path()).expect("no secret file"), None);
        }

        delete_api_key(dir.path()).expect("delete key");
        assert!(!api_key_file_exists(dir.path()));
        assert_eq!(read_api_key(dir.path()).expect("no key after delete"), None);
    }

    #[test]
    fn sealed_bytes_do_not_contain_plaintext_on_windows() {
        let sealed = seal(API_KEY_SCOPE, b"very-secret-token").expect("seal");
        #[cfg(windows)]
        {
            assert_eq!(sealed.kind, SealKind::Dpapi);
            let plaintext = b"very-secret-token";
            assert!(
                !sealed
                    .bytes
                    .windows(plaintext.len())
                    .any(|window| window == plaintext),
                "DPAPI 输出里不该出现明文"
            );
            assert_eq!(
                unseal(API_KEY_SCOPE, &sealed.bytes).expect("unseal"),
                plaintext
            );
        }
        #[cfg(not(windows))]
        {
            assert_eq!(sealed.kind, SealKind::Plaintext);
            assert_eq!(sealed.bytes, b"very-secret-token");
        }
    }

    #[cfg(windows)]
    #[test]
    fn scope_entropy_prevents_cross_use() {
        let sealed = seal(API_KEY_SCOPE, b"token").expect("seal");
        assert!(
            unseal(SESSION_SCOPE, &sealed.bytes).is_err(),
            "不同 scope 的密文不能互换"
        );
    }
}
