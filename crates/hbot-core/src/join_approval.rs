//! QQ 入群自动审批策略的契约类型与端口。
//!
//! 这些策略是**机器人级**配置（一个机器人最多 20 个），不是某个群的单条动作：
//! 一个策略可以关联最多 100 个群，并按白名单自动通过入群申请。因此它不挂在
//! `ctx.group.perform` 的动作白名单上，而是要求项目声明 `approve_join`——没有
//! “能审批入群”的能力，就不该能改自动审批策略。
//!
//! 平台字段形状见 `docs/bot-platform-docs/qq/pages/develop__api-v2__autogen__api__v2_groups_join_approval_strategy*`。

use std::future::Future;
use std::pin::Pin;

use crate::bot_action::GroupQueryError;

/// 自动审批策略列表的默认单页数量。
pub const DEFAULT_JOIN_APPROVAL_STRATEGY_LIMIT: u32 = 20;
/// 自动审批策略列表的最大单页数量（平台上限 50）。
pub const MAX_JOIN_APPROVAL_STRATEGY_LIMIT: u32 = 50;
/// 自动审批策略列表游标的最大字节数。
pub const MAX_JOIN_APPROVAL_STRATEGY_CURSOR_BYTES: usize = 256;
/// 策略 ID 的最大字节数。
pub const MAX_JOIN_APPROVAL_STRATEGY_ID_BYTES: usize = 128;
/// 单个策略最多关联的群数量。
pub const MAX_JOIN_APPROVAL_GROUPS: usize = 100;
/// 单个群标识的最大字节数。
pub const MAX_JOIN_APPROVAL_GROUP_ID_BYTES: usize = 32;
/// 策略备注的最大字符数。
pub const MAX_JOIN_APPROVAL_REMARK_CHARS: usize = 255;
/// 策略过期时间的最大字节数。
pub const MAX_JOIN_APPROVAL_EXPIRE_AT_BYTES: usize = 64;
/// 单次修改白名单的最大号码数（平台上限 10000）。
pub const MAX_JOIN_APPROVAL_WHITELIST_USERS: usize = 10_000;
/// 单个白名单号码的最大字节数。
pub const MAX_JOIN_APPROVAL_WHITELIST_USER_BYTES: usize = 32;

/// 一条入群自动审批策略。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct JoinApprovalStrategy {
    /// 平台生成的策略 ID。
    pub strategy_id: String,
    /// 关联群的 `group_openid`；创建时用 `group_openids` 才有。
    pub group_openids: Vec<String>,
    /// 关联群的 QQ 群号；统一用字符串保存，避免 JS number 精度问题。
    pub group_ids: Vec<String>,
    /// 白名单号码数量（平台给的估算值）。
    pub whitelist_user_count: u64,
    /// 是否启用。
    pub is_enable: bool,
    /// 过期时间（RFC3339 原文）。
    pub expire_at: String,
    /// 创建时间（RFC3339 原文）。
    pub created_at: String,
    /// 最近更新时间（RFC3339 原文）。
    pub updated_at: String,
    /// 策略备注。
    pub remark: String,
}

/// 自动审批策略列表的一页。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct JoinApprovalStrategyPage {
    /// 本页策略。
    pub strategies: Vec<JoinApprovalStrategy>,
    /// 下一页游标；空串表示末页。
    pub next_cursor: String,
}

/// 创建策略的请求。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CreateJoinApprovalStrategy {
    /// 关联群的 `group_openid` 列表；与 `group_ids` 二选一。
    pub group_openids: Vec<String>,
    /// 关联群的 QQ 群号列表；与 `group_openids` 二选一。
    pub group_ids: Vec<String>,
    /// 是否启用；平台默认 `on`。
    pub is_enable: bool,
    /// 过期时间（RFC3339）；不传由平台默认一年。
    pub expire_at: Option<String>,
    /// 策略备注。
    pub remark: Option<String>,
}

/// 创建策略后平台返回的最小结果。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JoinApprovalStrategyCreated {
    /// 服务端生成的策略 ID。
    pub strategy_id: String,
    /// 是否启用。
    pub is_enable: bool,
    /// 过期时间（RFC3339 原文）。
    pub expire_at: String,
}

