//! 群管动作的契约类型（`ctx.group.perform`）。
//!
//! 群管是**平台动作**，不是发消息：禁言、踢人、撤回、改名片都直接改变别人的
//! 账号状态，所以它比 `send` 多两道闸：
//!
//! 1. 清单必须显式列出允许的动作（`capabilities.group: ["mute", "kick"]`），
//!    不是写一个 `true` 就把整个平台后台交出去；
//! 2. 每一种动作的参数形状固定，缺字段、多字段、超长文本都在宿主侧拒绝，
//!    不把半成品请求交给适配器去猜。
//!
//! 这里只放契约和校验，真正的平台调用在适配器；`hbot-code` 只负责把
//! `ctx.group.perform(...)` 翻译成 [`GroupActionRequest`]。

use std::fmt;
use std::future::Future;
use std::pin::Pin;

use serde::{Deserialize, Serialize};

/// 平台用户 ID 的字节上限。
pub const MAX_GROUP_USER_BYTES: usize = 64;

/// 平台消息 ID 的字节上限。
pub const MAX_GROUP_MESSAGE_ID_BYTES: usize = 128;

/// 名片/头衔等文本字段的字节上限。
pub const MAX_GROUP_TEXT_BYTES: usize = 128;

/// 单次禁言的最大秒数（30 天）。
///
/// 平台通常允许更长，但“把一个人禁言十年”不是聊天机器人该做的默认动作；
/// 真需要长禁言应该在平台后台操作，而不是让一段 handler 代码代劳。
pub const MAX_GROUP_MUTE_SECONDS: u32 = 30 * 24 * 60 * 60;

/// 入群申请列表的默认页大小。
pub const DEFAULT_GROUP_JOIN_REQUEST_LIMIT: u32 = 20;

/// 入群申请列表的单页上限（QQ 官方限制）。
pub const MAX_GROUP_JOIN_REQUEST_LIMIT: u32 = 50;

/// 入群申请分页游标的字节上限。
pub const MAX_GROUP_JOIN_REQUEST_CURSOR_BYTES: usize = 256;

/// 群黑名单列表的默认页大小。
pub const DEFAULT_GROUP_BLACKLIST_LIMIT: u32 = 20;

/// 群黑名单列表的单页上限（QQ 官方限制）。
pub const MAX_GROUP_BLACKLIST_LIMIT: u32 = 100;

/// 群黑名单分页游标的字节上限。
pub const MAX_GROUP_BLACKLIST_CURSOR_BYTES: usize = 256;

/// 群管动作的种类。
///
/// 序列化名就是清单里写的名字（`"mute"` / `"set_card"` …），也是
/// `ctx.group.perform("mute", ...)` 的第一个参数。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GroupActionKind {
    /// 禁言成员。
    Mute,
    /// 解除禁言。
    Unmute,
    /// 踢出群。
    Kick,
    /// 撤回消息。
    Recall,
    /// 改群名片。
    SetCard,
    /// 设置/取消管理员。
    SetAdmin,
    /// 全员禁言开关。
    SetWholeBan,
    /// 设置群头衔。
    SetTitle,
    /// 通过一条入群申请。
    ApproveJoin,
    /// 拒绝一条入群申请；`text` 可带拒绝理由。
    RejectJoin,
    /// 把成员加入群黑名单（QQ 官方群黑名单）。
    AddBlacklist,
    /// 把成员移出群黑名单。
    RemoveBlacklist,
}

impl GroupActionKind {
    /// 清单/JS 里使用的稳定名字。
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Mute => "mute",
            Self::Unmute => "unmute",
            Self::Kick => "kick",
            Self::Recall => "recall",
            Self::SetCard => "set_card",
            Self::SetAdmin => "set_admin",
            Self::SetWholeBan => "set_whole_ban",
            Self::SetTitle => "set_title",
            Self::ApproveJoin => "approve_join",
            Self::RejectJoin => "reject_join",
            Self::AddBlacklist => "add_blacklist",
            Self::RemoveBlacklist => "remove_blacklist",
        }
    }

    /// 从清单/JS 字符串解析；未知动作返回 `None`。
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "mute" => Some(Self::Mute),
            "unmute" => Some(Self::Unmute),
            "kick" => Some(Self::Kick),
            "recall" => Some(Self::Recall),
            "set_card" => Some(Self::SetCard),
            "set_admin" => Some(Self::SetAdmin),
            "set_whole_ban" => Some(Self::SetWholeBan),
            "set_title" => Some(Self::SetTitle),
            "approve_join" => Some(Self::ApproveJoin),
            "reject_join" => Some(Self::RejectJoin),
            "add_blacklist" => Some(Self::AddBlacklist),
            "remove_blacklist" => Some(Self::RemoveBlacklist),
            _ => None,
        }
    }

    /// 这个动作是否需要一个目标用户。
    #[must_use]
    pub fn needs_user(self) -> bool {
        !matches!(self, Self::Recall | Self::SetWholeBan)
    }
}

