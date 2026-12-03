//! `bot_features` / `bot_feature_defaults` —— 会话级覆盖与 Bot 级默认。
//!
//! 只做最小 SQL，没有业务判断：会话层 `list` 取一个会话的全部行、`set` 按主键
//! upsert；Bot 层同理，只是作用域换成 `(bot_id, feature_id)`。存储层不解析
//! `config_json`，也不校验 `feature_id` 是否真的存在（清单在 `hbot-code` 里，
//! 存储层不依赖它）。调用方（`hbot-rpc`）负责把「清单里没有的行」过滤掉，
//! 避免删掉功能包后留下无法解释的孤儿状态。

use rusqlite::{Connection, params};

use crate::error::Result;
use crate::ids::{BotId, ConversationId};
use crate::models::{BotFeatureDefaultRow, BotFeatureRow};

/// 列出一个会话的全部功能包状态，按 `feature_id` 升序。
pub(crate) fn list(
    conn: &Connection,
    bot_id: &BotId,
    conversation_id: &ConversationId,
) -> Result<Vec<BotFeatureRow>> {
    let mut statement = conn.prepare(
        "SELECT bot_id, conversation_id, feature_id, enabled, config_json, updated_at
         FROM bot_features
         WHERE bot_id = ?1 AND conversation_id = ?2
         ORDER BY feature_id",
    )?;
    let rows = statement.query_map(
        params![bot_id.to_string(), conversation_id.to_string()],
        |row| {
            Ok(BotFeatureRow {
                bot_id: parse_id::<BotId>(row.get::<_, String>(0)?, 0)?,
                conversation_id: parse_id::<ConversationId>(row.get::<_, String>(1)?, 1)?,
                feature_id: row.get(2)?,
                enabled: row.get::<_, i64>(3)? != 0,
                config_json: row.get(4)?,
                updated_at: row.get(5)?,
            })
        },
    )?;
    let mut features = Vec::new();
    for row in rows {
        features.push(row?);
    }
    Ok(features)
}

/// 写一条状态（存在则覆盖 `enabled` / `config_json` / `updated_at`）。
///
/// `config_json` 必须是 JSON **对象**的文本；调用方已经校验过，存储层只落库。
pub(crate) fn set(
    conn: &Connection,
    bot_id: &BotId,
    conversation_id: &ConversationId,
    feature_id: &str,
    enabled: bool,
    config_json: &str,
    now: i64,
) -> Result<()> {
    conn.execute(
        "INSERT INTO bot_features
             (bot_id, conversation_id, feature_id, enabled, config_json, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)
         ON CONFLICT (bot_id, conversation_id, feature_id) DO UPDATE SET
             enabled = excluded.enabled,
             config_json = excluded.config_json,
             updated_at = excluded.updated_at",
        params![
            bot_id.to_string(),
            conversation_id.to_string(),
            feature_id,
            i64::from(enabled),
            config_json,
            now
        ],
    )?;
    Ok(())
}

/// 删除一条会话覆盖；不存在时也是成功（幂等）。
pub(crate) fn delete(
    conn: &Connection,
    bot_id: &BotId,
    conversation_id: &ConversationId,
    feature_id: &str,
) -> Result<()> {
    conn.execute(
        "DELETE FROM bot_features
         WHERE bot_id = ?1 AND conversation_id = ?2 AND feature_id = ?3",
        params![bot_id.to_string(), conversation_id.to_string(), feature_id],
    )?;
    Ok(())
}

/// 列出一个 Bot 的全部功能包默认状态，按 `feature_id` 升序。
pub(crate) fn list_defaults(
    conn: &Connection,
    bot_id: &BotId,
) -> Result<Vec<BotFeatureDefaultRow>> {
    let mut statement = conn.prepare(
        "SELECT bot_id, feature_id, enabled, config_json, updated_at
         FROM bot_feature_defaults
         WHERE bot_id = ?1
         ORDER BY feature_id",
    )?;
    let rows = statement.query_map(params![bot_id.to_string()], |row| {
        Ok(BotFeatureDefaultRow {
            bot_id: parse_id::<BotId>(row.get::<_, String>(0)?, 0)?,
            feature_id: row.get(1)?,
            enabled: row.get::<_, i64>(2)? != 0,
            config_json: row.get(3)?,
            updated_at: row.get(4)?,
        })
    })?;
    let mut features = Vec::new();
    for row in rows {
        features.push(row?);
    }
    Ok(features)
}

/// 写一条 Bot 默认（存在则覆盖 `enabled` / `config_json` / `updated_at`）。
pub(crate) fn set_default(
    conn: &Connection,
    bot_id: &BotId,
    feature_id: &str,
    enabled: bool,
    config_json: &str,
    now: i64,
) -> Result<()> {
    conn.execute(
        "INSERT INTO bot_feature_defaults
             (bot_id, feature_id, enabled, config_json, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5)
         ON CONFLICT (bot_id, feature_id) DO UPDATE SET
             enabled = excluded.enabled,
             config_json = excluded.config_json,
             updated_at = excluded.updated_at",
        params![
            bot_id.to_string(),
            feature_id,
            i64::from(enabled),
            config_json,
            now
        ],
    )?;
    Ok(())
}

/// 删除一条 Bot 默认；不存在时也是成功（幂等）。
pub(crate) fn delete_default(conn: &Connection, bot_id: &BotId, feature_id: &str) -> Result<()> {
    conn.execute(
        "DELETE FROM bot_feature_defaults
         WHERE bot_id = ?1 AND feature_id = ?2",
        params![bot_id.to_string(), feature_id],
    )?;
    Ok(())
}

fn parse_id<T>(value: String, column: usize) -> rusqlite::Result<T>
where
    T: std::str::FromStr,
    T::Err: std::fmt::Display,
{
    value.parse().map_err(|error| {
        rusqlite::Error::FromSqlConversionFailure(
            column,
            rusqlite::types::Type::Text,
            Box::new(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                format!("非法 id：{error}"),
            )),
        )
    })
}