/// 关联群增删的操作类型。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JoinApprovalGroupOp {
    /// `add`：新增关联群。
    Add,
    /// `del`：删除关联群。
    Remove,
}

impl JoinApprovalGroupOp {
    /// 平台线值。
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Add => "add",
            Self::Remove => "del",
        }
    }

    /// 从平台线值解析。
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "add" => Some(Self::Add),
            "del" => Some(Self::Remove),
            _ => None,
        }
    }
}

/// 修改策略时对关联群的增删操作。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct JoinApprovalGroupAction {
    /// 操作类型。
    pub op: Option<JoinApprovalGroupOp>,
    /// 待操作的 `group_openid` 列表；与 `group_ids` 二选一。
    pub group_openids: Vec<String>,
    /// 待操作的 QQ 群号列表；与 `group_openids` 二选一。
    pub group_ids: Vec<String>,
}

/// 修改策略的请求。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UpdateJoinApprovalStrategy {
    /// 目标策略 ID。
    pub strategy_id: String,
    /// 新的启用状态。
    pub is_enable: Option<bool>,
    /// 新的过期时间（RFC3339）。
    pub expire_at: Option<String>,
    /// 关联群增删操作。
    pub group_action: Option<JoinApprovalGroupAction>,
    /// 新的备注。
    pub remark: Option<String>,
}

/// 修改策略后平台返回的生效状态。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JoinApprovalStrategyUpdated {
    /// 是否启用。
    pub is_enable: bool,
    /// 过期时间（RFC3339 原文）。
    pub expire_at: String,
}

/// 批量修改白名单号码的请求。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UpdateJoinApprovalWhitelist {
    /// 目标策略 ID。
    pub strategy_id: String,
    /// `add` 新增 / `del` 删除。
    pub op: JoinApprovalGroupOp,
    /// QQ 号码列表；单次最多 10000 个。
    pub whitelist_users: Vec<String>,
}

/// 白名单修改结果。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JoinApprovalWhitelistResult {
    /// 策略 ID。
    pub strategy_id: String,
    /// 操作后的白名单号码数量（平台估算值）。
    pub whitelist_user_count: u64,
    /// 策略更新时间（RFC3339 原文）。
    pub updated_at: String,
}

/// 自动审批策略端口的一条命令。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum JoinApprovalStrategyCommand {
    /// 查询策略列表。
    List {
        /// 分页游标；首页为 `None`。
        cursor: Option<String>,
        /// 单页数量；已由校验函数填好默认值。
        limit: u32,
    },
    /// 创建策略。
    Create(CreateJoinApprovalStrategy),
    /// 修改策略。
    Update(UpdateJoinApprovalStrategy),
    /// 删除策略。
    Delete {
        /// 目标策略 ID。
        strategy_id: String,
    },
    /// 对策略关联群发起全量扫描。
    Execute {
        /// 目标策略 ID。
        strategy_id: String,
    },
    /// 批量修改白名单号码。
    UpdateWhitelist(UpdateJoinApprovalWhitelist),
}

/// 自动审批策略端口的返回。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum JoinApprovalStrategyOutcome {
    /// 列表结果。
    Page(JoinApprovalStrategyPage),
    /// 创建结果。
    Created(JoinApprovalStrategyCreated),
    /// 修改结果。
    Updated(JoinApprovalStrategyUpdated),
    /// 删除成功。
    Deleted,
    /// 已受理全量扫描。
    Executed,
    /// 白名单修改结果。
    Whitelist(JoinApprovalWhitelistResult),
}

/// 自动审批策略端口的异步回调。
pub type JoinApprovalStrategyFuture<'a> =
    Pin<Box<dyn Future<Output = Result<JoinApprovalStrategyOutcome, GroupQueryError>> + Send + 'a>>;

/// 宿主实现这个端口，把机器人级审批策略交给当前 Bot 的适配器。
pub trait GroupApprovalStrategySink: Send + Sync {
    /// 执行一条策略命令。
    fn execute<'a>(
        &'a self,
        command: &'a JoinApprovalStrategyCommand,
    ) -> JoinApprovalStrategyFuture<'a>;
}

