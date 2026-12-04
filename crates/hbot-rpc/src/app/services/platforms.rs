//! 平台能力目录（`platform_catalog`）。
//!
//! 这是**目录**：`native` 的条目在本进程里真有适配器实现，`catalog` 的条目只登记了
//! 目标协议与连接字段、当前运行时不可用。批次 4 之后 9 个平台全部是 `native`；第 10 个
//! `custom` 是项目内自定义 Bot（外部 Node 子进程），见 `runtime/custom`。
//! 六项边界收口后，六个新平台支持文本与出站附件，note 必须如实写平台仍没有的能力
//! （企业微信原生引用、钉钉引用卡片）。
//!
//! 目录是静态数据，不联网、不读项目；新增适配器时同时改这里和 `bots_doc` 的平台白名单。
//!
//! `capabilities` 里的 `group:<action>` 只登记适配器真的覆写了 `group_action` 的动作；
//! 没登记的平台/动作，宿主统一回 `HBOT_GROUP_UNSUPPORTED`。

use crate::dto::PlatformCatalogEntry;

/// 当前平台的适配器能力集合（仅描述实现真的做了什么）。
pub fn catalog() -> Vec<PlatformCatalogEntry> {
    vec![
        native(
            "onebot11",
            "OneBot 11",
            "OneBot 11 正向 WebSocket",
            vec!["url"],
            vec![
                "receive",
                "send",
                "health",
                "ws-ping",
                "group:mute",
                "group:unmute",
                "group:kick",
                "group:recall",
                "group:set_card",
                "group:set_admin",
                "group:set_whole_ban",
                "group:set_title",
                "group:approve_join",
                "group:reject_join",
            ],
            "uvicorn / Lagrange / NapCat 等 OneBot 11 实现，经正向 WS 收发；支持被动回复绑定 reply_to；入群审批要带申请事件的 flag 与 sub_type。",
        ),
        native(
            "qq_official",
            "QQ 官方机器人",
            "QQ 开放平台机器人",
            vec!["appId", "clientSecret"],
            vec![
                "receive",
                "send",
                "health",
                "op-ack",
                "group:mute",
                "group:unmute",
                "group:kick",
                "group:recall",
                "group:approve_join",
                "group:reject_join",
                "group:add_blacklist",
                "group:remove_blacklist",
            ],
            "QQ 官方机器人 WS 网关；openid 与 OneBot 的群号/QQ 号是两套命名空间，不能互相认。群黑名单接口目前是平台内邀能力，未获白名单会返回 11253。",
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
            vec![
                "receive",
                "send",
                "health",
                "callback-verify",
                "attachment",
                "group:kick",
            ],
            "文本与图片/文件出站；入站按 msg_signature 校验并解密 XML；应用消息没有原生引用字段，带 reply_to 明确拒绝；群管只支持本应用创建的群聊踢人（appchat/update）。",
        ),
        native(
            "feishu",
            "飞书",
            "飞书事件订阅 v1",
            vec![
                "appId",
                "clientSecret",
                "token",
                "encryptKey",
                "port",
                "apiBase",
            ],
            vec![
                "receive",
                "send",
                "health",
                "challenge",
                "attachment",
                "group:kick",
                "group:recall",
                "group:set_admin",
                "group:set_whole_ban",
            ],
            "文本与图片/文件出站；明文或 Encrypt Key 加密回调（AES-256-CBC）；上传 image_key/file_key 后发送；支持消息回复端点；群管支持踢人、撤回、管理员和全员禁言。",
        ),
        native(
            "dingtalk",
            "钉钉",
            "钉钉 Stream 模式",
            vec!["appId", "clientSecret"],
            vec!["receive", "send", "health", "ws-gateway", "attachment"],
            "文本与图片/文件出站；Stream 模式握手 + 心跳；单聊用 senderStaffId；reply_to 走 sessionWebhook 被动回复，无/过期明确失败。",
        ),
        native(
            "telegram",
            "Telegram",
            "Telegram Bot API long-poll",
            vec!["token", "apiBase"],
            vec![
                "receive",
                "send",
                "health",
                "long-poll",
                "attachment",
                "group:mute",
                "group:unmute",
                "group:kick",
                "group:recall",
                "group:set_whole_ban",
                "group:set_title",
                "group:approve_join",
                "group:reject_join",
            ],
            "文本与图片/文件出站；long-poll 失败按 1/2/4…30s 退避；入站图片/文件结构化 file_id 元数据；入群审批走 approveChatJoinRequest / declineChatJoinRequest。",
        ),
        native(
            "discord",
            "Discord",
            "Discord Gateway v10",
            vec!["appId", "token", "apiBase"],
            vec![
                "receive",
                "send",
                "health",
                "ws-gateway",
                "heartbeat",
                "attachment",
                "group:mute",
                "group:unmute",
                "group:kick",
                "group:recall",
                "group:set_card",
            ],
            "文本与图片/文件出站；Gateway Identify + 心跳；群管用频道反查 guild 后 timeout / kick / delete message / 改昵称；文本支持 message_reference 引用；附件用 payload_json + files[0]。",
        ),
        native(
            "webhook",
            "通用 Webhook",
            "通用 HTTP 回调",
            vec!["token", "port", "url"],
            vec![
                "receive",
                "send",
                "health",
                "http-server",
                "hmac",
                "attachment",
            ],
            "文本与 base64 附件出站；入站 HMAC-SHA256 签名 + 5 分钟重放窗口；出站 POST callback URL 同签名。",
        ),
        native(
            "custom",
            "自定义 Bot",
            "项目内外部进程（stdio JSONL）",
            vec!["customBot"],
            vec![
                "receive",
                "send",
                "health",
                "external-process",
                "stdio-jsonl",
            ],
            "在 `.hbot/custom-bots/<id>/bot.json` 声明的 Node 子进程；命令必须是 `agent.json` 的 `pluginNode`，stdin/stdout 走 ready/inbound/outbound_result 协议，适合任意平台 SDK、私有协议与需要常驻连接的服务。",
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
    fn catalog_covers_ten_platforms_without_duplicate_ids() {
        let entries = catalog();
        assert_eq!(entries.len(), 10);
        let mut ids: Vec<&str> = entries.iter().map(|entry| entry.id.as_str()).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), 10, "平台 id 不许重复");
    }

    #[test]
    fn group_capability_tags_match_the_adapter_matrix() {
        let count = |id: &str| {
            catalog()
                .into_iter()
                .find(|entry| entry.id == id)
                .unwrap_or_else(|| panic!("缺平台 {id}"))
                .capabilities
                .iter()
                .filter(|capability| capability.starts_with("group:"))
                .count()
        };
        assert_eq!(count("onebot11"), 10, "OneBot 应登记 10 个群管动作");
        assert_eq!(count("qq_official"), 8, "QQ 官方应登记 8 个群管动作");
        assert_eq!(count("telegram"), 8, "Telegram 应登记 8 个群管动作");
        assert_eq!(count("discord"), 5, "Discord 应登记 5 个群管动作");
        assert_eq!(count("feishu"), 4, "飞书应登记 4 个群管动作");
        assert_eq!(count("wecom"), 1, "企业微信应登记 1 个群管动作");
        for id in ["local", "webhook", "dingtalk", "custom"] {
            assert_eq!(count(id), 0, "{id} 不能假装支持群管");
        }
    }
}
