//! 平台能力目录（`platform_catalog`）。
//!
//! 这是**目录**：`native` 的条目在本进程里真有适配器实现，`catalog` 的条目只登记了
//! 目标协议与连接字段、当前运行时不可用。批次 4 之后 9 个平台全部是 `native`，
//! 但六个新平台的能力边界是“只发文本、附件显式拒绝”，note 必须如实写。
//!
//! 目录是静态数据，不联网、不读项目；新增适配器时同时改这里和 `bots_doc` 的平台白名单。

use crate::dto::PlatformCatalogEntry;

/// 当前平台的适配器能力集合（仅描述实现真的做了什么）。
pub fn catalog() -> Vec<PlatformCatalogEntry> {
    vec![
        native(
            "onebot11",
            "OneBot 11",
            "OneBot 11 正向 WebSocket",
            vec!["url"],
            vec!["receive", "send", "health", "ws-ping"],
            "uvicorn / Lagrange / NapCat 等 OneBot 11 实现，经正向 WS 收发；支持被动回复绑定 reply_to。",
        ),
        native(
            "qq_official",
            "QQ 官方机器人",
            "QQ 开放平台机器人",
            vec!["appId", "clientSecret"],
            vec!["receive", "send", "health", "op-ack"],
            "QQ 官方机器人 WS 网关；openid 与 OneBot 的群号/QQ 号是两套命名空间，不能互相认。",
        ),
        native(
            "local",
            "本地试跑",
            "进程内 local 适配器",
            vec![],
            vec!["receive", "send", "inject"],
            "不连任何平台：消息由 `bot_inject` 或夹具注入，适合调试 handler。",
        ),
        native(
            "wecom",
            "企业微信",
            "企业微信回调（AES-256-CBC）",
            vec![
                "appId",
                "agentId",
                "clientSecret",
                "token",
                "encryptKey",
                "port",
            ],
            vec!["receive", "send", "health", "callback-verify"],
            "只发文本；入站按 msg_signature 校验并解密 XML；不支持引用回复；不支持图片/文件。",
        ),
        native(
            "feishu",
            "飞书",
            "飞书事件订阅 v1",
            vec!["appId", "clientSecret", "token", "port"],
            vec!["receive", "send", "health", "challenge"],
            "只发文本；回调必须关闭 Encrypt Key（加密回调尚未实现）；不支持图片/文件。",
        ),
        native(
            "dingtalk",
            "钉钉",
            "钉钉 Stream 模式",
            vec!["appId", "clientSecret"],
            vec!["receive", "send", "health", "ws-gateway"],
            "只发文本；Stream 模式握手 + 心跳；单聊主动发送依赖会话 ID 即用户 ID，暂不支持引用回复。",
        ),
        native(
            "telegram",
            "Telegram",
            "Telegram Bot API long-poll",
            vec!["token", "apiBase"],
            vec!["receive", "send", "health", "long-poll"],
            "只发文本；long-poll 失败按 1/2/4…30s 退避；不支持图片/文件上传。",
        ),
        native(
            "discord",
            "Discord",
            "Discord Gateway v10",
            vec!["appId", "token", "apiBase"],
            vec!["receive", "send", "health", "ws-gateway", "heartbeat"],
            "只发文本；Gateway Identify + 心跳；支持 message_reference 引用回复；不支持图片/文件。",
        ),
        native(
            "webhook",
            "通用 Webhook",
            "通用 HTTP 回调",
            vec!["token", "port", "url"],
            vec!["receive", "send", "health", "http-server", "hmac"],
            "只发文本；入站 HMAC-SHA256 签名 + 5 分钟重放窗口；出站 POST callback URL 同签名；不支持图片/文件。",
        ),
    ]
}

fn native(
    id: &str,
    name: &str,
    adapter: &str,
    fields: Vec<&str>,
    capabilities: Vec<&str>,
    note: &str,
) -> PlatformCatalogEntry {
    PlatformCatalogEntry {
        id: id.to_owned(),
        name: name.to_owned(),
        status: "native".to_owned(),
        adapter: Some(adapter.to_owned()),
        connection_fields: fields.into_iter().map(str::to_owned).collect(),
        capabilities: capabilities.into_iter().map(str::to_owned).collect(),
        note: note.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_native_platform_is_one_the_config_would_accept() {
        for entry in catalog() {
            if entry.status != "native" {
                continue;
            }
            assert!(
                crate::app::runtime::bots_doc::normalized_platform(Some(&entry.id)).is_ok(),
                "`native` 条目必须能被 bots.json 接受：{}",
                entry.id
            );
            assert!(entry.adapter.is_some(), "native 必须写适配器名");
        }
    }

    #[test]
    fn catalog_entries_never_claim_an_adapter_or_a_capability() {
        for entry in catalog() {
            if entry.status == "catalog" {
                assert!(entry.adapter.is_none(), "{} 不能假装有适配器", entry.id);
                assert!(entry.capabilities.is_empty(), "{} 不能列能力标签", entry.id);
                assert!(entry.note.contains("不可用"), "{} 必须写明不可用", entry.id);
            }
        }
    }

    #[test]
    fn catalog_covers_nine_platforms_without_duplicate_ids() {
        let entries = catalog();
        assert_eq!(entries.len(), 9);
        let mut ids: Vec<&str> = entries.iter().map(|entry| entry.id.as_str()).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), 9, "平台 id 不许重复");
    }
}
