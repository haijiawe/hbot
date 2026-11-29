//! 每 Bot 的模型 API key 存储。
//!
//! 路径按项目根做稳定哈希，key 按 Bot id 分文件：同一个数据目录下多项目、多 Bot 互不
//! 覆盖。Windows 写 DPAPI（熵里带 Bot id，换文件也不能跨 Bot 解）；其它平台没有系统
//! 级保护，**如实**写明文文件并回报 `storage: "file"`，不把“文件权限”伪装成加密。
//!
//! 任何读模型都不回显 key 正文；错误正文也不带 key。项目移动后路径哈希变化，旧 key
//! 自然失效——这是刻意的，避免把 A 项目的 key 静默带到 B 项目。

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use hbot_core::{BotId, HbotError};

use crate::dto::BotSecretStatusView;

use super::secret::{SealKind, seal, unseal, write_atomic};

/// Bot key 文件的 magic；出现它表示后面是 DPAPI 密文。
const BOT_SECRET_MAGIC: &[u8] = b"HBOT-BOT-KEY-DPAPI-V1\0";

/// Bot key 在 DPAPI 里的熵前缀；后接 Bot id，避免跨 Bot 解。
const BOT_SECRET_SCOPE_PREFIX: &str = "hbot.bot.api-key.v1";

/// 每 Bot key 的存放目录名（在 `<data_dir>` 下）。
const BOT_KEYS_DIR: &str = "bot_keys";

fn scope(bot_id: BotId) -> String {
    format!("{BOT_SECRET_SCOPE_PREFIX}:{bot_id}")
}

fn project_key(root: &Path) -> String {
    blake3::hash(root.to_string_lossy().as_bytes())
        .to_hex()
        .to_string()
}

fn key_path(data_dir: &Path, root: &Path, bot_id: BotId) -> PathBuf {
    data_dir
        .join(BOT_KEYS_DIR)
        .join(project_key(root))
        .join(format!("{bot_id}.key"))
}

/// 读 key 正文；没有文件返回 `None`，文件损坏/跨用户无法解密则报错。
pub(crate) fn read(
    data_dir: &Path,
    root: &Path,
    bot_id: BotId,
) -> Result<Option<String>, HbotError> {
    let path = key_path(data_dir, root, bot_id);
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
    let plaintext = if let Some(ciphertext) = bytes.strip_prefix(BOT_SECRET_MAGIC) {
        unseal(&scope(bot_id), ciphertext).map_err(|error| {
            HbotError::invalid(format!(
                "Bot API key 无法解密（可能来自另一台机器/另一个 Windows 用户）：{error}"
            ))
        })?
    } else {
        bytes
    };
    let key = String::from_utf8(plaintext)
        .map_err(|_| HbotError::invalid("Bot API key 不是 UTF-8 文本"))?;
    let trimmed = key.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    Ok(Some(trimmed.to_owned()))
}

/// 读状态；损坏的 key 不冒充“没有 key”，而是 `storage: "corrupt"`。
pub(crate) fn status(data_dir: &Path, root: &Path, bot_id: BotId) -> BotSecretStatusView {
    let path = key_path(data_dir, root, bot_id);
    let Ok(bytes) = fs::read(&path) else {
        return BotSecretStatusView {
            present: false,
            storage: "missing".to_owned(),
        };
    };
    if read(data_dir, root, bot_id).ok().flatten().is_none() {
        return BotSecretStatusView {
            present: false,
            storage: "corrupt".to_owned(),
        };
    }
    BotSecretStatusView {
        present: true,
        storage: if bytes.starts_with(BOT_SECRET_MAGIC) {
            "dpapi".to_owned()
        } else {
            "file".to_owned()
        },
    }
}

/// 删除一个 Bot 的 key 文件；没有文件不算错误。删除 Bot 后清掉，避免留孤儿密钥。
pub(crate) fn remove(data_dir: &Path, root: &Path, bot_id: BotId) -> Result<(), HbotError> {
    let path = key_path(data_dir, root, bot_id);
    match fs::remove_file(&path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(HbotError::internal(format!(
            "删除 `{}` 失败：{error}",
            path.display()
        ))),
    }
}

