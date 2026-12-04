//! 发送器（[`QqSender`]）：被动回复 `msg_seq` 维护 + 主动消息。
//!
//! # 被动回复的协议形状（实测确认可用的路径）
//!
//! ```text
//! POST https://api.sgroup.qq.com/v2/groups/{group_openid}/messages
//! POST https://api.sgroup.qq.com/v2/users/{user_openid}/messages
//! authorization: QQBot <access_token>
//!
//! {"content":"…","msg_type":0,"msg_id":"<事件 d.id>","msg_seq":1}
//! {"markdown":{"content":"…"},"msg_type":2,"keyboard":{…},"msg_id":"…","msg_seq":1}
//! ```
//!
//! **消息按钮只在 markdown 消息上渲染**：纯文本 + `keyboard` 会被平台接受
//! （HTTP 200）但客户端不显示按钮。所以 [`QqSender::send_passive`] 只要带了键盘，
//! 就整条切到 `msg_type=2`，并且不再发送 `content`。
//!
//! 两条硬规则：
//!
//! 1. **被动回复必须带 `msg_id`**（就是事件的 `d.id`），不带就成了主动推送。
//! 2. 同一个 `msg_id` 下 `msg_seq` 必须**自增**。平台按
//!    `(msg_id, msg_seq)` 去重，重复的 `msg_seq` 会被判为重复消息而被丢弃 ——
//!    所以「同一句话发两次」不是「发两条」，而是第二条被平台吃掉。
//!
//! `msg_seq` 表用**有界** LRU（默认 512 条，[`crate::platforms::qq::QqConfig::msg_seq_capacity`]）：
//! 被动回复只在事件后的一小段时间内有效（**具体有效期未核实**），所以没必要为整个
//! 进程生命周期保留每条消息的计数；有界也避免长跑进程无限占内存。
//!
//! # 主动消息（群成员事件没有 `msg_id`）
//!
//! 群成员事件（入群/退群/入群申请）没有 `d.id`，不能被动回复。适配器支持不带
//! `msg_id` 的主动消息：同一个 `POST /v2/{groups|users}/{openid}/messages` 端点，
//! 请求体只有 `content` + `msg_type`，**没有 `msg_seq`**。
//!
//! 这条路依赖平台授予的**主动推送权限**，失败形态由平台错误码表达（例如
//! `40034105 主动消息发送失败，无权限`、`40034100 主动消息发送超过频控限制`）；
//! 适配器不把「没有权限」伪装成成功，也不在本地猜测频控额度。
//!
//! # 频道消息
//!
//! 频道文本走 `POST /channels/{channel_id}/messages`：被动回复带 `msg_id`，主动消息不带；
//! 频道接口没有 `msg_seq`，也不能带内嵌键盘。频道图片走同一端点的 multipart
//! `file_image`；音频/普通文件没有对应字段，适配器明确报错而不是丢掉附件。
//!
//! # 群/单聊富媒体
//!
//! 先 `POST /v2/{groups|users}/{openid}/files` 二进制直传（`file_data` base64，
//! `srv_send_msg=false`）拿 `file_info`，再发 `msg_type=7` + `media.file_info`。
//! 平台直传上限 5 MiB；图片/语音/文件分别映射 `file_type=1/3/4`，视频没有独立
//! 附件分类，mp4 按文件卡片发。附件与键盘不能同条发送，适配器明确拒绝。
//!
//! # 错误里不许有凭据
//!
//! 状态码映射在 [`crate::platforms::qq::api`]，那边只保留状态码与平台数字 `code`；
//! 这里拼的错误串只含路径与会话 ID。

use std::collections::{HashMap, VecDeque};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64;
use hbot_core::MessageKeyboard;
use hbot_core::domain::ConversationKind;
use hbot_core::{
    AttachmentKind, AttachmentRef, CreateJoinApprovalStrategy, GroupBlacklistPage,
    GroupBlacklistUser, GroupMember, GroupMemberPage, GroupMemberRole, JoinApprovalStrategy,
    JoinApprovalStrategyCommand, JoinApprovalStrategyCreated, JoinApprovalStrategyOutcome,
    JoinApprovalStrategyPage, JoinApprovalStrategyUpdated, JoinApprovalWhitelistResult,
    UpdateJoinApprovalStrategy, UpdateJoinApprovalWhitelist,
};
use hbot_core::{GroupJoinRequest, GroupJoinRequestPage, GroupJoinReviewQa};
use serde_json::{Map, Value, json};
use tokio::sync::Mutex;

use crate::error::AdapterError;
use crate::normalize::NormalizedInbound;
use crate::platforms::attachment::{MultipartForm, OutboundFile};
use crate::platforms::qq::api::ApiClient;
use crate::platforms::qq::keyboard::{QqMenuItem, keyboard_value, menu_name_units, menu_value};
use crate::platforms::signing::percent_encode;

/// 发送成功后的回执。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SendReceipt {
    /// 平台返回的新消息 ID（响应里的 `id`；平台没给时为 `None`）。
    pub message_id: Option<String>,
    /// 本次用的 `msg_seq`（同一个 `msg_id` 下从 1 开始自增）；主动消息为 `None`。
    pub msg_seq: Option<u32>,
    /// 被动回复绑定的那条入站消息 ID（事件的 `d.id`）；主动消息为 `None`。
    pub reply_to: Option<String>,
}

/// 带 token 的被动回复发送器。
///
/// `Clone` 是便宜的（内部 `Arc`），可以从 [`crate::platforms::qq::QqClient`] 取出来后
/// 交给别的任务长期持有。
#[derive(Clone)]
pub struct QqSender {
    api: Arc<ApiClient>,
    seq: Arc<Mutex<MsgSeqTable>>,
}

impl std::fmt::Debug for QqSender {
    /// 刻意只打类型名：内部持有 API 客户端（间接持有 access token），
    /// 任何 Debug 输出都不应该成为凭据泄露的通道。
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("QqSender").finish_non_exhaustive()
    }
}

impl QqSender {
    /// 从 API 客户端与容量构造（一般由 [`crate::platforms::qq::QqClient::start`] 调）。
    pub(crate) fn new(api: Arc<ApiClient>, capacity: usize) -> Self {
        Self {
            api,
            seq: Arc::new(Mutex::new(MsgSeqTable::new(capacity))),
        }
    }

    /// 群被动回复：`POST /v2/groups/{group_openid}/messages`。
    pub async fn send_group_passive(
        &self,
        group_openid: &str,
        msg_id: &str,
        content: &str,
    ) -> Result<SendReceipt, AdapterError> {
        self.send_group_passive_with_keyboard(group_openid, msg_id, content, None)
            .await
    }

    /// 群被动回复 + 内嵌键盘（消息按钮）。
    pub async fn send_group_passive_with_keyboard(
        &self,
        group_openid: &str,
        msg_id: &str,
        content: &str,
        keyboard: Option<&MessageKeyboard>,
    ) -> Result<SendReceipt, AdapterError> {
        self.send_passive("groups", group_openid, msg_id, content, keyboard)
            .await
    }

    /// 单聊被动回复：`POST /v2/users/{openid}/messages`。
    pub async fn send_c2c_passive(
        &self,
        user_openid: &str,
        msg_id: &str,
        content: &str,
    ) -> Result<SendReceipt, AdapterError> {
        self.send_c2c_passive_with_keyboard(user_openid, msg_id, content, None)
            .await
    }

    /// 单聊被动回复 + 内嵌键盘（消息按钮）。
    pub async fn send_c2c_passive_with_keyboard(
        &self,
        user_openid: &str,
        msg_id: &str,
        content: &str,
        keyboard: Option<&MessageKeyboard>,
    ) -> Result<SendReceipt, AdapterError> {
        self.send_passive("users", user_openid, msg_id, content, keyboard)
            .await
    }