impl fmt::Display for GroupActionKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// 一条群管请求。
///
/// 参数用 `Option` 摊平而不是每种动作一个结构体，是为了让 JS 侧只有一个
/// `perform(action, options)` 入口；校验函数负责把“这个动作不需要的字段”
/// 拒掉，避免调用方把 `user` 和 `message_id` 混着传给撤回。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GroupActionRequest {
    /// 目标会话的平台外部 ID（群号/频道 ID），不是库里的 UUID。
    pub conversation: String,
    /// 要执行的动作。
    pub action: GroupActionKind,
    /// 目标用户 ID；`mute` / `kick` / `set_card` 等需要。
    pub user: Option<String>,
    /// 平台消息 ID；`recall` 需要。
    pub message_id: Option<String>,
    /// 平台入群申请句柄；`approve_join` / `reject_join` 可选，OneBot 必须给。
    pub request_id: Option<String>,
    /// 平台入群申请子类型（OneBot 的 `add` / `invite`）；OneBot 审批必须给。
    pub request_sub_type: Option<String>,
    /// 拒绝入群时是否同时加入群黑名单；仅 QQ 官方支持，其它平台收到 `true` 会明确拒绝。
    pub add_to_member_blacklist: Option<bool>,
    /// 文本参数：名片、头衔、拒绝理由。
    pub text: Option<String>,
    /// 禁言秒数；`mute` 需要，`unmute` 不允许带非零值。
    pub duration_seconds: Option<u32>,
    /// 开关参数；`set_admin` / `set_whole_ban` 需要。
    pub enabled: Option<bool>,
}

impl GroupActionRequest {
    /// 构造一条只带动作和会话的请求，其余字段由调用方补。
    #[must_use]
    pub fn new(conversation: impl Into<String>, action: GroupActionKind) -> Self {
        Self {
            conversation: conversation.into(),
            action,
            user: None,
            message_id: None,
            request_id: None,
            request_sub_type: None,
            add_to_member_blacklist: None,
            text: None,
            duration_seconds: None,
            enabled: None,
        }
    }

    /// 补平台入群申请句柄（OneBot 的 `flag`）。
    #[must_use]
    pub fn with_request_id(mut self, request_id: impl Into<String>) -> Self {
        self.request_id = Some(request_id.into());
        self
    }

    /// 补平台入群申请子类型（OneBot 的 `add` / `invite`）。
    #[must_use]
    pub fn with_request_sub_type(mut self, request_sub_type: impl Into<String>) -> Self {
        self.request_sub_type = Some(request_sub_type.into());
        self
    }

    /// 拒绝入群时同时拉黑（仅 QQ 官方支持）。
    #[must_use]
    pub fn with_add_to_member_blacklist(mut self, blacklist: bool) -> Self {
        self.add_to_member_blacklist = Some(blacklist);
        self
    }

    /// 补目标用户。
    #[must_use]
    pub fn with_user(mut self, user: impl Into<String>) -> Self {
        self.user = Some(user.into());
        self
    }

    /// 补消息 ID。
    #[must_use]
    pub fn with_message_id(mut self, message_id: impl Into<String>) -> Self {
        self.message_id = Some(message_id.into());
        self
    }

    /// 补文本。
    #[must_use]
    pub fn with_text(mut self, text: impl Into<String>) -> Self {
        self.text = Some(text.into());
        self
    }

    /// 补时长。
    #[must_use]
    pub fn with_duration_seconds(mut self, seconds: u32) -> Self {
        self.duration_seconds = Some(seconds);
        self
    }

    /// 补开关。
    #[must_use]
    pub fn with_enabled(mut self, enabled: bool) -> Self {
        self.enabled = Some(enabled);
        self
    }
}

/// 入群申请里的一组审核问答。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GroupJoinReviewQa {
    /// 管理员设置的问题。
    pub question: String,
    /// 申请人填写的答案。
    pub answer: String,
}