/// 写或清除一个 Bot 的 key；返回真实存储形态。
pub(crate) fn set(
    data_dir: &Path,
    root: &Path,
    bot_id: BotId,
    api_key: &str,
) -> Result<BotSecretStatusView, HbotError> {
    let path = key_path(data_dir, root, bot_id);
    let trimmed = api_key.trim();
    if trimmed.is_empty() {
        match fs::remove_file(&path) {
            Ok(()) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => {
                return Err(HbotError::internal(format!(
                    "删除 `{}` 失败：{error}",
                    path.display()
                )));
            }
        }
        return Ok(BotSecretStatusView {
            present: false,
            storage: "missing".to_owned(),
        });
    }

    let sealed = seal(&scope(bot_id), trimmed.as_bytes())?;
    let (bytes, storage) = match sealed.kind {
        SealKind::Dpapi => {
            let mut bytes = BOT_SECRET_MAGIC.to_vec();
            bytes.extend_from_slice(&sealed.bytes);
            (bytes, "dpapi")
        }
        // 非 Windows：明文落数据目录，并在读模型里明确标记 `file`。
        SealKind::Plaintext => (trimmed.as_bytes().to_vec(), "file"),
    };
    write_atomic(&path, &bytes)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&path, fs::Permissions::from_mode(0o600));
    }
    Ok(BotSecretStatusView {
        present: true,
        storage: storage.to_owned(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> (crate::app::test_support::TempDir, PathBuf) {
        let dir = crate::app::test_support::TempDir::new(name);
        let data = dir.path().join("data");
        (dir, data)
    }

    fn bot() -> BotId {
        BotId::from_uuid(uuid::Uuid::new_v4())
    }

    #[test]
    fn set_status_read_clear_roundtrip() {
        let (dir, data) = temp("bot-secret");
        let root = dir.path().join("project");
        let bot_id = bot();
        let status = set(&data, &root, bot_id, "  sk-test  ").expect("set");
        assert!(status.present);
        assert!(matches!(status.storage.as_str(), "dpapi" | "file"));
        assert_eq!(
            read(&data, &root, bot_id).expect("read").as_deref(),
            Some("sk-test")
        );

        let cleared = set(&data, &root, bot_id, "   ").expect("clear");
        assert!(!cleared.present);
        assert_eq!(cleared.storage, "missing");
        assert_eq!(read(&data, &root, bot_id).expect("read missing"), None);
    }

    #[test]
    fn remove_deletes_key_file_and_is_idempotent() {
        let (dir, data) = temp("bot-secret-remove");
        let root = dir.path().join("project");
        let bot_id = bot();
        set(&data, &root, bot_id, "key-remove").expect("set");
        assert!(key_path(&data, &root, bot_id).exists());
        remove(&data, &root, bot_id).expect("remove");
        assert!(!key_path(&data, &root, bot_id).exists());
        assert_eq!(read(&data, &root, bot_id).expect("read removed"), None);
        remove(&data, &root, bot_id).expect("remove twice");
    }

    #[test]
    fn keys_are_isolated_by_project_and_bot() {
        let (dir, data) = temp("bot-secret-isolation");
        let root_a = dir.path().join("a");
        let root_b = dir.path().join("b");
        let bot_a = bot();
        let bot_b = bot();
        set(&data, &root_a, bot_a, "key-a").expect("set a");
        assert_eq!(read(&data, &root_b, bot_a).expect("other root"), None);
        assert_eq!(read(&data, &root_a, bot_b).expect("other bot"), None);
        assert_eq!(
            read(&data, &root_a, bot_a).expect("same").as_deref(),
            Some("key-a")
        );
    }

    #[test]
    fn status_projection_never_contains_the_key() {
        let (dir, data) = temp("bot-secret-projection");
        let root = dir.path().join("project");
        let bot_id = bot();
        set(&data, &root, bot_id, "sk-projection-secret").expect("set");
        let json = serde_json::to_string(&status(&data, &root, bot_id)).expect("json");
        assert!(!json.contains("sk-projection-secret"));
        assert!(json.contains("\"present\":true"));
    }

    #[test]
    fn corrupt_file_does_not_claim_a_key() {
        let (dir, data) = temp("bot-secret-corrupt");
        let root = dir.path().join("project");
        let bot_id = bot();
        let path = key_path(&data, &root, bot_id);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, BOT_SECRET_MAGIC).unwrap();
        let status = status(&data, &root, bot_id);
        assert!(!status.present);
        assert_eq!(status.storage, "corrupt");
    }
}