    /// 频道被动回复：`POST /channels/{channel_id}/messages`。
    ///
    /// 频道的消息 ID（`AT_MESSAGE_CREATE.d.id`）直接作为 `msg_id`；频道接口没有
    /// `msg_seq`，同一个 `msg_id` 不会像群/C2C 那样被 `(msg_id, msg_seq)` 去重。
    pub async fn send_channel_passive(
        &self,
        channel_id: &str,
        msg_id: &str,
        content: &str,
    ) -> Result<SendReceipt, AdapterError> {
        if channel_id.trim().is_empty() {
            return Err(AdapterError::protocol(
                "qq channel passive reply requires a channel_id",
            ));
        }
        if msg_id.trim().is_empty() {
            return Err(AdapterError::protocol(
                "qq channel passive reply requires the inbound message id (`d.id`)",
            ));
        }
        if content.trim().is_empty() {
            return Err(AdapterError::protocol(
                "qq channel passive reply content must not be empty",
            ));
        }
        let body = serde_json::json!({
            "content": content,
            "msg_id": msg_id,
        });
        let response = self
            .api
            .post_json(&format!("/channels/{channel_id}/messages"), &body)
            .await?;
        Ok(SendReceipt {
            message_id: response
                .get("id")
                .and_then(Value::as_str)
                .map(str::to_owned),
            msg_seq: None,
            reply_to: Some(msg_id.to_owned()),
        })
    }

    /// 频道主动消息：`POST /channels/{channel_id}/messages`（不带 `msg_id`）。
    ///
    /// 频道主动消息有独立的每日频控；没有权限/超限时平台错误原样返回。
    pub async fn send_channel_active(
        &self,
        channel_id: &str,
        content: &str,
    ) -> Result<SendReceipt, AdapterError> {
        if channel_id.trim().is_empty() {
            return Err(AdapterError::protocol(
                "qq channel active message requires a channel_id",
            ));
        }
        if content.trim().is_empty() {
            return Err(AdapterError::protocol(
                "qq channel active message content must not be empty",
            ));
        }
        let body = serde_json::json!({ "content": content });
        let response = self
            .api
            .post_json(&format!("/channels/{channel_id}/messages"), &body)
            .await?;
        Ok(SendReceipt {
            message_id: response
                .get("id")
                .and_then(Value::as_str)
                .map(str::to_owned),
            msg_seq: None,
            reply_to: None,
        })
    }

    /// 频道图片：`POST /channels/{channel_id}/messages`，用 `multipart/form-data`
    /// 的 `file_image` 字段上传本地图片。
    ///
    /// 频道接口只支持图片文件；音频/普通文件没有对应字段，明确拒绝。`content` 与
    /// `msg_id` 都可选：有 `msg_id` 就是被动回复，没有就是主动消息。
    pub async fn send_channel_attachment(
        &self,
        channel_id: &str,
        msg_id: Option<&str>,
        content: &str,
        attachment: &AttachmentRef,
    ) -> Result<SendReceipt, AdapterError> {
        if channel_id.trim().is_empty() {
            return Err(AdapterError::protocol(
                "qq channel attachment requires a channel_id",
            ));
        }
        if attachment.kind != AttachmentKind::Image {
            return Err(AdapterError::unsupported(
                "qq channel only supports image attachments; audio and files have no \
                 channel message field",
            ));
        }
        if let Some(msg_id) = msg_id
            && msg_id.trim().is_empty()
        {
            return Err(AdapterError::protocol(
                "qq channel passive attachment requires the inbound message id (`d.id`)",
            ));
        }
        let file = OutboundFile::read(attachment.kind, &attachment.path)?;
        let mut form = MultipartForm::new();
        if !content.trim().is_empty() {
            form.text("content", content);
        }
        if let Some(msg_id) = msg_id {
            form.text("msg_id", msg_id);
        }
        form.file_with_type(
            "file_image",
            &file.filename,
            image_content_type(&file.filename),
            &file.bytes,
        );
        let (content_type, body) = form.finish();
        let response = self
            .api
            .post_raw(
                &format!("/channels/{channel_id}/messages"),
                &content_type,
                &body,
            )
            .await?;
        Ok(SendReceipt {
            message_id: response
                .get("id")
                .and_then(Value::as_str)
                .map(str::to_owned),
            msg_seq: None,
            reply_to: msg_id.map(str::to_owned),
        })
    }

    /// 按归一化入站消息的会话类型自动选路径回复。
    ///
    /// - 有 `reply_to`：走被动回复（带 `msg_id` + 自增 `msg_seq`）
    /// - 没有 `reply_to`（群成员事件）：走主动消息（不带 `msg_id`，需要平台授权）
    /// - `kind == Group` → `/v2/groups/{conversation}/messages`
    /// - `kind == Private` → `/v2/users/{conversation}/messages`
    /// - `kind == Channel` → `/channels/{channel_id}/messages`（QQ 频道，`msg_id` 可选）
    /// - `kind == Unknown` → [`AdapterError::Unsupported`]
    /// - 会话 ID 为空 → `Unsupported`，不发请求
    pub async fn reply(
        &self,
        message: &NormalizedInbound,
        content: &str,
    ) -> Result<SendReceipt, AdapterError> {
        if message.conversation_external_id.trim().is_empty() {
            return Err(AdapterError::unsupported(
                "qq reply requires a conversation openid",
            ));
        }
        let msg_id = message.reply_to.as_deref();
        match message.kind {
            ConversationKind::Group => match msg_id {
                Some(msg_id) => {
                    self.send_group_passive(&message.conversation_external_id, msg_id, content)
                        .await
                }
                None => {
                    self.send_group_active(&message.conversation_external_id, content)
                        .await
                }
            },
            ConversationKind::Private => match msg_id {
                Some(msg_id) => {
                    self.send_c2c_passive(&message.conversation_external_id, msg_id, content)
                        .await
                }
                None => {
                    self.send_c2c_active(&message.conversation_external_id, content)
                        .await
                }
            },
            ConversationKind::Channel => match msg_id {
                Some(msg_id) => {
                    self.send_channel_passive(&message.conversation_external_id, msg_id, content)
                        .await
                }
                None => {
                    self.send_channel_active(&message.conversation_external_id, content)
                        .await
                }
            },
            ConversationKind::Unknown => Err(AdapterError::unsupported(
                "qq reply requires a known conversation kind (group, private, or channel)",
            )),
        }
    }

    /// 群管：禁言一个群成员。
    ///
    /// 官方端点 `POST /v2/groups/{group_openid}/restrict_chat_setting`，请求体是
    /// `members` 数组；单次最多 20 个成员，这里只发一个。`mute_expire_at` 必须是
    /// RFC3339 时间，平台上限 30 天，所以 `seconds` 超过 30 天直接拒绝，不交给平台
    /// 猜。
    pub async fn mute_group_member(
        &self,
        group_openid: &str,
        member_openid: &str,
        seconds: u32,
    ) -> Result<(), AdapterError> {
        if group_openid.trim().is_empty() {
            return Err(AdapterError::protocol(
                "qq group mute requires a group_openid",
            ));
        }
        if member_openid.trim().is_empty() {
            return Err(AdapterError::protocol(
                "qq group mute requires a member_openid",
            ));
        }
        if seconds == 0 {
            return Err(AdapterError::protocol(
                "qq group mute duration must be greater than zero",
            ));
        }
        if seconds > MAX_GROUP_MUTE_SECONDS {
            return Err(AdapterError::limit(format!(
                "qq group mute duration {seconds}s exceeds the platform maximum of \
                 {MAX_GROUP_MUTE_SECONDS}s (30 days)"
            )));
        }
        let body = serde_json::json!({
            "members": [{
                "op": "add",
                "member_openid": member_openid,
                "mute_expire_at": rfc3339_after_seconds(u64::from(seconds)),
            }],
        });
        self.api
            .post_json(
                &format!("/v2/groups/{group_openid}/restrict_chat_setting"),
                &body,
            )
            .await?;
        Ok(())
    }

