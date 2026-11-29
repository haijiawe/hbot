//! 项目内自定义 Bot 运行时（`custom` 平台）。
//!
//! 这一层把“项目自己写的 Bot”当成正式平台接入 supervisor：清单在
//! `.hbot/custom-bots/<id>/bot.json`，进程用 `pluginNode` 启动，消息走 stdio JSONL。
//! 它解决的是“产品内 Agent 在自己的项目里加一个任意平台 SDK / 私有协议 / 有状态服务
//! Bot”的问题——不是给固定适配器加一个通用回调。
//!
//! 能力边界：
//!
//! * 只启动项目内 Node 脚本，命令必须等于 `pluginNode`；不执行 shell、不读项目外脚本；
//! * 子进程只继承一小组安全环境变量，清单 `env` 可追加，但不继承宿主全部变量；
//! * 入站事件必须带稳定 `id`，复用 supervisor 的 `(bot_id, external_id)` 去重；
//! * 出站走 `outbound` / `outbound_result` 一问一答；超时返回错误交给 outbox 重试。

pub mod adapter;
pub mod manifest;
pub mod protocol;

#[cfg(test)]
mod tests;

pub use adapter::CustomBotAdapter;

/// 平台标识。与 `bots.json` 的 `platform`、平台目录、`PLATFORMS` 白名单同一份。
pub const PLATFORM: &str = "custom";

/// 从项目根加载清单并造适配器。
///
/// # Errors
///
/// 清单缺失/非法、`pluginNode` 未配置、目录越界 —— 都是 -32002。
pub fn load_adapter(
    root: &std::path::Path,
    bot_id: hbot_core::BotId,
    custom_id: &str,
    node_program: Option<&str>,
) -> Result<std::sync::Arc<dyn hbot_bot::BotAdapter>, hbot_core::HbotError> {
    let loaded = manifest::load(root, custom_id, node_program)?;
    Ok(std::sync::Arc::new(CustomBotAdapter::new(bot_id, loaded)))
}