/// 校验策略列表的游标与单页数量，返回最终使用的 `limit`。
///
/// # Errors
///
/// 游标超过 [`MAX_JOIN_APPROVAL_STRATEGY_CURSOR_BYTES`]，或 `limit` 不在 1..=50。
pub fn validate_join_approval_strategy_query(
    cursor: Option<&str>,
    limit: Option<u32>,
) -> Result<u32, GroupQueryError> {
    if let Some(cursor) = cursor
        && cursor.len() > MAX_JOIN_APPROVAL_STRATEGY_CURSOR_BYTES
    {
        return Err(invalid(format!(
            "入群自动审批策略游标不能超过 {MAX_JOIN_APPROVAL_STRATEGY_CURSOR_BYTES} 字节"
        )));
    }
    let limit = limit.unwrap_or(DEFAULT_JOIN_APPROVAL_STRATEGY_LIMIT);
    if !(1..=MAX_JOIN_APPROVAL_STRATEGY_LIMIT).contains(&limit) {
        return Err(invalid(format!(
            "入群自动审批策略单页数量必须在 1..={MAX_JOIN_APPROVAL_STRATEGY_LIMIT}，收到 {limit}"
        )));
    }
    Ok(limit)
}

/// 校验创建请求，返回可直接交给适配器的规范化请求。
///
/// # Errors
///
/// 群列表为空或两种标识同时出现、群数量超过 100、备注过长、过期时间过长，
/// 或群号不是合法的十进制 `u64`。
pub fn validate_create_join_approval_strategy(
    request: CreateJoinApprovalStrategy,
) -> Result<CreateJoinApprovalStrategy, GroupQueryError> {
    validate_group_selection(&request.group_openids, &request.group_ids)?;
    validate_expire_at(request.expire_at.as_deref())?;
    validate_remark(request.remark.as_deref())?;
    Ok(request)
}

/// 校验修改请求，返回可直接交给适配器的规范化请求。
///
/// # Errors
///
/// 策略 ID 为空或过长、四个可修改字段全为空、关联群操作缺少 `op` 或群列表、
/// 群列表非法、备注过长、过期时间过长。
pub fn validate_update_join_approval_strategy(
    request: UpdateJoinApprovalStrategy,
) -> Result<UpdateJoinApprovalStrategy, GroupQueryError> {
    validate_strategy_id(&request.strategy_id)?;
    if request.is_enable.is_none()
        && request.expire_at.is_none()
        && request.group_action.is_none()
        && request.remark.is_none()
    {
        return Err(invalid(
            "修改入群自动审批策略至少要给 isEnable / expireAt / groupAction / remark 之一",
        ));
    }
    validate_expire_at(request.expire_at.as_deref())?;
    validate_remark(request.remark.as_deref())?;
    if let Some(action) = &request.group_action {
        action
            .op
            .ok_or_else(|| invalid("关联群操作必须给 `op`（add / del）"))?;
        validate_group_selection(&action.group_openids, &action.group_ids)?;
    }
    Ok(request)
}

/// 校验策略 ID。
///
/// # Errors
///
/// 去掉首尾空白后为空，或超过 [`MAX_JOIN_APPROVAL_STRATEGY_ID_BYTES`]。
pub fn validate_join_approval_strategy_id(strategy_id: &str) -> Result<(), GroupQueryError> {
    validate_strategy_id(strategy_id)
}