    /// 群管：解除一个群成员的禁言。
    ///
    /// `op = "del"` 且 `mute_expire_at` 传空串，表示立即解除；不依赖平台对
    /// “到期时间已经过去”的推断。
    pub async fn unmute_group_member(
        &self,
        group_openid: &str,
        member_openid: &str,
    ) -> Result<(), AdapterError> {
        if group_openid.trim().is_empty() {
            return Err(AdapterError::protocol(
                "qq group unmute requires a group_openid",
            ));
        }
        if member_openid.trim().is_empty() {
            return Err(AdapterError::protocol(
                "qq group unmute requires a member_openid",
            ));
        }
        let body = serde_json::json!({
            "members": [{
                "op": "del",
                "member_openid": member_openid,
                "mute_expire_at": "",
            }],
        });
        self.api
            .post_json(
                &format!("/v2/groups/{group_openid}/restrict_chat_setting"),
                &body,
            )
            .await?;
        Ok(())
    }

    /// 群管：把一个群成员移出群聊。
    ///
    /// 官方端点 `POST /v2/groups/{group_openid}/batch_remove_members`，即使只移一个
    /// 也要走批量端点。平台要求机器人在 Web 管理端打开“移除群成员”开关；权限错误
    /// 会由 [`crate::platforms::qq::api`] 映射成平台错误码，不在这里吞掉。
    pub async fn remove_group_member(
        &self,
        group_openid: &str,
        member_openid: &str,
    ) -> Result<(), AdapterError> {
        if group_openid.trim().is_empty() {
            return Err(AdapterError::protocol(
                "qq group member removal requires a group_openid",
            ));
        }
        if member_openid.trim().is_empty() {
            return Err(AdapterError::protocol(
                "qq group member removal requires a member_openid",
            ));
        }
        let body = serde_json::json!({ "member_openids": [member_openid] });
        self.api
            .post_json(
                &format!("/v2/groups/{group_openid}/batch_remove_members"),
                &body,
            )
            .await?;
        Ok(())
    }

    /// 群管：撤回一条群消息。
    ///
    /// 官方端点 `DELETE /v2/groups/{group_openid}/messages/{message_id}`。机器人是
    /// 管理员时可以撤回普通成员的消息；普通成员只能撤回自己发的。平台限制消息发出
    /// 超过 2 分钟不可撤回，这个限制由平台返回的错误体现，适配器不提前判断
    /// （本地时钟与平台时钟可能不一致）。
    pub async fn recall_group_message(
        &self,
        group_openid: &str,
        message_id: &str,
    ) -> Result<(), AdapterError> {
        if group_openid.trim().is_empty() {
            return Err(AdapterError::protocol(
                "qq message recall requires a group_openid",
            ));
        }
        if message_id.trim().is_empty() {
            return Err(AdapterError::protocol(
                "qq message recall requires a message_id",
            ));
        }
        self.api
            .delete_json(&format!("/v2/groups/{group_openid}/messages/{message_id}"))
            .await?;
        Ok(())
    }

    /// 群管：拉取一页入群申请。
    ///
    /// 官方端点 `GET /v2/groups/{group_openid}/join_request_list`，query 是
    /// `cursor` / `limit`（默认 20，最大 50）。`next_cursor` 为空串表示末页。
    /// 平台要求机器人是群管理员；30 QPM，不在适配器内自动翻页或重试。
    pub async fn list_join_requests(
        &self,
        group_openid: &str,
        cursor: Option<&str>,
        limit: u32,
    ) -> Result<GroupJoinRequestPage, AdapterError> {
        if group_openid.trim().is_empty() {
            return Err(AdapterError::protocol(
                "qq join request list requires a group_openid",
            ));
        }
        if !(1..=50).contains(&limit) {
            return Err(AdapterError::protocol(
                "qq join request list limit must be in 1..=50",
            ));
        }
        let mut path = format!("/v2/groups/{group_openid}/join_request_list?limit={limit}");
        if let Some(cursor) = cursor.map(str::trim).filter(|cursor| !cursor.is_empty()) {
            path.push_str("&cursor=");
            path.push_str(&percent_encode(cursor));
        }
        let response = self.api.get_api_json(&path).await?;
        parse_join_request_page(&response)
    }

    /// 群管：拉取一页群黑名单。
    ///
    /// 官方端点 `GET /v2/groups/{group_openid}/member_blacklist`，query 是
    /// `cursor` / `limit`（默认 20，最大 100）。`next_cursor` 为空串表示末页。
    /// 该接口目前是平台内邀能力，未获白名单时平台返回 `11253`。
    pub async fn list_group_blacklist(
        &self,
        group_openid: &str,
        cursor: Option<&str>,
        limit: u32,
    ) -> Result<GroupBlacklistPage, AdapterError> {
        if group_openid.trim().is_empty() {
            return Err(AdapterError::protocol(
                "qq group blacklist query requires a group_openid",
            ));
        }
        if !(1..=100).contains(&limit) {
            return Err(AdapterError::protocol(
                "qq group blacklist query limit must be in 1..=100",
            ));
        }
        let mut path = format!("/v2/groups/{group_openid}/member_blacklist?limit={limit}");
        if let Some(cursor) = cursor.map(str::trim).filter(|cursor| !cursor.is_empty()) {
            path.push_str("&cursor=");
            path.push_str(&percent_encode(cursor));
        }
        let response = self.api.get_api_json(&path).await?;
        parse_blacklist_page(&response)
    }

    /// 群管：拉取一页群成员。
    ///
    /// 官方端点 `GET /v2/groups/{group_openid}/members`，`limit` 固定 1..=30，
    /// 不支持 `limit` 查询参数；`next_cursor` 为空串表示末页。该接口目前也是
    /// 平台内邀能力，未获白名单时平台返回 `11253`。
    pub async fn list_group_members(
        &self,
        group_openid: &str,
        cursor: Option<&str>,
        limit: u32,
    ) -> Result<GroupMemberPage, AdapterError> {
        if group_openid.trim().is_empty() {
            return Err(AdapterError::protocol(
                "qq group member list requires a group_openid",
            ));
        }
        if !(1..=30).contains(&limit) {
            return Err(AdapterError::protocol(
                "qq group member list limit must be in 1..=30",
            ));
        }
        // 官方接口只有 `cursor`，没有 `limit`，每次最多回 30 条；调用方的
        // `limit` 由适配器本地切片，游标里同时带偏移和平台游标。
        let (offset, platform_cursor) = parse_group_member_cursor(cursor)?;
        let mut path = format!("/v2/groups/{group_openid}/members");
        if let Some(platform_cursor) = platform_cursor {
            path.push_str("?cursor=");
            path.push_str(&percent_encode(platform_cursor));
        }
        let response = self.api.get_api_json(&path).await?;
        let page = parse_group_member_page(&response)?;
        Ok(slice_group_member_page(
            page,
            offset,
            limit,
            platform_cursor,
        ))
    }

