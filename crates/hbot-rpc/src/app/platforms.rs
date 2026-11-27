//! 平台能力目录（`platform_catalog`）。
//!
//! 这是**目录**，不是“已支持平台列表”的同义词：`native` 的条目在本进程里真有适配器
//! 实现（OneBot 11 / QQ 官方 / local），`catalog` 的条目只登记了目标协议与连接字段，
//! 当前运行时不可用。把两者分开是为了让 UI 能说实话：用户能看到路线图，但不能建一个
//! 连不上的 Bot。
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
        catalog_only(
            "wecom",
            "企业微信",
            vec!["corpId", "agentId", "secret"],
            "目录可见、运行时不可用：还没有企业微信适配器；建 Bot 会被配置校验拒绝。",
        ),
        catalog_only(
            "feishu",
            "飞书",
            vec!["appId", "appSecret", "verificationToken"],
            "目录可见、运行时不可用：还没有飞书事件订阅适配器；需要先做签名校验与回调路由。",
        ),
        catalog_only(
            "dingtalk",
            "钉钉",
            vec!["clientId", "clientSecret"],
            "目录可见、运行时不可用：还没有钉钉 Stream 模式适配器。",
        ),
        catalog_only(
            "telegram",
            "Telegram",
            vec!["botToken"],
            "目录可见、运行时不可用：还没有 Telegram Bot API long-poll / webhook 适配器。",
        ),
        catalog_only(
            "discord",
            "Discord",
            vec!["botToken", "applicationId"],
            "目录可见、运行时不可用：还没有 Discord Gateway 适配器。",
        ),
        catalog_only(
            "webhook",
            "通用 Webhook",
            vec!["secret"],
            "目录可见、运行时不可用：通用入站 webhook 需要先定义鉴权与重放窗口；`capabilities.webhook` 是另一套项目级路由表。",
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

fn catalog_only(id: &str, name: &str, fields: Vec<&str>, note: &str) -> PlatformCatalogEntry {
    PlatformCatalogEntry {
        id: id.to_owned(),
        name: name.to_owned(),
        status: "catalog".to_owned(),
        adapter: None,
        connection_fields: fields.into_iter().map(str::to_owned).collect(),
        capabilities: Vec::new(),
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