/// 一条归一化的入群申请。
///
/// 字段只保留宿主和功能包真正会用的部分：申请句柄、申请人、时间、来源、
/// 验证信息与平台安全提示。`union_openid` 等平台内部标识不进入契约。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GroupJoinRequest {
    /// 平台申请 ID；审批时原样回传（QQ 的 `join_request_id`）。
    pub request_id: String,
    /// 申请人平台 ID。
    pub user: String,
    /// 申请人昵称。
    pub username: String,
    /// 申请时间（平台原始 RFC3339 字符串）。
    pub apply_at: String,
    /// 申请来源：`self_apply` / `invited` 等。
    pub apply_source: String,
    /// 邀请人平台 ID；仅被邀请时存在。
    pub invited_by: Option<String>,
    /// 申请人是否是机器人账号。
    pub bot: bool,
    /// 入群验证方式：`verify_message` / `admin_review_qa` 等。
    pub verify_method: Option<String>,
    /// 验证消息；仅验证消息方式可能携带。
    pub verify_message: Option<String>,
    /// 平台安全提示；可疑申请才返回。
    pub risk_tips: Option<String>,
    /// 管理员问答；仅问答验证方式可能携带。
    pub review_qa: Vec<GroupJoinReviewQa>,
}

/// 一页入群申请。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GroupJoinRequestPage {
    /// 本页申请。
    pub requests: Vec<GroupJoinRequest>,
    /// 下一页游标；空串表示已经到末页。
    pub next_cursor: String,
}

/// 群黑名单里的一个用户。
///
/// 只保留调用方做展示/解禁需要的字段；平台的 `union_openid` 是可选标识，
/// 不参与本地判定。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GroupBlacklistUser {
    /// 用户平台 ID（QQ 的 `member_openid`）。
    pub user: String,
    /// 用户昵称；平台没给时为空串。
    pub username: String,
    /// 平台统一标识；平台没给时不出现。
    pub union_id: Option<String>,
    /// 拉黑时间（平台原始 RFC3339 字符串）。
    pub banned_at: String,
    /// 是否是机器人账号。
    pub bot: bool,
}

/// 一页群黑名单。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GroupBlacklistPage {
    /// 本页用户。
    pub users: Vec<GroupBlacklistUser>,
    /// 下一页游标；空串表示已经到末页。
    pub next_cursor: String,
}

/// 群信息查询的错误。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GroupQueryError {
    /// 清单完全没有声明 `capabilities.group`。
    NotDeclared,
    /// 清单没有声明入群审批所需的动作。
    Denied {
        /// 人话原因。
        reason: String,
    },
    /// 适配器/平台不支持这个查询。
    Unsupported {
        /// 人话原因。
        reason: String,
    },
    /// 参数不合法。
    Invalid {
        /// 具体哪里错了。
        message: String,
    },
    /// 宿主没有装配查询出口。
    Unavailable {
        /// 具体原因。
        reason: String,
    },
    /// 平台调用失败。
    Failed {
        /// 具体原因。
        message: String,
    },
}

impl GroupQueryError {
    /// 稳定的错误码；与群管动作共用前缀。
    #[must_use]
    pub fn code(&self) -> &'static str {
        match self {
            Self::NotDeclared => "HBOT_GROUP_NOT_DECLARED",
            Self::Denied { .. } => "HBOT_GROUP_DENIED",
            Self::Unsupported { .. } => "HBOT_GROUP_UNSUPPORTED",
            Self::Invalid { .. } => "HBOT_GROUP_INVALID",
            Self::Unavailable { .. } => "HBOT_GROUP_UNAVAILABLE",
            Self::Failed { .. } => "HBOT_GROUP_FAILED",
        }
    }
}

impl fmt::Display for GroupQueryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.code())?;
        match self {
            Self::NotDeclared => {
                write!(f, ": 项目没有声明 capabilities.group，不能查询群列表")
            }
            Self::Denied { reason } => write!(f, ": {reason}"),
            Self::Unsupported { reason } => write!(f, ": 平台不支持该群列表查询：{reason}"),
            Self::Invalid { message } | Self::Failed { message } => write!(f, ": {message}"),
            Self::Unavailable { reason } => write!(f, ": {reason}"),
        }
    }
}

impl std::error::Error for GroupQueryError {}