    /// 机器人级入群自动审批策略：列表 / 创建 / 修改 / 删除 / 执行 / 白名单。
    ///
    /// 六个端点都在 `/v2/groups/join_approval_strategy` 下，策略是机器人级的，
    /// 不挂单个群。平台限制 20 条策略、单策略最多 100 个群、白名单单次最多
    /// 10000 个号码；适配器只做单次请求，不自动翻页或重试。
    pub async fn join_approval_strategy(
        &self,
        command: &JoinApprovalStrategyCommand,
    ) -> Result<JoinApprovalStrategyOutcome, AdapterError> {
        match command {
            JoinApprovalStrategyCommand::List { cursor, limit } => {
                let mut path = format!("/v2/groups/join_approval_strategy?limit={limit}");
                if let Some(cursor) = cursor.as_deref().map(str::trim).filter(|c| !c.is_empty()) {
                    path.push_str("&cursor=");
                    path.push_str(&percent_encode(cursor));
                }
                let response = self.api.get_api_json(&path).await?;
                Ok(JoinApprovalStrategyOutcome::Page(parse_strategy_page(
                    &response,
                )?))
            }
            JoinApprovalStrategyCommand::Create(request) => {
                let body = create_strategy_body(request)?;
                let response = self
                    .api
                    .post_json("/v2/groups/join_approval_strategy", &body)
                    .await?;
                Ok(JoinApprovalStrategyOutcome::Created(
                    parse_strategy_created(&response)?,
                ))
            }
            JoinApprovalStrategyCommand::Update(request) => {
                let strategy_id = checked_strategy_id(&request.strategy_id)?;
                let body = update_strategy_body(request)?;
                let path = format!(
                    "/v2/groups/join_approval_strategy/{}",
                    percent_encode(strategy_id)
                );
                let response = self.api.patch_json(&path, &body).await?;
                Ok(JoinApprovalStrategyOutcome::Updated(
                    parse_strategy_updated(&response)?,
                ))
            }
            JoinApprovalStrategyCommand::Delete { strategy_id } => {
                let strategy_id = checked_strategy_id(strategy_id)?;
                let path = format!(
                    "/v2/groups/join_approval_strategy/{}",
                    percent_encode(strategy_id)
                );
                self.api.delete_json(&path).await?;
                Ok(JoinApprovalStrategyOutcome::Deleted)
            }
            JoinApprovalStrategyCommand::Execute { strategy_id } => {
                let strategy_id = checked_strategy_id(strategy_id)?;
                let path = format!(
                    "/v2/groups/join_approval_strategy/{}/execute",
                    percent_encode(strategy_id)
                );
                self.api.post_empty(&path).await?;
                Ok(JoinApprovalStrategyOutcome::Executed)
            }
            JoinApprovalStrategyCommand::UpdateWhitelist(request) => {
                let body = whitelist_body(request)?;
                let strategy_id = checked_strategy_id(&request.strategy_id)?;
                let path = format!(
                    "/v2/groups/join_approval_strategy/{}/whitelist_users",
                    percent_encode(strategy_id)
                );
                let response = self.api.post_json(&path, &body).await?;
                Ok(JoinApprovalStrategyOutcome::Whitelist(
                    parse_whitelist_result(&response)?,
                ))
            }
        }
    }

    /// 群管：通过一条入群申请。
    ///
    /// 官方端点 `POST /v2/groups/{group_openid}/approval_join_request/{member_openid}`，
    /// 请求体 `{"op":"approve"}`；`join_request_id` 是平台可选字段，列表拉取到的
    /// 申请 ID 原样回传可以避免同一成员重复申请时审批错条。平台要求机器人是群管理员；
    /// 无权限时由平台错误码表达。
    pub async fn approve_join_request(
        &self,
        group_openid: &str,
        member_openid: &str,
        join_request_id: Option<&str>,
    ) -> Result<(), AdapterError> {
        if group_openid.trim().is_empty() {
            return Err(AdapterError::protocol(
                "qq join approval requires a group_openid",
            ));
        }
        if member_openid.trim().is_empty() {
            return Err(AdapterError::protocol(
                "qq join approval requires a member_openid",
            ));
        }
        let mut body = serde_json::json!({ "op": "approve" });
        if let Some(join_request_id) = join_request_id
            .map(str::trim)
            .filter(|join_request_id| !join_request_id.is_empty())
        {
            body["join_request_id"] = serde_json::Value::String(join_request_id.to_owned());
        }
        self.api
            .post_json(
                &format!("/v2/groups/{group_openid}/approval_join_request/{member_openid}"),
                &body,
            )
            .await?;
        Ok(())
    }

    /// 群管：拒绝一条入群申请，可带拒绝理由、申请 ID 并同时拉黑。
    ///
    /// `join_request_id` / `reject_reason` / `add_to_member_blacklist` 都是平台可选
    /// 字段；空值不发，`block=false` 时不带 `add_to_member_blacklist`，保持平台默认
    /// （不拉黑），不替调用方做额外处罚。
    pub async fn reject_join_request(
        &self,
        group_openid: &str,
        member_openid: &str,
        join_request_id: Option<&str>,
        reason: Option<&str>,
        block: bool,
    ) -> Result<(), AdapterError> {
        if group_openid.trim().is_empty() {
            return Err(AdapterError::protocol(
                "qq join rejection requires a group_openid",
            ));
        }
        if member_openid.trim().is_empty() {
            return Err(AdapterError::protocol(
                "qq join rejection requires a member_openid",
            ));
        }
        let mut body = serde_json::json!({ "op": "decline" });
        if let Some(join_request_id) = join_request_id
            .map(str::trim)
            .filter(|join_request_id| !join_request_id.is_empty())
        {
            body["join_request_id"] = serde_json::Value::String(join_request_id.to_owned());
        }
        if let Some(reason) = reason.map(str::trim).filter(|reason| !reason.is_empty()) {
            body["reject_reason"] = serde_json::Value::String(reason.to_owned());
        }
        if block {
            body["add_to_member_blacklist"] = serde_json::Value::Bool(true);
        }
        self.api
            .post_json(
                &format!("/v2/groups/{group_openid}/approval_join_request/{member_openid}"),
                &body,
            )
            .await?;
        Ok(())
    }

    /// 群管：把一个成员加入群黑名单。
    ///
    /// 官方端点 `POST /v2/groups/{group_openid}/member_blacklist`，请求体
    /// `{"op":"add","member_openids":["..."]}`。平台要求目标不在群中；接口目前
    /// 是内邀能力，未获白名单时平台返回 `11253`，这里原样映射为失败。
    pub async fn add_group_blacklist(
        &self,
        group_openid: &str,
        member_openid: &str,
    ) -> Result<(), AdapterError> {
        self.change_group_blacklist(group_openid, member_openid, "add")
            .await
    }

    /// 群管：把一个成员移出群黑名单。
    ///
    /// 与 [`Self::add_group_blacklist`] 同一个端点，`op=del`。
    pub async fn remove_group_blacklist(
        &self,
        group_openid: &str,
        member_openid: &str,
    ) -> Result<(), AdapterError> {
        self.change_group_blacklist(group_openid, member_openid, "del")
            .await
    }

    async fn change_group_blacklist(
        &self,
        group_openid: &str,
        member_openid: &str,
        op: &str,
    ) -> Result<(), AdapterError> {
        if group_openid.trim().is_empty() {
            return Err(AdapterError::protocol(
                "qq group blacklist requires a group_openid",
            ));
        }
        if member_openid.trim().is_empty() {
            return Err(AdapterError::protocol(
                "qq group blacklist requires a member_openid",
            ));
        }
        let body = serde_json::json!({
            "op": op,
            "member_openids": [member_openid],
        });
        let response = self
            .api
            .post_json(
                &format!("/v2/groups/{group_openid}/member_blacklist"),
                &body,
            )
            .await?;
        // 平台可能以 200 返回 `fail_openids`：不能把部分失败当成功，否则调用方
        // 会以为成员已经拉黑/移出。只报告数量，不把 openid 列表反复写进日志。
        if let Some(failed) = response
            .get("fail_openids")
            .and_then(|value| value.as_array())
            && !failed.is_empty()
        {
            return Err(AdapterError::protocol(format!(
                "qq group blacklist {op} failed for {} member(s)",
                failed.len()
            )));
        }
        Ok(())
    }

    /// 群聊富媒体：先上传到 `/v2/groups/{group_openid}/files`，再用
    /// `msg_type=7` 发送 `media.file_info`。
    ///
    /// 附件由宿主预检为绝对路径；这里用 [`OutboundFile`] 再复核一次 5 MiB 上限，
    /// 避免续发时文件变大后直接打爆平台请求。上传返回的 `file_info` 有 TTL：
    /// 本方法上传后立即发送，不缓存。
    pub async fn send_group_attachment(
        &self,
        group_openid: &str,
        msg_id: Option<&str>,
        content: &str,
        attachment: &AttachmentRef,
    ) -> Result<SendReceipt, AdapterError> {
        let file = OutboundFile::read(attachment.kind, &attachment.path)?;
        let file_info = self.upload_group_file(group_openid, &file).await?;
        self.send_media("groups", group_openid, msg_id, content, &file_info)
            .await
    }