/// 校验白名单修改请求，返回规范化请求。
///
/// # Errors
///
/// 策略 ID 非法、号码列表为空或超过 10000 个、号码为空或不是十进制数字。
pub fn validate_join_approval_whitelist(
    request: UpdateJoinApprovalWhitelist,
) -> Result<UpdateJoinApprovalWhitelist, GroupQueryError> {
    validate_strategy_id(&request.strategy_id)?;
    if request.whitelist_users.is_empty() {
        return Err(invalid("白名单号码列表不能为空"));
    }
    if request.whitelist_users.len() > MAX_JOIN_APPROVAL_WHITELIST_USERS {
        return Err(invalid(format!(
            "单次最多修改 {MAX_JOIN_APPROVAL_WHITELIST_USERS} 个白名单号码，收到 {}",
            request.whitelist_users.len()
        )));
    }
    for user in &request.whitelist_users {
        let user = user.trim();
        if user.is_empty() || user.len() > MAX_JOIN_APPROVAL_WHITELIST_USER_BYTES {
            return Err(invalid("白名单号码不能为空，且不能超过 32 字节".to_owned()));
        }
        if !user.bytes().all(|byte| byte.is_ascii_digit()) {
            return Err(invalid(format!("白名单号码 {user:?} 不是十进制数字")));
        }
    }
    Ok(request)
}

fn validate_strategy_id(strategy_id: &str) -> Result<(), GroupQueryError> {
    let strategy_id = strategy_id.trim();
    if strategy_id.is_empty() {
        return Err(invalid("策略 ID 不能为空"));
    }
    if strategy_id.len() > MAX_JOIN_APPROVAL_STRATEGY_ID_BYTES {
        return Err(invalid(format!(
            "策略 ID 不能超过 {MAX_JOIN_APPROVAL_STRATEGY_ID_BYTES} 字节"
        )));
    }
    Ok(())
}

fn validate_group_selection(
    group_openids: &[String],
    group_ids: &[String],
) -> Result<(), GroupQueryError> {
    match (group_openids.is_empty(), group_ids.is_empty()) {
        (true, true) => Err(invalid(
            "必须给 `groupOpenids` 或 `groupIds` 其中一个，且不能为空",
        )),
        (false, false) => Err(invalid(
            "`groupOpenids` 与 `groupIds` 只能二选一，不能同时传",
        )),
        (false, true) => validate_group_list(group_openids, false),
        (true, false) => validate_group_list(group_ids, true),
    }
}

fn validate_group_list(groups: &[String], numeric: bool) -> Result<(), GroupQueryError> {
    if groups.len() > MAX_JOIN_APPROVAL_GROUPS {
        return Err(invalid(format!(
            "单个策略最多关联 {MAX_JOIN_APPROVAL_GROUPS} 个群，收到 {}",
            groups.len()
        )));
    }
    for group in groups {
        let group = group.trim();
        if group.is_empty() {
            return Err(invalid("群标识不能为空"));
        }
        if group.len() > MAX_JOIN_APPROVAL_GROUP_ID_BYTES {
            return Err(invalid(format!(
                "群标识不能超过 {MAX_JOIN_APPROVAL_GROUP_ID_BYTES} 字节"
            )));
        }
        if numeric && group.parse::<u64>().is_err() {
            return Err(invalid(format!("QQ 群号 {group:?} 不是合法的十进制数字")));
        }
    }
    Ok(())
}

fn validate_expire_at(expire_at: Option<&str>) -> Result<(), GroupQueryError> {
    if let Some(expire_at) = expire_at {
        let expire_at = expire_at.trim();
        if expire_at.is_empty() {
            return Err(invalid("expireAt 不能是空串"));
        }
        if expire_at.len() > MAX_JOIN_APPROVAL_EXPIRE_AT_BYTES {
            return Err(invalid(format!(
                "expireAt 不能超过 {MAX_JOIN_APPROVAL_EXPIRE_AT_BYTES} 字节"
            )));
        }
    }
    Ok(())
}

fn validate_remark(remark: Option<&str>) -> Result<(), GroupQueryError> {
    if let Some(remark) = remark
        && remark.chars().count() > MAX_JOIN_APPROVAL_REMARK_CHARS
    {
        return Err(invalid(format!(
            "策略备注不能超过 {MAX_JOIN_APPROVAL_REMARK_CHARS} 个字符"
        )));
    }
    Ok(())
}