/// 群管动作的执行错误。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GroupActionError {
    /// 清单完全没有声明 `capabilities.group`。
    NotDeclared,
    /// 清单声明了群管，但没有列出这个动作。
    Denied {
        /// 被拒绝的动作。
        action: GroupActionKind,
    },
    /// 适配器/平台不支持这个动作。
    Unsupported {
        /// 不支持的动作。
        action: GroupActionKind,
        /// 人话原因，给日志和 UI。
        reason: String,
    },
    /// 参数不合法。
    Invalid {
        /// 具体哪里错了。
        message: String,
    },
    /// 宿主没有装配平台动作出口。
    Unavailable {
        /// 具体原因。
        reason: String,
    },
    /// 平台调用失败。
    Failed {
        /// 具体原因。
        message: String,
    },
}

impl GroupActionError {
    /// 稳定的错误码，生成代码侧只能靠它分辨原因。
    #[must_use]
    pub fn code(&self) -> &'static str {
        match self {
            Self::NotDeclared => "HBOT_GROUP_NOT_DECLARED",
            Self::Denied { .. } => "HBOT_GROUP_DENIED",
            Self::Unsupported { .. } => "HBOT_GROUP_UNSUPPORTED",
            Self::Invalid { .. } => "HBOT_GROUP_INVALID",
            Self::Unavailable { .. } => "HBOT_GROUP_UNAVAILABLE",
            Self::Failed { .. } => "HBOT_GROUP_FAILED",
        }
    }
}

impl fmt::Display for GroupActionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.code())?;
        match self {
            Self::NotDeclared => write!(f, ": 项目没有声明 capabilities.group，不能执行群管动作"),
            Self::Denied { action } => write!(
                f,
                ": capabilities.group 没有列出 `{action}`；要用它请先写进清单"
            ),
            Self::Unsupported { action, reason } => {
                write!(f, ": 平台不支持群管动作 `{action}`：{reason}")
            }
            Self::Invalid { message } | Self::Failed { message } => write!(f, ": {message}"),
            Self::Unavailable { reason } => write!(f, ": {reason}"),
        }
    }
}

impl std::error::Error for GroupActionError {}

/// 平台动作出口的异步回调。
pub type GroupActionFuture<'a> =
    Pin<Box<dyn Future<Output = Result<(), GroupActionError>> + Send + 'a>>;

/// 宿主实现这个端口，把请求交给当前 Bot 的适配器。
pub trait GroupActionSink: Send + Sync {
    /// 执行一条群管动作。
    fn perform<'a>(&'a self, request: &'a GroupActionRequest) -> GroupActionFuture<'a>;
}

/// 入群申请查询的异步回调。
pub type GroupJoinRequestFuture<'a> =
    Pin<Box<dyn Future<Output = Result<GroupJoinRequestPage, GroupQueryError>> + Send + 'a>>;

/// 群黑名单查询的异步回调。
pub type GroupBlacklistFuture<'a> =
    Pin<Box<dyn Future<Output = Result<GroupBlacklistPage, GroupQueryError>> + Send + 'a>>;

/// 宿主实现这个端口，把群维度的只读列表交给当前 Bot 的适配器。
///
/// 查询和群管动作分开：能踢人/审批不等于能读全群黑名单，授权在 `GroupSlot`
/// 各自按动作白名单判断。
pub trait GroupQuerySink: Send + Sync {
    /// 拉取一页入群申请。
    fn list_join_requests<'a>(
        &'a self,
        conversation: &'a str,
        cursor: Option<&'a str>,
        limit: u32,
    ) -> GroupJoinRequestFuture<'a>;

    /// 拉取一页群黑名单。
    fn list_blacklist<'a>(
        &'a self,
        conversation: &'a str,
        cursor: Option<&'a str>,
        limit: u32,
    ) -> GroupBlacklistFuture<'a>;

    /// 拉取一页群成员。
    ///
    /// 默认 `Unsupported`：没有成员列表接口的平台必须明确失败，不能返回空数组让
    /// 调用方误以为“这个群一个人都没有”。
    fn list_members<'a>(
        &'a self,
        _conversation: &'a str,
        _cursor: Option<&'a str>,
        _limit: u32,
    ) -> crate::group_member::GroupMemberFuture<'a> {
        Box::pin(async {
            Err(GroupQueryError::Unsupported {
                reason: "当前平台适配器没有实现群成员列表查询".into(),
            })
        })
    }
}

