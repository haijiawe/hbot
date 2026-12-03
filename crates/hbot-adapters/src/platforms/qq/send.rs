//! 被动回复（[`QqSender`]）：`msg_seq` 维护 + 主动推送明确拒绝。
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
//! # 主动推送：不实现，且不假装成功
//!
//! 不带 `msg_id` 的主动推送有严格限额（**具体额度未核实**），而且失败形态与被动回复
//! 不同。本适配器**不实现**它：遇到主动推送路径直接返回
//! [`crate::error::AdapterError::Unsupported`]，绝不伪造一个「成功」的
//! [`SendReceipt`] —— 上层看到成功就会以为用户收到了消息。
//!
//! # 错误里不许有凭据
//!
//! 状态码映射在 [`crate::platforms::qq::api`]，那边只保留状态码与平台数字 `code`；
//! 这里拼的错误串只含路径与会话 ID。

use std::collections::{HashMap, VecDeque};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use hbot_core::MessageKeyboard;
use hbot_core::domain::ConversationKind;
use serde_json::Value;
use tokio::sync::Mutex;

use crate::error::AdapterError;
use crate::normalize::NormalizedInbound;
use crate::platforms::qq::api::ApiClient;
use crate::platforms::qq::keyboard::{QqMenuItem, keyboard_value, menu_name_units, menu_value};

/// 被动回复成功后的回执。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SendReceipt {
    /// 平台返回的新消息 ID（响应里的 `id`；平台没给时为 `None`）。
    pub message_id: Option<String>,
    /// 本次用的 `msg_seq`（同一个 `msg_id` 下从 1 开始自增）。
    pub msg_seq: u32,
    /// 被动回复绑定的那条入站消息 ID（事件的 `d.id`）。
    pub reply_to: String,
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

    /// 按归一化入站消息的会话类型自动选路径回复。
    ///
    /// - `kind == Group` → `/v2/groups/{conversation}/messages`
    /// - `kind == Private` → `/v2/users/{conversation}/messages`
    /// - `kind == Channel` / `Unknown` → [`AdapterError::Unsupported`]（频道发送路径与
    ///   凭据形态都未核实，不猜）
    /// - 不会话 ID 或没有 `reply_to` → 同样是 `Unsupported`，不是「主动推送」
    pub async fn reply(
        &self,
        message: &NormalizedInbound,
        content: &str,
    ) -> Result<SendReceipt, AdapterError> {
        let msg_id = message.reply_to.as_deref().ok_or_else(|| {
            AdapterError::unsupported(
                "qq passive reply requires the inbound message id (`d.id`); \
                 active push without `msg_id` is not implemented",
            )
        })?;
        if message.conversation_external_id.trim().is_empty() {
            return Err(AdapterError::unsupported(
                "qq passive reply requires a conversation openid",
            ));
        }
        match message.kind {
            ConversationKind::Group => {
                self.send_group_passive(&message.conversation_external_id, msg_id, content)
                    .await
            }
            ConversationKind::Private => {
                self.send_c2c_passive(&message.conversation_external_id, msg_id, content)
                    .await
            }
            ConversationKind::Channel | ConversationKind::Unknown => {
                Err(AdapterError::unsupported(
                    "qq passive reply is only implemented for group and c2c messages; \
                     channel messages need a different endpoint that has not been verified",
                ))
            }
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

    /// 群主动推送：**不实现**。
    ///
    /// 主动推送（不带 `msg_id`）有严格的限额且失败形态不同，本适配器刻意不提供。
    /// 这里返回 `Unsupported` 而不是「看起来成功」的回执。
    pub async fn send_group_active(
        &self,
        _group_openid: &str,
        _content: &str,
    ) -> Result<SendReceipt, AdapterError> {
        Err(AdapterError::unsupported(
            "qq active push (no `msg_id`) is not implemented; only passive replies are supported",
        ))
    }

    /// 单聊主动推送：**不实现**（原因同 [`Self::send_group_active`]）。
    pub async fn send_c2c_active(
        &self,
        _user_openid: &str,
        _content: &str,
    ) -> Result<SendReceipt, AdapterError> {
        Err(AdapterError::unsupported(
            "qq active push (no `msg_id`) is not implemented; only passive replies are supported",
        ))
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
            msg_seq,
            reply_to: msg_id.to_owned(),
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