fn invalid(message: impl Into<String>) -> GroupQueryError {
    GroupQueryError::Invalid {
        message: message.into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn create(openids: &[&str], ids: &[&str]) -> CreateJoinApprovalStrategy {
        CreateJoinApprovalStrategy {
            group_openids: openids.iter().map(|value| (*value).to_owned()).collect(),
            group_ids: ids.iter().map(|value| (*value).to_owned()).collect(),
            is_enable: true,
            expire_at: None,
            remark: None,
        }
    }

    #[test]
    fn query_defaults_and_bounds() {
        assert_eq!(
            validate_join_approval_strategy_query(None, None).expect("默认值"),
            DEFAULT_JOIN_APPROVAL_STRATEGY_LIMIT
        );
        assert!(matches!(
            validate_join_approval_strategy_query(None, Some(0)),
            Err(GroupQueryError::Invalid { .. })
        ));
        assert!(matches!(
            validate_join_approval_strategy_query(None, Some(51)),
            Err(GroupQueryError::Invalid { .. })
        ));
        assert!(matches!(
            validate_join_approval_strategy_query(Some(&"x".repeat(257)), None),
            Err(GroupQueryError::Invalid { .. })
        ));
    }

    #[test]
    fn create_requires_exactly_one_group_selection() {
        assert!(matches!(
            validate_create_join_approval_strategy(create(&[], &[])),
            Err(GroupQueryError::Invalid { .. })
        ));
        assert!(matches!(
            validate_create_join_approval_strategy(create(&["OPENID-1"], &["10001"])),
            Err(GroupQueryError::Invalid { .. })
        ));
        assert!(validate_create_join_approval_strategy(create(&["OPENID-1"], &[])).is_ok());
        assert!(validate_create_join_approval_strategy(create(&[], &["10001"])).is_ok());
        assert!(matches!(
            validate_create_join_approval_strategy(create(&[], &["not-a-number"])),
            Err(GroupQueryError::Invalid { .. })
        ));
    }

    #[test]
    fn update_requires_at_least_one_change_and_group_action_op() {
        assert!(matches!(
            validate_update_join_approval_strategy(UpdateJoinApprovalStrategy {
                strategy_id: "S-1".into(),
                ..Default::default()
            }),
            Err(GroupQueryError::Invalid { .. })
        ));
        let mut action = JoinApprovalGroupAction {
            op: None,
            group_openids: vec!["OPENID-1".into()],
            group_ids: Vec::new(),
        };
        assert!(matches!(
            validate_update_join_approval_strategy(UpdateJoinApprovalStrategy {
                strategy_id: "S-1".into(),
                group_action: Some(action.clone()),
                ..Default::default()
            }),
            Err(GroupQueryError::Invalid { .. })
        ));
        action.op = Some(JoinApprovalGroupOp::Add);
        assert!(
            validate_update_join_approval_strategy(UpdateJoinApprovalStrategy {
                strategy_id: "S-1".into(),
                group_action: Some(action),
                ..Default::default()
            })
            .is_ok()
        );
    }

    #[test]
    fn whitelist_rejects_empty_and_non_numeric_users() {
        let base = UpdateJoinApprovalWhitelist {
            strategy_id: "S-1".into(),
            op: JoinApprovalGroupOp::Add,
            whitelist_users: Vec::new(),
        };
        assert!(matches!(
            validate_join_approval_whitelist(base.clone()),
            Err(GroupQueryError::Invalid { .. })
        ));
        assert!(matches!(
            validate_join_approval_whitelist(UpdateJoinApprovalWhitelist {
                whitelist_users: vec!["12345".into(), "abc".into()],
                ..base
            }),
            Err(GroupQueryError::Invalid { .. })
        ));
    }

    #[test]
    fn remark_counts_characters_not_bytes() {
        let mut request = create(&["OPENID-1"], &[]);
        request.remark = Some("好".repeat(MAX_JOIN_APPROVAL_REMARK_CHARS));
        assert!(validate_create_join_approval_strategy(request.clone()).is_ok());
        request.remark = Some("好".repeat(MAX_JOIN_APPROVAL_REMARK_CHARS + 1));
        assert!(matches!(
            validate_create_join_approval_strategy(request),
            Err(GroupQueryError::Invalid { .. })
        ));
    }
}