/// 校验入群申请列表查询，返回生效的页大小。
pub fn validate_join_request_query(
    conversation: &str,
    cursor: Option<&str>,
    limit: Option<u32>,
) -> Result<u32, GroupQueryError> {
    if conversation.trim().is_empty() {
        return Err(invalid_query("conversation 不能为空"));
    }
    if conversation.len() > crate::bot_egress::MAX_CONVERSATION_ID_BYTES {
        return Err(invalid_query("conversation 太长"));
    }
    if let Some(cursor) = cursor {
        if cursor.trim().is_empty() {
            return Err(invalid_query("cursor 不能是空白字符串；首页请传 undefined"));
        }
        if cursor.len() > MAX_GROUP_JOIN_REQUEST_CURSOR_BYTES {
            return Err(invalid_query("cursor 太长"));
        }
    }
    let limit = limit.unwrap_or(DEFAULT_GROUP_JOIN_REQUEST_LIMIT);
    if !(1..=MAX_GROUP_JOIN_REQUEST_LIMIT).contains(&limit) {
        return Err(invalid_query(format!(
            "limit 必须在 1..={MAX_GROUP_JOIN_REQUEST_LIMIT} 之间"
        )));
    }
    Ok(limit)
}

/// 校验群黑名单查询，返回生效的页大小。
pub fn validate_group_blacklist_query(
    conversation: &str,
    cursor: Option<&str>,
    limit: Option<u32>,
) -> Result<u32, GroupQueryError> {
    if conversation.trim().is_empty() {
        return Err(invalid_query("conversation 不能为空"));
    }
    if conversation.len() > crate::bot_egress::MAX_CONVERSATION_ID_BYTES {
        return Err(invalid_query("conversation 太长"));
    }
    if let Some(cursor) = cursor {
        if cursor.trim().is_empty() {
            return Err(invalid_query("cursor 不能是空白字符串；首页请传 undefined"));
        }
        if cursor.len() > MAX_GROUP_BLACKLIST_CURSOR_BYTES {
            return Err(invalid_query("cursor 太长"));
        }
    }
    let limit = limit.unwrap_or(DEFAULT_GROUP_BLACKLIST_LIMIT);
    if !(1..=MAX_GROUP_BLACKLIST_LIMIT).contains(&limit) {
        return Err(invalid_query(format!(
            "limit 必须在 1..={MAX_GROUP_BLACKLIST_LIMIT} 之间"
        )));
    }
    Ok(limit)
}

fn invalid_query(message: impl Into<String>) -> GroupQueryError {
    GroupQueryError::Invalid {
        message: message.into(),
    }
}