    /// 单聊富媒体：上传到 `/v2/users/{user_openid}/files`，再发送 `msg_type=7`。
    pub async fn send_c2c_attachment(
        &self,
        user_openid: &str,
        msg_id: Option<&str>,
        content: &str,
        attachment: &AttachmentRef,
    ) -> Result<SendReceipt, AdapterError> {
        let file = OutboundFile::read(attachment.kind, &attachment.path)?;
        let file_info = self.upload_c2c_file(user_openid, &file).await?;
        self.send_media("users", user_openid, msg_id, content, &file_info)
            .await
    }

    /// 群聊文件上传：返回后续发消息要透传的 `file_info`。
    async fn upload_group_file(
        &self,
        group_openid: &str,
        file: &OutboundFile,
    ) -> Result<String, AdapterError> {
        if group_openid.trim().is_empty() {
            return Err(AdapterError::protocol(
                "qq group media upload requires a group_openid",
            ));
        }
        self.upload_file(&format!("/v2/groups/{group_openid}/files"), file)
            .await
    }

    /// 单聊文件上传：返回后续发消息要透传的 `file_info`。
    async fn upload_c2c_file(
        &self,
        user_openid: &str,
        file: &OutboundFile,
    ) -> Result<String, AdapterError> {
        if user_openid.trim().is_empty() {
            return Err(AdapterError::protocol(
                "qq c2c media upload requires a user_openid",
            ));
        }
        self.upload_file(&format!("/v2/users/{user_openid}/files"), file)
            .await
    }

    /// 上传公共实现：二进制直传（平台文档的 `file_data`），不依赖公网 URL。
    async fn upload_file(&self, path: &str, file: &OutboundFile) -> Result<String, AdapterError> {
        if file.bytes.is_empty() {
            return Err(AdapterError::protocol("qq media upload file is empty"));
        }
        let body = serde_json::json!({
            "file_type": qq_file_type(file.kind),
            "file_name": file.filename,
            "file_data": BASE64.encode(&file.bytes),
            "srv_send_msg": false,
        });
        let response = self.api.post_json(path, &body).await?;
        response
            .get("file_info")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_owned)
            .ok_or_else(|| {
                AdapterError::protocol("qq media upload response is missing `file_info`")
            })
    }

    /// 媒体消息公共实现：`msg_type=7`，正文作为 caption 可选。
    async fn send_media(
        &self,
        scope: &str,
        openid: &str,
        msg_id: Option<&str>,
        content: &str,
        file_info: &str,
    ) -> Result<SendReceipt, AdapterError> {
        if openid.trim().is_empty() {
            return Err(AdapterError::protocol(
                "qq media message requires an openid",
            ));
        }
        if file_info.trim().is_empty() {
            return Err(AdapterError::protocol(
                "qq media message requires a file_info",
            ));
        }
        if let Some(msg_id) = msg_id
            && msg_id.trim().is_empty()
        {
            return Err(AdapterError::protocol(
                "qq media passive reply requires the inbound message id (`d.id`)",
            ));
        }
        let mut body = serde_json::json!({
            "msg_type": 7,
            "media": { "file_info": file_info },
        });
        if !content.trim().is_empty() {
            body["content"] = Value::String(content.to_owned());
        }
        let msg_seq = match msg_id {
            Some(msg_id) => {
                body["msg_id"] = Value::String(msg_id.to_owned());
                let seq = self.seq.lock().await.next_seq(msg_id);
                body["msg_seq"] = Value::from(seq);
                Some(seq)
            }
            None => None,
        };
        let path = format!("/v2/{scope}/{openid}/messages");
        let response = self.api.post_json(&path, &body).await?;
        Ok(SendReceipt {
            message_id: response
                .get("id")
                .and_then(Value::as_str)
                .map(str::to_owned),
            msg_seq,
            reply_to: msg_id.map(str::to_owned),
        })
    }

    /// 群主动消息：`POST /v2/groups/{group_openid}/messages`（不带 `msg_id`）。
    ///
    /// 平台必须给机器人主动推送权限；没有权限时这里会把平台错误原样返回，不会
    /// 伪造成功回执。主动消息不使用 `msg_seq`。
    pub async fn send_group_active(
        &self,
        group_openid: &str,
        content: &str,
    ) -> Result<SendReceipt, AdapterError> {
        self.send_group_active_with_keyboard(group_openid, content, None)
            .await
    }

    /// 群主动消息 + 内嵌键盘。QQ 只在 markdown 消息上渲染按钮，所以有键盘时
    /// 与被动回复一样发 `msg_type=2`，只是不带 `msg_id` / `msg_seq`。
    pub async fn send_group_active_with_keyboard(
        &self,
        group_openid: &str,
        content: &str,
        keyboard: Option<&MessageKeyboard>,
    ) -> Result<SendReceipt, AdapterError> {
        self.send_active("groups", group_openid, content, keyboard)
            .await
    }

    /// 单聊主动消息：`POST /v2/users/{openid}/messages`（不带 `msg_id`）。
    pub async fn send_c2c_active(
        &self,
        user_openid: &str,
        content: &str,
    ) -> Result<SendReceipt, AdapterError> {
        self.send_c2c_active_with_keyboard(user_openid, content, None)
            .await
    }

    /// 单聊主动消息 + 内嵌键盘。
    pub async fn send_c2c_active_with_keyboard(
        &self,
        user_openid: &str,
        content: &str,
        keyboard: Option<&MessageKeyboard>,
    ) -> Result<SendReceipt, AdapterError> {
        self.send_active("users", user_openid, content, keyboard)
            .await
    }

    /// 主动消息的公共实现：没有 `msg_id`、没有 `msg_seq`。
    async fn send_active(
        &self,
        scope: &str,
        openid: &str,
        content: &str,
        keyboard: Option<&MessageKeyboard>,
    ) -> Result<SendReceipt, AdapterError> {
        if openid.trim().is_empty() {
            return Err(AdapterError::protocol(
                "qq active message requires an openid",
            ));
        }
        if content.trim().is_empty() {
            return Err(AdapterError::protocol(
                "qq active message content must not be empty",
            ));
        }
        let mut body = match keyboard {
            Some(_) => serde_json::json!({
                "markdown": { "content": content },
                "msg_type": 2,
            }),
            None => serde_json::json!({
                "content": content,
                "msg_type": 0,
            }),
        };
        if let Some(keyboard) = keyboard {
            body["keyboard"] = keyboard_value(keyboard);
        }
        let path = format!("/v2/{scope}/{openid}/messages");
        let response = self.api.post_json(&path, &body).await?;
        Ok(SendReceipt {
            message_id: response
                .get("id")
                .and_then(Value::as_str)
                .map(str::to_owned),
            msg_seq: None,
            reply_to: None,
        })
    }

    /// 真正发请求：拼路径、取 `msg_seq`、解析回执。
    async fn send_passive(
        &self,
        scope: &str,
        openid: &str,
        msg_id: &str,
        content: &str,
        keyboard: Option<&MessageKeyboard>,
    ) -> Result<SendReceipt, AdapterError> {
        if openid.trim().is_empty() {
            return Err(AdapterError::protocol(
                "qq passive reply requires an openid",
            ));
        }
        if msg_id.trim().is_empty() {
            return Err(AdapterError::protocol(
                "qq passive reply requires the inbound message id (`d.id`)",
            ));
        }
        if content.trim().is_empty() {
            return Err(AdapterError::protocol(
                "qq passive reply content must not be empty",
            ));
        }
        let msg_seq = self.seq.lock().await.next_seq(msg_id);
        // QQ 只在 markdown 消息上渲染消息按钮（`msg_type=2`）。纯文本 + keyboard
        // 会被平台接受但**不显示按钮**（实测：HTTP 200，客户端只看到文字），
        // 所以有键盘时整条消息必须是 markdown，且 `content` 必须为空。
        let mut body = match keyboard {
            Some(_) => serde_json::json!({
                "markdown": { "content": content },
                "msg_type": 2,
                "msg_id": msg_id,
                "msg_seq": msg_seq,
            }),
            None => serde_json::json!({
                "content": content,
                "msg_type": 0,
                "msg_id": msg_id,
                "msg_seq": msg_seq,
            }),
        };
        if let Some(keyboard) = keyboard {
            body["keyboard"] = keyboard_value(keyboard);
        }
        let path = format!("/v2/{scope}/{openid}/messages");
        let response = self.api.post_json(&path, &body).await?;
        Ok(SendReceipt {
            message_id: response
                .get("id")
                .and_then(Value::as_str)
                .map(str::to_owned),
            msg_seq: Some(msg_seq),
            reply_to: Some(msg_id.to_owned()),
        })
    }

    /// 覆盖机器的全局指令菜单（`PUT /v2/menu`，仅单聊可见）。
    ///
    /// 空列表是合法的：它会把菜单清空。失败不在这里吞掉 —— 调用方（订阅流程）
    /// 决定是让 `bot_start` 失败还是只记一条 warn；这里只如实返回。
    pub async fn set_menu(&self, items: &[QqMenuItem]) -> Result<(), AdapterError> {
        for item in items.iter().take(10) {
            let units = menu_name_units(&item.name);
            if units > 10 {
                return Err(AdapterError::protocol(format!(
                    "qq menu item name must be at most 10 units (one CJK char counts as 2; got {units})"
                )));
            }
            if item.command.trim().is_empty() {
                return Err(AdapterError::protocol(
                    "qq menu item command must not be empty",
                ));
            }
        }
        self.api.put_json("/v2/menu", &menu_value(items)).await?;
        Ok(())
    }
}

