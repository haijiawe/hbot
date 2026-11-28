use std::path::Path;

use hbot_core::BotId;

use super::schema::BotsFile;
use super::{DeclaredBot, bots_file, file_label};

/// `bots.json` 里声明了哪些 bot —— 只给「列出有哪些 bot」用，**不含任何密钥**。
///
/// 与 [`read_bot_config`](super::read_bot_config) 的分工：那个是「启动这一个 bot」的严格读取（缺字段、坏 JSON
/// 都报 -32002，要能让用户照着改）；这个只回答「文件里有哪几个 id、叫什么、什么平台」，
/// 供 `bot_list` 播种。
///
/// 容错口径：文件不存在 / 读失败 / JSON 坏 / 某条 id 不是 UUID —— 都只 `warn` 并跳过，
/// 返回能用的部分。理由：这是展示路径，让一条坏配置把整个试跑面板变成错误页，比少显示
/// 一条更糟；真正的错误由 `bot_start` → [`read_bot_config`](super::read_bot_config) 带着路径与可照抄的 schema 报出来。
///
/// 顺序 = 文件顺序（用户手写时自己排的次序，不重排）。
pub fn declared_bots(root: &Path) -> Vec<DeclaredBot> {
    let path = bots_file(root);
    let raw = match std::fs::read_to_string(&path) {
        Ok(raw) => raw,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Vec::new(),
        Err(error) => {
            tracing::warn!(path = %file_label(&path), %error, "读不到 bots.json，按「没有声明 bot」处理");
            return Vec::new();
        }
    };
    let parsed: BotsFile = match serde_json::from_str(&raw) {
        Ok(parsed) => parsed,
        Err(error) => {
            tracing::warn!(
                path = %file_label(&path),
                %error,
                "bots.json 解析失败，按「没有声明 bot」处理（bot_start 仍会报出具体错误）"
            );
            return Vec::new();
        }
    };

    let mut declared = Vec::new();
    for entry in parsed.bots {
        let raw_id = entry.id.trim().to_owned();
        let id = match raw_id.parse::<uuid::Uuid>() {
            Ok(uuid) => BotId::from_uuid(uuid),
            Err(error) => {
                tracing::warn!(
                    path = %file_label(&path),
                    id = %raw_id,
                    %error,
                    "bots.json 里这条 id 不是 UUID，跳过"
                );
                continue;
            }
        };
        declared.push(DeclaredBot {
            id,
            name: entry.name,
            platform: entry.platform,
        });
    }
    declared
}