/// 校验一条群管请求。
///
/// 规则按动作分开，不做“宽松兼容”：多给的字段也拒绝。这样调用方在开发期就能
/// 发现自己把 `message_id` 传给了禁言，而不是等平台返回一个看不懂的错误。
pub fn validate_group_action(request: &GroupActionRequest) -> Result<(), GroupActionError> {
    if request.conversation.trim().is_empty() {
        return Err(invalid("conversation 不能为空"));
    }
    if request.conversation.len() > crate::bot_egress::MAX_CONVERSATION_ID_BYTES {
        return Err(invalid("conversation 太长"));
    }
    if let Some(user) = &request.user {
        if user.trim().is_empty() {
            return Err(invalid("user 不能为空"));
        }
        if user.len() > MAX_GROUP_USER_BYTES {
            return Err(invalid("user 太长"));
        }
        if user.chars().any(char::is_whitespace) {
            return Err(invalid("user 不能包含空白"));
        }
    }
    if let Some(message_id) = &request.message_id {
        if message_id.trim().is_empty() {
            return Err(invalid("message_id 不能为空"));
        }
        if message_id.len() > MAX_GROUP_MESSAGE_ID_BYTES {
            return Err(invalid("message_id 太长"));
        }
    }
    if let Some(request_id) = &request.request_id {
        if request_id.trim().is_empty() {
            return Err(invalid("request_id 不能为空"));
        }
        if request_id.len() > MAX_GROUP_MESSAGE_ID_BYTES {
            return Err(invalid("request_id 太长"));
        }
    }
    if let Some(sub_type) = &request.request_sub_type {
        if sub_type.trim().is_empty() {
            return Err(invalid("request_sub_type 不能为空"));
        }
        if sub_type.len() > 16 {
            return Err(invalid("request_sub_type 太长"));
        }
    }
    if let Some(text) = &request.text
        && text.len() > MAX_GROUP_TEXT_BYTES
    {
        return Err(invalid("text 太长"));
    }
    if request.action != GroupActionKind::RejectJoin && request.add_to_member_blacklist.is_some() {
        return Err(invalid(format!(
            "{} 不接受 add_to_member_blacklist（只有 reject_join 可以拒绝并拉黑）",
            request.action
        )));
    }

    match request.action {
        GroupActionKind::Mute => {
            require_user(request)?;
            match request.duration_seconds {
                Some(seconds) if (1..=MAX_GROUP_MUTE_SECONDS).contains(&seconds) => {}
                Some(_) => {
                    return Err(invalid(format!(
                        "mute 的 duration_seconds 必须在 1..={MAX_GROUP_MUTE_SECONDS} 之间"
                    )));
                }
                None => return Err(invalid("mute 需要 duration_seconds")),
            }
            reject_message_id(request)?;
            reject_request_id(request)?;
            reject_text(request)?;
            reject_enabled(request)?;
        }
        GroupActionKind::Unmute => {
            require_user(request)?;
            if matches!(request.duration_seconds, Some(seconds) if seconds != 0) {
                return Err(invalid("unmute 不能带非零 duration_seconds"));
            }
            reject_message_id(request)?;
            reject_request_id(request)?;
            reject_text(request)?;
            reject_enabled(request)?;
        }
        GroupActionKind::Kick => {
            require_user(request)?;
            reject_message_id(request)?;
            reject_request_id(request)?;
            reject_text(request)?;
            reject_duration(request)?;
            reject_enabled(request)?;
        }
        GroupActionKind::Recall => {
            if request.message_id.is_none() {
                return Err(invalid("recall 需要 message_id"));
            }
            reject_user(request)?;
            reject_request_id(request)?;
            reject_text(request)?;
            reject_duration(request)?;
            reject_enabled(request)?;
        }
        GroupActionKind::SetCard => {
            require_user(request)?;
            if request.text.is_none() {
                return Err(invalid("set_card 需要 text（空串表示清除名片）"));
            }
            if request.text.as_deref().is_some_and(|text| text.len() > 64) {
                return Err(invalid("set_card 的 text 不能超过 64 字节"));
            }
            reject_message_id(request)?;
            reject_request_id(request)?;
            reject_duration(request)?;
            reject_enabled(request)?;
        }
        GroupActionKind::SetAdmin => {
            require_user(request)?;
            if request.enabled.is_none() {
                return Err(invalid("set_admin 需要 enabled"));
            }
            reject_message_id(request)?;
            reject_request_id(request)?;
            reject_text(request)?;
            reject_duration(request)?;
        }
        GroupActionKind::SetWholeBan => {
            if request.enabled.is_none() {
                return Err(invalid("set_whole_ban 需要 enabled"));
            }
            reject_user(request)?;
            reject_message_id(request)?;
            reject_request_id(request)?;
            reject_text(request)?;
            reject_duration(request)?;
        }
        GroupActionKind::SetTitle => {
            require_user(request)?;
            match request.text.as_deref() {
                Some(title) if !title.trim().is_empty() && title.len() <= 30 => {}
                Some(_) => return Err(invalid("set_title 的 text 必须在 1..=30 字节之间")),
                None => return Err(invalid("set_title 需要 text")),
            }
            reject_message_id(request)?;
            reject_request_id(request)?;
            reject_duration(request)?;
            reject_enabled(request)?;
        }
        GroupActionKind::ApproveJoin => {
            require_user(request)?;
            reject_message_id(request)?;
            reject_text(request)?;
            reject_duration(request)?;
            reject_enabled(request)?;
        }
        GroupActionKind::RejectJoin => {
            require_user(request)?;
            reject_message_id(request)?;
            reject_duration(request)?;
            reject_enabled(request)?;
        }
        GroupActionKind::AddBlacklist | GroupActionKind::RemoveBlacklist => {
            require_user(request)?;
            reject_message_id(request)?;
            reject_request_id(request)?;
            reject_text(request)?;
            reject_duration(request)?;
            reject_enabled(request)?;
        }
    }

    Ok(())
}

fn invalid(message: impl Into<String>) -> GroupActionError {
    GroupActionError::Invalid {
        message: message.into(),
    }
}

fn require_user(request: &GroupActionRequest) -> Result<(), GroupActionError> {
    if request.user.is_none() {
        Err(invalid(format!("{} 需要 user", request.action)))
    } else {
        Ok(())
    }
}

fn reject_user(request: &GroupActionRequest) -> Result<(), GroupActionError> {
    if request.user.is_some() {
        Err(invalid(format!("{} 不接受 user", request.action)))
    } else {
        Ok(())
    }
}

fn reject_message_id(request: &GroupActionRequest) -> Result<(), GroupActionError> {
    if request.message_id.is_some() {
        Err(invalid(format!("{} 不接受 message_id", request.action)))
    } else {
        Ok(())
    }
}