/// QQ 官方群禁言的平台上限：30 天（官方文档写明“最大禁言时长为 30 天”）。
const MAX_GROUP_MUTE_SECONDS: u32 = 30 * 24 * 60 * 60;

/// 平台无关附件分类 → QQ 富媒体 `file_type`。
///
/// QQ 没有独立的“视频”分类（项目侧也只有 image/audio/file）。`File` 统一按
/// `file_type=4` 发文件卡片；即使它是 mp4，也不会被猜成视频消息。
/// 解析入群申请列表响应；缺 `list` 或关键 ID 时明确报协议错误。
fn parse_join_request_page(response: &Value) -> Result<GroupJoinRequestPage, AdapterError> {
    let list = response
        .get("list")
        .and_then(Value::as_array)
        .ok_or_else(|| AdapterError::protocol("qq join request list response is missing `list`"))?;
    let mut requests = Vec::with_capacity(list.len());
    for item in list {
        requests.push(parse_join_request(item)?);
    }
    let next_cursor = response
        .get("next_cursor")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned();
    Ok(GroupJoinRequestPage {
        requests,
        next_cursor,
    })
}

/// 解析一条 `JoinRequest`。申请 ID 和申请人 openid 是审批必需字段，缺了就报错。
fn parse_join_request(item: &Value) -> Result<GroupJoinRequest, AdapterError> {
    let request_id = required_join_request_str(item, "join_request_id")?;
    let user = required_join_request_str(item, "member_openid")?;
    let verify = item.get("verify_info");
    let review_qa = verify
        .and_then(|verify| verify.get("review_qa_list"))
        .and_then(Value::as_array)
        .map(|list| {
            list.iter()
                .filter_map(|qa| {
                    Some(GroupJoinReviewQa {
                        question: qa.get("question")?.as_str()?.to_owned(),
                        answer: qa.get("answer")?.as_str()?.to_owned(),
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    Ok(GroupJoinRequest {
        request_id,
        user,
        username: optional_join_request_str(item, "username").unwrap_or_default(),
        apply_at: optional_join_request_str(item, "apply_at").unwrap_or_default(),
        apply_source: optional_join_request_str(item, "apply_source").unwrap_or_default(),
        invited_by: optional_join_request_str(item, "invited_by"),
        bot: item.get("bot").and_then(Value::as_bool).unwrap_or(false),
        verify_method: verify.and_then(|verify| optional_join_request_str(verify, "method")),
        verify_message: verify
            .and_then(|verify| optional_join_request_str(verify, "verify_message")),
        risk_tips: optional_join_request_str(item, "risk_tips"),
        review_qa,
    })
}

/// QQ 的成员列表游标是适配器自己的：平台只有 `cursor`、没有 `limit`，
/// 所以游标同时记录“当前平台页里的偏移”和“平台游标”。
fn parse_group_member_cursor(cursor: Option<&str>) -> Result<(usize, Option<&str>), AdapterError> {
    let Some(raw) = cursor.map(str::trim).filter(|cursor| !cursor.is_empty()) else {
        return Ok((0, None));
    };
    let rest = raw
        .strip_prefix("m:")
        .ok_or_else(|| AdapterError::protocol("qq group member cursor is not an adapter cursor"))?;
    let (offset, platform) = rest.split_once(':').ok_or_else(|| {
        AdapterError::protocol("qq group member cursor is missing its offset separator")
    })?;
    let offset = offset
        .parse::<usize>()
        .map_err(|_| AdapterError::protocol("qq group member cursor has a non-numeric offset"))?;
    Ok((offset, (!platform.is_empty()).then_some(platform)))
}

fn encode_group_member_cursor(offset: usize, platform_cursor: Option<&str>) -> String {
    format!("m:{offset}:{}", platform_cursor.unwrap_or_default())
}

fn slice_group_member_page(
    mut page: GroupMemberPage,
    offset: usize,
    limit: u32,
    platform_cursor: Option<&str>,
) -> GroupMemberPage {
    let total = page.members.len();
    let members: Vec<GroupMember> = page
        .members
        .into_iter()
        .skip(offset)
        .take(limit as usize)
        .collect();
    let consumed = offset.saturating_add(members.len());
    let next_cursor = if consumed < total {
        encode_group_member_cursor(consumed, platform_cursor)
    } else if page.next_cursor.is_empty() {
        String::new()
    } else {
        encode_group_member_cursor(0, Some(&page.next_cursor))
    };
    page.members = members;
    page.next_cursor = next_cursor;
    page
}

/// 解析群成员列表响应；缺 `members` 数组或成员 ID 时明确报协议错误。
fn parse_group_member_page(response: &Value) -> Result<GroupMemberPage, AdapterError> {
    let list = response
        .get("members")
        .and_then(Value::as_array)
        .ok_or_else(|| {
            AdapterError::protocol("qq group member list response is missing `members`")
        })?;
    let members = list
        .iter()
        .map(parse_group_member)
        .collect::<Result<Vec<_>, _>>()?;
    let next_cursor = response
        .get("next_cursor")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned();
    Ok(GroupMemberPage {
        members,
        next_cursor,
    })
}

fn parse_group_member(item: &Value) -> Result<GroupMember, AdapterError> {
    Ok(GroupMember {
        user: required_join_request_str(item, "member_openid")?,
        username: optional_join_request_str(item, "username").unwrap_or_default(),
        role: GroupMemberRole::from_platform(
            item.get("member_role")
                .and_then(Value::as_str)
                .unwrap_or(""),
        ),
        bot: item.get("bot").and_then(Value::as_bool),
        union_id: optional_join_request_str(item, "union_openid"),
        title: None,
    })
}

/// 解析群黑名单响应；缺 `users` 数组或用户 ID 时明确报协议错误。
fn checked_strategy_id(strategy_id: &str) -> Result<&str, AdapterError> {
    let strategy_id = strategy_id.trim();
    if strategy_id.is_empty() {
        return Err(AdapterError::protocol(
            "qq join approval strategy requires a strategy_id",
        ));
    }
    Ok(strategy_id)
}

fn create_strategy_body(request: &CreateJoinApprovalStrategy) -> Result<Value, AdapterError> {
    let mut body = Map::new();
    insert_group_selector(&mut body, &request.group_openids, &request.group_ids)?;
    body.insert("is_enable".into(), json!(on_off(request.is_enable)));
    if let Some(expire_at) = request.expire_at.as_deref().map(str::trim) {
        body.insert("expire_at".into(), json!(expire_at));
    }
    if let Some(remark) = request.remark.as_deref() {
        body.insert("remark".into(), json!(remark));
    }
    Ok(Value::Object(body))
}

fn update_strategy_body(request: &UpdateJoinApprovalStrategy) -> Result<Value, AdapterError> {
    let mut body = Map::new();
    if let Some(is_enable) = request.is_enable {
        body.insert("is_enable".into(), json!(on_off(is_enable)));
    }
    if let Some(expire_at) = request.expire_at.as_deref().map(str::trim) {
        body.insert("expire_at".into(), json!(expire_at));
    }
    if let Some(remark) = request.remark.as_deref() {
        body.insert("remark".into(), json!(remark));
    }
    if let Some(action) = &request.group_action {
        let op = action
            .op
            .ok_or_else(|| AdapterError::protocol("qq strategy group_action is missing op"))?;
        let mut group_action = Map::new();
        group_action.insert("op".into(), json!(op.as_str()));
        insert_group_selector(&mut group_action, &action.group_openids, &action.group_ids)?;
        body.insert("group_action".into(), Value::Object(group_action));
    }
    if body.is_empty() {
        return Err(AdapterError::protocol(
            "qq strategy update has no fields to send",
        ));
    }
    Ok(Value::Object(body))
}

fn whitelist_body(request: &UpdateJoinApprovalWhitelist) -> Result<Value, AdapterError> {
    if request.whitelist_users.is_empty() {
        return Err(AdapterError::protocol(
            "qq strategy whitelist update requires at least one user",
        ));
    }
    Ok(json!({
        "op": request.op.as_str(),
        "whitelist_users": request.whitelist_users,
    }))
}

fn insert_group_selector(
    body: &mut Map<String, Value>,
    group_openids: &[String],
    group_ids: &[String],
) -> Result<(), AdapterError> {
    match (group_openids.is_empty(), group_ids.is_empty()) {
        (true, true) => Err(AdapterError::protocol(
            "qq strategy requires group_openids or group_ids",
        )),
        (false, false) => Err(AdapterError::protocol(
            "qq strategy group_openids and group_ids are mutually exclusive",
        )),
        (false, true) => {
            body.insert("group_openids".into(), json!(group_openids));
            Ok(())
        }
        (true, false) => {
            let values = group_ids
                .iter()
                .map(|group_id| {
                    group_id.parse::<u64>().map(Value::from).map_err(|_| {
                        AdapterError::protocol(format!(
                            "qq strategy group id {group_id:?} is not a decimal u64"
                        ))
                    })
                })
                .collect::<Result<Vec<_>, _>>()?;
            body.insert("group_ids".into(), Value::Array(values));
            Ok(())
        }
    }
}

fn on_off(value: bool) -> &'static str {
    if value { "on" } else { "off" }
}

fn parse_strategy_page(response: &Value) -> Result<JoinApprovalStrategyPage, AdapterError> {
    let strategies = response
        .get("strategies")
        .and_then(Value::as_array)
        .ok_or_else(|| {
            AdapterError::protocol("qq strategy list response is missing `strategies`")
        })?;
    let strategies = strategies
        .iter()
        .map(parse_strategy)
        .collect::<Result<Vec<_>, _>>()?;
    let next_cursor = response
        .get("next_cursor")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned();
    Ok(JoinApprovalStrategyPage {
        strategies,
        next_cursor,
    })
}

fn parse_strategy(item: &Value) -> Result<JoinApprovalStrategy, AdapterError> {
    Ok(JoinApprovalStrategy {
        strategy_id: required_str(item, "strategy_id")?,
        group_openids: string_list(item, "group_openids")?,
        group_ids: numeric_string_list(item, "group_ids")?,
        whitelist_user_count: item
            .get("whitelist_user_count")
            .and_then(Value::as_u64)
            .unwrap_or_default(),
        is_enable: parse_enable(item, "is_enable")?,
        expire_at: optional_str(item, "expire_at").unwrap_or_default(),
        created_at: optional_str(item, "created_at").unwrap_or_default(),
        updated_at: optional_str(item, "updated_at").unwrap_or_default(),
        remark: optional_str(item, "remark").unwrap_or_default(),
    })
}

fn parse_strategy_created(response: &Value) -> Result<JoinApprovalStrategyCreated, AdapterError> {
    Ok(JoinApprovalStrategyCreated {
        strategy_id: required_str(response, "strategy_id")?,
        is_enable: parse_enable(response, "is_enable")?,
        expire_at: optional_str(response, "expire_at").unwrap_or_default(),
    })
}

fn parse_strategy_updated(response: &Value) -> Result<JoinApprovalStrategyUpdated, AdapterError> {
    Ok(JoinApprovalStrategyUpdated {
        is_enable: parse_enable(response, "is_enable")?,
        expire_at: optional_str(response, "expire_at").unwrap_or_default(),
    })
}

fn parse_whitelist_result(response: &Value) -> Result<JoinApprovalWhitelistResult, AdapterError> {
    Ok(JoinApprovalWhitelistResult {
        strategy_id: required_str(response, "strategy_id")?,
        whitelist_user_count: response
            .get("whitelist_user_count")
            .and_then(Value::as_u64)
            .unwrap_or_default(),
        updated_at: optional_str(response, "updated_at").unwrap_or_default(),
    })
}

fn required_str(item: &Value, key: &str) -> Result<String, AdapterError> {
    optional_str(item, key)
        .ok_or_else(|| AdapterError::protocol(format!("qq strategy response is missing `{key}`")))
}

fn optional_str(item: &Value, key: &str) -> Option<String> {
    item.get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
}

fn parse_enable(item: &Value, key: &str) -> Result<bool, AdapterError> {
    match optional_str(item, key).as_deref() {
        Some("on") => Ok(true),
        Some("off") => Ok(false),
        Some(other) => Err(AdapterError::protocol(format!(
            "qq strategy `{key}` must be on/off, got {other:?}"
        ))),
        None => Err(AdapterError::protocol(format!(
            "qq strategy response is missing `{key}`"
        ))),
    }
}

fn string_list(item: &Value, key: &str) -> Result<Vec<String>, AdapterError> {
    let Some(values) = item.get(key) else {
        return Ok(Vec::new());
    };
    let values = values
        .as_array()
        .ok_or_else(|| AdapterError::protocol(format!("qq strategy `{key}` must be an array")))?;
    values
        .iter()
        .map(|value| {
            value.as_str().map(str::to_owned).ok_or_else(|| {
                AdapterError::protocol(format!("qq strategy `{key}` contains a non-string"))
            })
        })
        .collect()
}

fn numeric_string_list(item: &Value, key: &str) -> Result<Vec<String>, AdapterError> {
    let Some(values) = item.get(key) else {
        return Ok(Vec::new());
    };
    let values = values
        .as_array()
        .ok_or_else(|| AdapterError::protocol(format!("qq strategy `{key}` must be an array")))?;
    values
        .iter()
        .map(|value| {
            if let Some(value) = value.as_str() {
                return Ok(value.to_owned());
            }
            value
                .as_u64()
                .map(|value| value.to_string())
                .ok_or_else(|| {
                    AdapterError::protocol(format!(
                        "qq strategy `{key}` contains a non-numeric value"
                    ))
                })
        })
        .collect()
}

fn parse_blacklist_page(response: &Value) -> Result<GroupBlacklistPage, AdapterError> {
    let users = response
        .get("users")
        .and_then(Value::as_array)
        .ok_or_else(|| AdapterError::protocol("qq group blacklist response is missing `users`"))?;
    let users = users
        .iter()
        .map(parse_blacklist_user)
        .collect::<Result<Vec<_>, _>>()?;
    let next_cursor = response
        .get("next_cursor")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned();
    Ok(GroupBlacklistPage { users, next_cursor })
}

fn parse_blacklist_user(item: &Value) -> Result<GroupBlacklistUser, AdapterError> {
    Ok(GroupBlacklistUser {
        user: required_blacklist_str(item, "member_openid")?,
        username: optional_join_request_str(item, "username").unwrap_or_default(),
        union_id: optional_join_request_str(item, "union_openid"),
        banned_at: optional_join_request_str(item, "banned_at").unwrap_or_default(),
        bot: item.get("bot").and_then(Value::as_bool).unwrap_or(false),
    })
}

fn required_blacklist_str(item: &Value, key: &str) -> Result<String, AdapterError> {
    optional_join_request_str(item, key).ok_or_else(|| {
        AdapterError::protocol(format!("qq group blacklist user is missing `{key}`"))
    })
}

fn required_join_request_str(item: &Value, key: &str) -> Result<String, AdapterError> {
    optional_join_request_str(item, key)
        .ok_or_else(|| AdapterError::protocol(format!("qq join request is missing `{key}`")))
}
fn optional_join_request_str(item: &Value, key: &str) -> Option<String> {
    item.get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
}

fn qq_file_type(kind: AttachmentKind) -> u8 {
    match kind {
        AttachmentKind::Image => 1,
        AttachmentKind::Audio => 3,
        AttachmentKind::File => 4,
    }
}

/// 频道 `file_image` 的 MIME。QQ 文档主要收 png/jpg；未知扩展名按二进制流上传，
/// 让平台自己判断/拒绝，不在本地猜成图片格式。
fn image_content_type(filename: &str) -> &'static str {
    let extension = std::path::Path::new(filename)
        .extension()
        .and_then(|value| value.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    match extension.as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" | "jpe" | "jfif" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "bmp" => "image/bmp",
        _ => "application/octet-stream",
    }
}

/// `now + seconds` 的 RFC3339 UTC 文本（形如 `2026-12-31T12:00:00Z`）。
///
/// QQ 的 `restrict_chat_setting` 只收 RFC3339 到期时间，不收“禁言多少秒”。项目没有
/// 引入日期库，这里用 Howard Hinnant 的 `civil_from_days` 做一次 UTC 日历换算；
/// 只处理从现在起算的未来时间，不做时区、闰秒和负数年份。
fn rfc3339_after_seconds(seconds: u64) -> String {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(0);
    let timestamp = now.saturating_add(seconds);
    let days = (timestamp / 86_400) as i64;
    let second_of_day = timestamp % 86_400;
    let (year, month, day) = civil_from_days(days);
    let hour = second_of_day / 3_600;
    let minute = (second_of_day % 3_600) / 60;
    let second = second_of_day % 60;
    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}Z")
}

/// Unix epoch 起的天数 → `(year, month, day)`（UTC）。
fn civil_from_days(days_since_epoch: i64) -> (i64, u32, u32) {
    let z = days_since_epoch + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let day_of_era = z - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let year = year_of_era + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_prime = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_prime + 2) / 5 + 1;
    let month = month_prime + if month_prime < 10 { 3 } else { -9 };
    let year = year + if month <= 2 { 1 } else { 0 };
    (year, month as u32, day as u32)
}

/// `msg_id → 已用到的 msg_seq` 的有界 LRU。
///
/// 用 `HashMap` + `VecDeque` 手写（容量几百，线性移动的代价可以忽略），
/// 不额外引入 LRU 依赖。
struct MsgSeqTable {
    capacity: usize,
    used: HashMap<String, u32>,
    order: VecDeque<String>,
}

impl MsgSeqTable {
    fn new(capacity: usize) -> Self {
        Self {
            // 0 会让表永远为空、msg_seq 恒为 1（平台判重复），所以兜到 1。
            capacity: capacity.max(1),
            used: HashMap::new(),
            order: VecDeque::new(),
        }
    }

    /// 取下一条 `msg_seq`（同一个 `msg_id` 从 1 开始自增）。
    fn next_seq(&mut self, msg_id: &str) -> u32 {
        if let Some(seq) = self.used.get_mut(msg_id) {
            let next = seq.saturating_add(1);
            *seq = next;
            self.touch(msg_id);
            return next;
        }
        self.used.insert(msg_id.to_owned(), 1);
        self.order.push_back(msg_id.to_owned());
        while self.order.len() > self.capacity {
            if let Some(evicted) = self.order.pop_front() {
                self.used.remove(&evicted);
            }
        }
        1
    }

    /// 把一个 key 移到队尾（LRU 语义）。
    fn touch(&mut self, msg_id: &str) {
        if let Some(index) = self.order.iter().position(|key| key == msg_id) {
            self.order.remove(index);
        }
        self.order.push_back(msg_id.to_owned());
    }

    /// 当前表大小（测试用）。
    #[cfg(test)]
    fn len(&self) -> usize {
        self.used.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn msg_seq_starts_at_one_and_increments_per_message() {
        let mut table = MsgSeqTable::new(8);
        assert_eq!(table.next_seq("MSG-A"), 1);
        assert_eq!(table.next_seq("MSG-A"), 2);
        assert_eq!(table.next_seq("MSG-A"), 3);
        // 不同 msg_id 各自从 1 开始。
        assert_eq!(table.next_seq("MSG-B"), 1);
    }

    #[test]
    fn msg_seq_table_stays_bounded_and_evicts_the_oldest() {
        let mut table = MsgSeqTable::new(2);
        assert_eq!(table.next_seq("MSG-1"), 1);
        assert_eq!(table.next_seq("MSG-2"), 1);
        // 表满（2 条），再插一条会挤掉最旧的 MSG-1。
        assert_eq!(table.next_seq("MSG-3"), 1);
        assert_eq!(table.len(), 2);
        // MSG-1 被挤掉后重新从 1 开始（这是有意的：超过容量的事件早已无法被动回复）。
        assert_eq!(table.next_seq("MSG-1"), 1);
        assert_eq!(table.len(), 2);
    }

    #[test]
    fn msg_seq_table_touch_keeps_recent_entries_alive() {
        let mut table = MsgSeqTable::new(2);
        table.next_seq("MSG-1");
        table.next_seq("MSG-2");
        // 碰一下 MSG-1，让它变成「最近使用」，于是被挤掉的是 MSG-2。
        assert_eq!(table.next_seq("MSG-1"), 2);
        table.next_seq("MSG-3");
        // MSG-1 被 touch 过，所以它是最新的、活了下来；被挤掉的是 MSG-2。
        assert_eq!(table.next_seq("MSG-1"), 3, "MSG-1 should have survived");
        assert_eq!(table.next_seq("MSG-2"), 1, "MSG-2 should have been evicted");
    }

    #[test]
    fn zero_capacity_is_clamped_instead_of_always_returning_one() {
        let mut table = MsgSeqTable::new(0);
        assert_eq!(table.next_seq("MSG-A"), 1);
        assert_eq!(table.next_seq("MSG-A"), 2);
    }

    #[test]
    fn civil_dates_match_known_epoch_anchors() {
        assert_eq!(civil_from_days(0), (1970, 1, 1));
        // 2024-01-01 是 epoch 后第 19723 天。
        assert_eq!(civil_from_days(19_723), (2024, 1, 1));
        // 2000-03-01 是闰年后的日期，用来钉住 2 月分支。
        assert_eq!(civil_from_days(11_017), (2000, 3, 1));
    }

    #[test]
    fn rfc3339_mute_deadline_is_utc_and_well_formed() {
        let text = rfc3339_after_seconds(600);
        assert!(text.ends_with('Z'), "{text}");
        assert_eq!(text.len(), 20, "{text}");
        assert_eq!(&text[4..5], "-");
        assert_eq!(&text[10..11], "T");
        assert_eq!(&text[19..20], "Z");
    }
}
