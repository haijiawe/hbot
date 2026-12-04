//! 群成员列表的共用契约。
//!
//! 成员列表是只读资料，但它能枚举群里的所有人，所以宿主侧不放成“有群管就能看”：
//! 调用方必须在 `capabilities.group` 里声明 `kick`。踢人前要选目标，成员列表是
//! 这个动作的必要前置；只声明撤回/禁言的项目不该顺手拿到整份成员名单。
//!
//! 平台差异收在适配器：QQ 官方固定每页最多 30 条；飞书会过滤机器人；Discord 用
//! `after` 雪花 ID；OneBot / 企业微信没有平台分页，由适配器按十进制 offset 切片。
//! 契约层只认一个统一的 `limit ≤ 30` 与不透明游标。

use std::future::Future;
use std::pin::Pin;

use crate::bot_action::GroupQueryError;

/// 群成员列表的默认页大小。
pub const DEFAULT_GROUP_MEMBER_LIMIT: u32 = 20;

/// 群成员列表的最大页大小。
///
/// 取 30 是因为 QQ 官方群成员接口固定“每次最多 30 条”；统一上限不超过最窄平台，
/// 调用方就不需要记“这个平台最多几条”。
pub const MAX_GROUP_MEMBER_LIMIT: u32 = 30;

/// 群成员游标的字节上限。
pub const MAX_GROUP_MEMBER_CURSOR_BYTES: usize = 256;

/// 群成员在群里的角色。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum GroupMemberRole {
    /// 平台没有返回角色（例如飞书群成员列表）。
    #[default]
    Unknown,
    /// 群主。
    Owner,
    /// 管理员。
    Admin,
    /// 普通成员。
    Member,
}

impl GroupMemberRole {
    /// 稳定的 JS / 文档字符串。
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Unknown => "unknown",
            Self::Owner => "owner",
            Self::Admin => "admin",
            Self::Member => "member",
        }
    }

    /// 把平台角色字符串收成统一枚举；未知值不猜成 `member`。
    #[must_use]
    pub fn from_platform(value: &str) -> Self {
        match value.trim() {
            "owner" => Self::Owner,
            "admin" => Self::Admin,
            "member" => Self::Member,
            _ => Self::Unknown,
        }
    }
}

/// 群成员列表里的一个人。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GroupMember {
    /// 平台用户 ID（QQ `member_openid`、飞书 `open_id`、Discord 用户 ID、OneBot QQ 号、
    /// 企业微信 userid）。
    pub user: String,
    /// 展示名：优先群名片/群昵称，退回平台昵称。
    pub username: String,
    /// 群内角色。
    pub role: GroupMemberRole,
    /// 是否机器人；平台没有该字段时为 `None`，不默认成 `false`。
    pub bot: Option<bool>,
    /// 平台可选的跨应用统一 ID（QQ `union_openid`）。
    pub union_id: Option<String>,
    /// 群内专属头衔（OneBot `title`）。
    pub title: Option<String>,
}

/// 一页群成员。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GroupMemberPage {
    /// 成员列表。
    pub members: Vec<GroupMember>,
    /// 下一页游标；空串表示末页。
    pub next_cursor: String,
}

/// 群成员查询的 future；与其它群查询端口同形。
pub type GroupMemberFuture<'a> =
    Pin<Box<dyn Future<Output = Result<GroupMemberPage, GroupQueryError>> + Send + 'a>>;

/// 校验群成员列表查询，返回生效的页大小。
///
/// # Errors
///
/// `conversation` 为空/过长、`cursor` 为空白或过长、`limit` 不在 `1..=30` 时返回
/// [`GroupQueryError::Invalid`]。所有校验都在触达平台前完成。
pub fn validate_group_member_query(
    conversation: &str,
    cursor: Option<&str>,
    limit: Option<u32>,
) -> Result<u32, GroupQueryError> {
    if conversation.trim().is_empty() {
        return Err(invalid("conversation 不能为空"));
    }
    if conversation.len() > crate::bot_egress::MAX_CONVERSATION_ID_BYTES {
        return Err(invalid("conversation 太长"));
    }
    if let Some(cursor) = cursor {
        if cursor.trim().is_empty() {
            return Err(invalid("cursor 不能是空白字符串；首页请传 undefined"));
        }
        if cursor.len() > MAX_GROUP_MEMBER_CURSOR_BYTES {
            return Err(invalid("cursor 太长"));
        }
    }
    let limit = limit.unwrap_or(DEFAULT_GROUP_MEMBER_LIMIT);
    if !(1..=MAX_GROUP_MEMBER_LIMIT).contains(&limit) {
        return Err(invalid(format!(
            "limit 必须在 1..={MAX_GROUP_MEMBER_LIMIT}，收到 {limit}"
        )));
    }
    Ok(limit)
}

fn invalid(message: impl Into<String>) -> GroupQueryError {
    GroupQueryError::Invalid {
        message: message.into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn query_defaults_to_twenty_and_accepts_the_bound() {
        assert_eq!(
            validate_group_member_query("g1", None, None),
            Ok(DEFAULT_GROUP_MEMBER_LIMIT)
        );
        assert_eq!(
            validate_group_member_query("g1", Some("cursor-1"), Some(30)),
            Ok(30)
        );
    }

    #[test]
    fn query_rejects_empty_conversation_and_blank_cursor() {
        assert!(matches!(
            validate_group_member_query("  ", None, None),
            Err(GroupQueryError::Invalid { .. })
        ));
        assert!(matches!(
            validate_group_member_query("g1", Some("  "), None),
            Err(GroupQueryError::Invalid { .. })
        ));
    }

    #[test]
    fn query_rejects_limit_outside_one_to_thirty() {
        assert!(matches!(
            validate_group_member_query("g1", None, Some(0)),
            Err(GroupQueryError::Invalid { .. })
        ));
        assert!(matches!(
            validate_group_member_query("g1", None, Some(31)),
            Err(GroupQueryError::Invalid { .. })
        ));
    }

    #[test]
    fn cursor_is_bounded() {
        let long = "x".repeat(MAX_GROUP_MEMBER_CURSOR_BYTES + 1);
        assert!(matches!(
            validate_group_member_query("g1", Some(&long), None),
            Err(GroupQueryError::Invalid { .. })
        ));
    }

    #[test]
    fn roles_never_guess_unknown_platform_values() {
        assert_eq!(
            GroupMemberRole::from_platform("owner"),
            GroupMemberRole::Owner
        );
        assert_eq!(
            GroupMemberRole::from_platform("admin"),
            GroupMemberRole::Admin
        );
        assert_eq!(
            GroupMemberRole::from_platform("member"),
            GroupMemberRole::Member
        );
        assert_eq!(
            GroupMemberRole::from_platform("creator"),
            GroupMemberRole::Unknown
        );
        assert_eq!(GroupMemberRole::default(), GroupMemberRole::Unknown);
    }
}