fn reject_request_id(request: &GroupActionRequest) -> Result<(), GroupActionError> {
    if request.request_id.is_some() || request.request_sub_type.is_some() {
        Err(invalid(format!(
            "{} 不接受 request_id / request_sub_type",
            request.action
        )))
    } else {
        Ok(())
    }
}

fn reject_text(request: &GroupActionRequest) -> Result<(), GroupActionError> {
    if request.text.is_some() {
        Err(invalid(format!("{} 不接受 text", request.action)))
    } else {
        Ok(())
    }
}

fn reject_duration(request: &GroupActionRequest) -> Result<(), GroupActionError> {
    if request.duration_seconds.is_some() {
        Err(invalid(format!(
            "{} 不接受 duration_seconds",
            request.action
        )))
    } else {
        Ok(())
    }
}

fn reject_enabled(request: &GroupActionRequest) -> Result<(), GroupActionError> {
    if request.enabled.is_some() {
        Err(invalid(format!("{} 不接受 enabled", request.action)))
    } else {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_every_action_name() {
        for action in [
            GroupActionKind::Mute,
            GroupActionKind::Unmute,
            GroupActionKind::Kick,
            GroupActionKind::Recall,
            GroupActionKind::SetCard,
            GroupActionKind::SetAdmin,
            GroupActionKind::SetWholeBan,
            GroupActionKind::SetTitle,
            GroupActionKind::ApproveJoin,
            GroupActionKind::RejectJoin,
            GroupActionKind::AddBlacklist,
            GroupActionKind::RemoveBlacklist,
        ] {
            assert_eq!(GroupActionKind::parse(action.as_str()), Some(action));
        }
        assert_eq!(GroupActionKind::parse("ban"), None);
    }

    #[test]
    fn join_request_query_defaults_and_bounds() {
        assert_eq!(
            validate_join_request_query("g1", None, None),
            Ok(DEFAULT_GROUP_JOIN_REQUEST_LIMIT)
        );
        assert_eq!(
            validate_join_request_query("g1", Some("c1"), Some(50)),
            Ok(50)
        );
        assert!(validate_join_request_query("g1", None, Some(0)).is_err());
        assert!(validate_join_request_query("g1", None, Some(51)).is_err());
        assert!(validate_join_request_query("g1", Some("   "), None).is_err());
        assert!(validate_join_request_query("", None, None).is_err());
    }

    #[test]
    fn blacklist_query_defaults_and_bounds() {
        assert_eq!(
            validate_group_blacklist_query("g1", None, None),
            Ok(DEFAULT_GROUP_BLACKLIST_LIMIT)
        );
        assert_eq!(
            validate_group_blacklist_query("g1", Some("c1"), Some(100)),
            Ok(100)
        );
        assert!(validate_group_blacklist_query("g1", None, Some(0)).is_err());
        assert!(validate_group_blacklist_query("g1", None, Some(101)).is_err());
        assert!(validate_group_blacklist_query("g1", Some("   "), None).is_err());
        assert!(validate_group_blacklist_query("", None, None).is_err());
    }

    #[test]
    fn mute_requires_user_and_positive_duration() {
        let base = GroupActionRequest::new("g1", GroupActionKind::Mute).with_user("42");
        assert!(validate_group_action(&base.clone().with_duration_seconds(600)).is_ok());
        assert!(validate_group_action(&base).is_err());
        assert!(validate_group_action(&base.clone().with_duration_seconds(0)).is_err());
        assert!(
            validate_group_action(&base.with_duration_seconds(MAX_GROUP_MUTE_SECONDS + 1)).is_err()
        );
    }

    #[test]
    fn action_specific_fields_are_rejected() {
        let recall = GroupActionRequest::new("g1", GroupActionKind::Recall)
            .with_message_id("m1")
            .with_user("42");
        assert!(validate_group_action(&recall).is_err());

        let kick = GroupActionRequest::new("g1", GroupActionKind::Kick)
            .with_user("42")
            .with_text("bye");
        assert!(validate_group_action(&kick).is_err());

        let whole_ban = GroupActionRequest::new("g1", GroupActionKind::SetWholeBan)
            .with_user("42")
            .with_enabled(true);
        assert!(validate_group_action(&whole_ban).is_err());

        let add_blacklist =
            GroupActionRequest::new("g1", GroupActionKind::AddBlacklist).with_user("member-openid");
        assert!(validate_group_action(&add_blacklist).is_ok());

        let remove_blacklist = GroupActionRequest::new("g1", GroupActionKind::RemoveBlacklist)
            .with_user("member-openid");
        assert!(validate_group_action(&remove_blacklist).is_ok());

        let blacklist_without_user = GroupActionRequest::new("g1", GroupActionKind::AddBlacklist);
        assert!(validate_group_action(&blacklist_without_user).is_err());

        let blacklist_with_text = GroupActionRequest::new("g1", GroupActionKind::AddBlacklist)
            .with_user("member-openid")
            .with_text("why");
        assert!(validate_group_action(&blacklist_with_text).is_err());

        let blacklist_with_block = GroupActionRequest::new("g1", GroupActionKind::AddBlacklist)
            .with_user("member-openid")
            .with_add_to_member_blacklist(true);
        assert!(validate_group_action(&blacklist_with_block).is_err());
    }

    #[test]
    fn card_and_title_have_their_own_lengths() {
        let card = GroupActionRequest::new("g1", GroupActionKind::SetCard)
            .with_user("42")
            .with_text("x".repeat(64));
        assert!(validate_group_action(&card).is_ok());

        let long_card = GroupActionRequest::new("g1", GroupActionKind::SetCard)
            .with_user("42")
            .with_text("x".repeat(65));
        assert!(validate_group_action(&long_card).is_err());

        let title = GroupActionRequest::new("g1", GroupActionKind::SetTitle)
            .with_user("42")
            .with_text("x".repeat(30));
        assert!(validate_group_action(&title).is_ok());

        let long_title = GroupActionRequest::new("g1", GroupActionKind::SetTitle)
            .with_user("42")
            .with_text("x".repeat(31));
        assert!(validate_group_action(&long_title).is_err());
    }

    #[test]
    fn join_approval_requires_a_member_and_allows_a_reject_reason() {
        let approve =
            GroupActionRequest::new("g1", GroupActionKind::ApproveJoin).with_user("member-openid");
        assert!(validate_group_action(&approve).is_ok());

        let approve_with_reason = GroupActionRequest::new("g1", GroupActionKind::ApproveJoin)
            .with_user("member-openid")
            .with_text("welcome");
        assert!(validate_group_action(&approve_with_reason).is_err());

        let reject = GroupActionRequest::new("g1", GroupActionKind::RejectJoin)
            .with_user("member-openid")
            .with_text("广告账号");
        assert!(validate_group_action(&reject).is_ok());

        let reject_and_block = GroupActionRequest::new("g1", GroupActionKind::RejectJoin)
            .with_user("member-openid")
            .with_add_to_member_blacklist(true);
        assert!(validate_group_action(&reject_and_block).is_ok());

        let approve_and_block = GroupActionRequest::new("g1", GroupActionKind::ApproveJoin)
            .with_user("member-openid")
            .with_add_to_member_blacklist(true);
        assert!(validate_group_action(&approve_and_block).is_err());

        let kick_and_block = GroupActionRequest::new("g1", GroupActionKind::Kick)
            .with_user("20010")
            .with_add_to_member_blacklist(false);
        assert!(validate_group_action(&kick_and_block).is_err());

        let missing_user = GroupActionRequest::new("g1", GroupActionKind::ApproveJoin);
        assert!(validate_group_action(&missing_user).is_err());

        let onebot_approve = GroupActionRequest::new("g1", GroupActionKind::ApproveJoin)
            .with_user("20010")
            .with_request_id("flag-1")
            .with_request_sub_type("add");
        assert!(validate_group_action(&onebot_approve).is_ok());

        let kick_with_request = GroupActionRequest::new("g1", GroupActionKind::Kick)
            .with_user("42")
            .with_request_id("flag-1");
        assert!(validate_group_action(&kick_with_request).is_err());

        let empty_request = GroupActionRequest::new("g1", GroupActionKind::ApproveJoin)
            .with_user("42")
            .with_request_id("  ");
        assert!(validate_group_action(&empty_request).is_err());
    }

    #[test]
    fn error_codes_are_stable() {
        assert_eq!(
            GroupActionError::NotDeclared.code(),
            "HBOT_GROUP_NOT_DECLARED"
        );
        assert_eq!(
            GroupActionError::Denied {
                action: GroupActionKind::Mute
            }
            .code(),
            "HBOT_GROUP_DENIED"
        );
        assert_eq!(
            GroupActionError::Unsupported {
                action: GroupActionKind::Kick,
                reason: "qq_official".into()
            }
            .code(),
            "HBOT_GROUP_UNSUPPORTED"
        );
    }
}
