//! `ctx.group.perform(action, options)` —— 群管能力在 JS 侧的那层桥。
//!
//! 与 `ctx.send` 的差别：群管动作不是消息，不能靠 `reply` / `send` 的出站队列；
//! 它直接调平台动作 API，所以这里只做参数解析，声明闸与端口在
//! [`crate::group::GroupSlot`]。
//!
//! 参数形状刻意用**一个通用入口**而不是每种动作一个方法：动作是数据，不是十种各写一遍的
//! JS 函数；以后加一个平台动作只要加 enum、校验和 d.ts 的 action 联合类型，不用再改
//! 方法表。

use std::sync::Arc;

use rquickjs::prelude::{Async, Opt};
use rquickjs::{Array, Ctx, Exception, Function, Object, Value};

use crate::error::CodeError;
use crate::group::GroupSlot;
use hbot_core::{
    CreateJoinApprovalStrategy, GroupActionKind, GroupActionRequest, GroupBlacklistPage,
    GroupJoinRequestPage, GroupMemberPage, JoinApprovalGroupAction, JoinApprovalGroupOp,
    JoinApprovalStrategyCreated, JoinApprovalStrategyPage, JoinApprovalStrategyUpdated,
    JoinApprovalWhitelistResult, UpdateJoinApprovalStrategy, UpdateJoinApprovalWhitelist,
};

/// 装 `__hbot.group = { perform }`。
pub(crate) fn install<'js>(
    ctx: &Ctx<'js>,
    slot: &Arc<GroupSlot>,
) -> Result<Object<'js>, CodeError> {
    let perform_slot = Arc::clone(slot);
    let perform = Function::new(
        ctx.clone(),
        Async(
            move |handle: Ctx<'js>, action: Value<'js>, options: Opt<Value<'js>>| {
                let prepared = parse_request(&action, options.0.as_ref());
                let slot = Arc::clone(&perform_slot);
                async move {
                    let request = match prepared {
                        Ok(request) => request,
                        Err(message) => return GroupReply(Err(message)).into_js(&handle),
                    };
                    let result = slot
                        .perform(&request)
                        .await
                        .map_err(|error| error.to_string());
                    GroupReply(result).into_js(&handle)
                }
            },
        ),
    )
    .and_then(|function| function.with_name("perform"))
    .map_err(super::js_error)?;

    let object = Object::new(ctx.clone()).map_err(super::js_error)?;
    object.set("perform", perform).map_err(super::js_error)?;

    let list_slot = Arc::clone(slot);
    let list = Function::new(
        ctx.clone(),
        Async(move |handle: Ctx<'js>, options: Opt<Value<'js>>| {
            let prepared = parse_page_query(options.0.as_ref(), "ctx.group.listJoinRequests");
            let slot = Arc::clone(&list_slot);
            async move {
                let query = match prepared {
                    Ok(query) => query,
                    Err(message) => return JoinRequestsReply(Err(message)).into_js(&handle),
                };
                let result = slot
                    .list_join_requests(&query.conversation, query.cursor.as_deref(), query.limit)
                    .await
                    .map_err(|error| error.to_string());
                JoinRequestsReply(result).into_js(&handle)
            }
        }),
    )
    .and_then(|function| function.with_name("listJoinRequests"))
    .map_err(super::js_error)?;
    object
        .set("listJoinRequests", list)
        .map_err(super::js_error)?;

    let blacklist_slot = Arc::clone(slot);
    let blacklist = Function::new(
        ctx.clone(),
        Async(move |handle: Ctx<'js>, options: Opt<Value<'js>>| {
            let prepared = parse_page_query(options.0.as_ref(), "ctx.group.listBlacklist");
            let slot = Arc::clone(&blacklist_slot);
            async move {
                let query = match prepared {
                    Ok(query) => query,
                    Err(message) => return BlacklistReply(Err(message)).into_js(&handle),
                };
                let result = slot
                    .list_blacklist(&query.conversation, query.cursor.as_deref(), query.limit)
                    .await
                    .map_err(|error| error.to_string());
                BlacklistReply(result).into_js(&handle)
            }
        }),
    )
    .and_then(|function| function.with_name("listBlacklist"))
    .map_err(super::js_error)?;
    object
        .set("listBlacklist", blacklist)
        .map_err(super::js_error)?;

    let members_slot = Arc::clone(slot);
    let members = Function::new(
        ctx.clone(),
        Async(move |handle: Ctx<'js>, options: Opt<Value<'js>>| {
            let prepared = parse_page_query(options.0.as_ref(), "ctx.group.listMembers");
            let slot = Arc::clone(&members_slot);
            async move {
                let query = match prepared {
                    Ok(query) => query,
                    Err(message) => return MembersReply(Err(message)).into_js(&handle),
                };
                let result = slot
                    .list_members(&query.conversation, query.cursor.as_deref(), query.limit)
                    .await
                    .map_err(|error| error.to_string());
                MembersReply(result).into_js(&handle)
            }
        }),
    )
    .and_then(|function| function.with_name("listMembers"))
    .map_err(super::js_error)?;
    object
        .set("listMembers", members)
        .map_err(super::js_error)?;

    let list_strategies_slot = Arc::clone(slot);
    let list_strategies = Function::new(
        ctx.clone(),
        Async(move |handle: Ctx<'js>, options: Opt<Value<'js>>| {
            let prepared = parse_strategy_list(options.0.as_ref());
            let slot = Arc::clone(&list_strategies_slot);
            async move {
                let (cursor, limit) = match prepared {
                    Ok(query) => query,
                    Err(message) => return StrategyPageReply(Err(message)).into_js(&handle),
                };
                let result = slot
                    .list_join_approval_strategies(cursor.as_deref(), limit)
                    .await
                    .map_err(|error| error.to_string());
                StrategyPageReply(result).into_js(&handle)
            }
        }),
    )
    .and_then(|function| function.with_name("listJoinApprovalStrategies"))
    .map_err(super::js_error)?;
    object
        .set("listJoinApprovalStrategies", list_strategies)
        .map_err(super::js_error)?;

    let create_strategy_slot = Arc::clone(slot);
    let create_strategy = Function::new(
        ctx.clone(),
        Async(move |handle: Ctx<'js>, options: Opt<Value<'js>>| {
            let prepared = parse_create_strategy(options.0.as_ref());
            let slot = Arc::clone(&create_strategy_slot);
            async move {
                let request = match prepared {
                    Ok(request) => request,
                    Err(message) => return StrategyCreatedReply(Err(message)).into_js(&handle),
                };
                let result = slot
                    .create_join_approval_strategy(request)
                    .await
                    .map_err(|error| error.to_string());
                StrategyCreatedReply(result).into_js(&handle)
            }
        }),
    )
    .and_then(|function| function.with_name("createJoinApprovalStrategy"))
    .map_err(super::js_error)?;
    object
        .set("createJoinApprovalStrategy", create_strategy)
        .map_err(super::js_error)?;

    let update_strategy_slot = Arc::clone(slot);
    let update_strategy = Function::new(
        ctx.clone(),
        Async(move |handle: Ctx<'js>, options: Opt<Value<'js>>| {
            let prepared = parse_update_strategy(options.0.as_ref());
            let slot = Arc::clone(&update_strategy_slot);
            async move {
                let request = match prepared {
                    Ok(request) => request,
                    Err(message) => return StrategyUpdatedReply(Err(message)).into_js(&handle),
                };
                let result = slot
                    .update_join_approval_strategy(request)
                    .await
                    .map_err(|error| error.to_string());
                StrategyUpdatedReply(result).into_js(&handle)
            }
        }),
    )
    .and_then(|function| function.with_name("updateJoinApprovalStrategy"))
    .map_err(super::js_error)?;
    object
        .set("updateJoinApprovalStrategy", update_strategy)
        .map_err(super::js_error)?;

    let delete_strategy_slot = Arc::clone(slot);
    let delete_strategy = Function::new(
        ctx.clone(),
        Async(move |handle: Ctx<'js>, options: Opt<Value<'js>>| {
            let prepared = parse_strategy_id_options(
                options.0.as_ref(),
                "ctx.group.deleteJoinApprovalStrategy",
            );
            let slot = Arc::clone(&delete_strategy_slot);
            async move {
                let strategy_id = match prepared {
                    Ok(strategy_id) => strategy_id,
                    Err(message) => return GroupReply(Err(message)).into_js(&handle),
                };
                let result = slot
                    .delete_join_approval_strategy(&strategy_id)
                    .await
                    .map_err(|error| error.to_string());
                GroupReply(result).into_js(&handle)
            }
        }),
    )
    .and_then(|function| function.with_name("deleteJoinApprovalStrategy"))
    .map_err(super::js_error)?;
    object
        .set("deleteJoinApprovalStrategy", delete_strategy)
        .map_err(super::js_error)?;

    let execute_strategy_slot = Arc::clone(slot);
    let execute_strategy = Function::new(
        ctx.clone(),
        Async(move |handle: Ctx<'js>, options: Opt<Value<'js>>| {
            let prepared = parse_strategy_id_options(
                options.0.as_ref(),
                "ctx.group.executeJoinApprovalStrategy",
            );
            let slot = Arc::clone(&execute_strategy_slot);
            async move {
                let strategy_id = match prepared {
                    Ok(strategy_id) => strategy_id,
                    Err(message) => return GroupReply(Err(message)).into_js(&handle),
                };
                let result = slot
                    .execute_join_approval_strategy(&strategy_id)
                    .await
                    .map_err(|error| error.to_string());
                GroupReply(result).into_js(&handle)
            }
        }),
    )
    .and_then(|function| function.with_name("executeJoinApprovalStrategy"))
    .map_err(super::js_error)?;
    object
        .set("executeJoinApprovalStrategy", execute_strategy)
        .map_err(super::js_error)?;

    let whitelist_slot = Arc::clone(slot);
    let whitelist = Function::new(
        ctx.clone(),
        Async(move |handle: Ctx<'js>, options: Opt<Value<'js>>| {
            let prepared = parse_whitelist_update(options.0.as_ref());
            let slot = Arc::clone(&whitelist_slot);
            async move {
                let request = match prepared {
                    Ok(request) => request,
                    Err(message) => return WhitelistReply(Err(message)).into_js(&handle),
                };
                let result = slot
                    .update_join_approval_whitelist(request)
                    .await
                    .map_err(|error| error.to_string());
                WhitelistReply(result).into_js(&handle)
            }
        }),
    )
    .and_then(|function| function.with_name("updateJoinApprovalWhitelist"))
    .map_err(super::js_error)?;
    object
        .set("updateJoinApprovalWhitelist", whitelist)
        .map_err(super::js_error)?;
    Ok(object)
}

#[derive(Debug)]
struct PageQuery {
    conversation: String,
    cursor: Option<String>,
    limit: Option<u32>,
}

fn parse_page_query(options: Option<&Value<'_>>, what: &str) -> Result<PageQuery, String> {
    let Some(options) = options else {
        return Err(invalid(format!("{what} 缺少 options")));
    };
    if options.is_undefined() || options.is_null() {
        return Err(invalid(format!("{what} 缺少 options")));
    }
    let Some(object) = options.as_object() else {
        return Err(invalid(format!("{what} 的 options 必须是对象")));
    };
    for key in object.keys::<String>() {
        let key = key.map_err(|error| invalid(format!("读取 options 字段失败：{error}")))?;
        if !matches!(key.as_str(), "conversationId" | "cursor" | "limit") {
            return Err(invalid(format!(
                "{what} 不认识 options.{key}；可用字段：conversationId / cursor / limit"
            )));
        }
    }
    Ok(PageQuery {
        conversation: required_string(object, "conversationId", what)?,
        cursor: optional_string(object, "cursor", what)?,
        limit: optional_u32(object, "limit", what)?,
    })
}

fn parse_strategy_list(
    options: Option<&Value<'_>>,
) -> Result<(Option<String>, Option<u32>), String> {
    let Some(options) = options else {
        return Ok((None, None));
    };
    if options.is_undefined() || options.is_null() {
        return Ok((None, None));
    }
    let object = options_object(Some(options), "ctx.group.listJoinApprovalStrategies")?;
    for key in object.keys::<String>() {
        let key = key.map_err(|error| invalid(format!("读取 options 字段失败：{error}")))?;
        if !matches!(key.as_str(), "cursor" | "limit") {
            return Err(invalid(format!(
                "ctx.group.listJoinApprovalStrategies 不认识 options.{key}；可用字段：cursor / limit"
            )));
        }
    }
    Ok((
        optional_string(object, "cursor", "ctx.group.listJoinApprovalStrategies")?,
        optional_u32(object, "limit", "ctx.group.listJoinApprovalStrategies")?,
    ))
}

fn parse_create_strategy(
    options: Option<&Value<'_>>,
) -> Result<CreateJoinApprovalStrategy, String> {
    let what = "ctx.group.createJoinApprovalStrategy";
    let object = options_object(options, what)?;
    for key in object.keys::<String>() {
        let key = key.map_err(|error| invalid(format!("读取 options 字段失败：{error}")))?;
        if !matches!(
            key.as_str(),
            "groupOpenids" | "groupIds" | "isEnable" | "expireAt" | "remark"
        ) {
            return Err(invalid(format!(
                "{what} 不认识 options.{key}；可用字段：groupOpenids / groupIds / isEnable / expireAt / remark"
            )));
        }
    }
    Ok(CreateJoinApprovalStrategy {
        group_openids: optional_string_array(object, "groupOpenids", what)?.unwrap_or_default(),
        group_ids: optional_group_ids(object, "groupIds", what)?.unwrap_or_default(),
        is_enable: optional_bool(object, "isEnable", what)?.unwrap_or(true),
        expire_at: optional_string(object, "expireAt", what)?,
        remark: optional_string(object, "remark", what)?,
    })
}

fn parse_update_strategy(
    options: Option<&Value<'_>>,
) -> Result<UpdateJoinApprovalStrategy, String> {
    let what = "ctx.group.updateJoinApprovalStrategy";
    let object = options_object(options, what)?;
    for key in object.keys::<String>() {
        let key = key.map_err(|error| invalid(format!("读取 options 字段失败：{error}")))?;
        if !matches!(
            key.as_str(),
            "strategyId" | "isEnable" | "expireAt" | "groupAction" | "remark"
        ) {
            return Err(invalid(format!(
                "{what} 不认识 options.{key}；可用字段：strategyId / isEnable / expireAt / groupAction / remark"
            )));
        }
    }
    let group_action = match object
        .get::<_, Option<Value<'_>>>("groupAction")
        .map_err(|error| invalid(format!("读取 options.groupAction 失败：{error}")))?
    {
        Some(value) if !value.is_undefined() && !value.is_null() => {
            Some(parse_group_action(&value, what)?)
        }
        _ => None,
    };
    Ok(UpdateJoinApprovalStrategy {
        strategy_id: required_string(object, "strategyId", what)?,
        is_enable: optional_bool(object, "isEnable", what)?,
        expire_at: optional_string(object, "expireAt", what)?,
        group_action,
        remark: optional_string(object, "remark", what)?,
    })
}

fn parse_group_action(value: &Value<'_>, what: &str) -> Result<JoinApprovalGroupAction, String> {
    let Some(object) = value.as_object() else {
        return Err(invalid(format!("{what} 的 options.groupAction 必须是对象")));
    };
    for key in object.keys::<String>() {
        let key = key.map_err(|error| invalid(format!("读取 groupAction 字段失败：{error}")))?;
        if !matches!(key.as_str(), "op" | "groupOpenids" | "groupIds") {
            return Err(invalid(format!(
                "{what} 的 groupAction 不认识字段 {key}；可用字段：op / groupOpenids / groupIds"
            )));
        }
    }
    let op = required_string(object, "op", what)?;
    let op = JoinApprovalGroupOp::parse(&op).ok_or_else(|| {
        invalid(format!(
            "{what} 的 groupAction.op 必须是 add 或 del，收到 {op:?}"
        ))
    })?;
    Ok(JoinApprovalGroupAction {
        op: Some(op),
        group_openids: optional_string_array(object, "groupOpenids", what)?.unwrap_or_default(),
        group_ids: optional_group_ids(object, "groupIds", what)?.unwrap_or_default(),
    })
}

fn parse_strategy_id_options(options: Option<&Value<'_>>, what: &str) -> Result<String, String> {
    let object = options_object(options, what)?;
    for key in object.keys::<String>() {
        let key = key.map_err(|error| invalid(format!("读取 options 字段失败：{error}")))?;
        if key != "strategyId" {
            return Err(invalid(format!(
                "{what} 不认识 options.{key}；可用字段：strategyId"
            )));
        }
    }
    required_string(object, "strategyId", what)
}

fn parse_whitelist_update(
    options: Option<&Value<'_>>,
) -> Result<UpdateJoinApprovalWhitelist, String> {
    let what = "ctx.group.updateJoinApprovalWhitelist";
    let object = options_object(options, what)?;
    for key in object.keys::<String>() {
        let key = key.map_err(|error| invalid(format!("读取 options 字段失败：{error}")))?;
        if !matches!(key.as_str(), "strategyId" | "op" | "whitelistUsers") {
            return Err(invalid(format!(
                "{what} 不认识 options.{key}；可用字段：strategyId / op / whitelistUsers"
            )));
        }
    }
    let op = required_string(object, "op", what)?;
    let op = JoinApprovalGroupOp::parse(&op).ok_or_else(|| {
        invalid(format!(
            "{what} 的 options.op 必须是 add 或 del，收到 {op:?}"
        ))
    })?;
    let whitelist_users = match object
        .get::<_, Option<Value<'_>>>("whitelistUsers")
        .map_err(|error| invalid(format!("读取 options.whitelistUsers 失败：{error}")))?
    {
        Some(value) if !value.is_undefined() && !value.is_null() => {
            let Some(array) = value.as_array() else {
                return Err(invalid(format!(
                    "{what} 的 options.whitelistUsers 必须是数组"
                )));
            };
            let mut users = Vec::with_capacity(array.len());
            for item in array.iter::<Value<'_>>() {
                let item =
                    item.map_err(|error| invalid(format!("读取 whitelistUsers 失败：{error}")))?;
                users.push(text_of(&item, &format!("{what} 的 whitelistUsers 元素"))?);
            }
            users
        }
        _ => Vec::new(),
    };
    Ok(UpdateJoinApprovalWhitelist {
        strategy_id: required_string(object, "strategyId", what)?,
        op,
        whitelist_users,
    })
}

fn options_object<'a, 'js>(
    options: Option<&'a Value<'js>>,
    what: &str,
) -> Result<&'a Object<'js>, String> {
    let Some(options) = options else {
        return Err(invalid(format!("{what} 缺少 options")));
    };
    if options.is_undefined() || options.is_null() {
        return Err(invalid(format!("{what} 缺少 options")));
    }
    options
        .as_object()
        .ok_or_else(|| invalid(format!("{what} 的 options 必须是对象")))
}

/// 把 JS 的 `(action, options)` 解析成 [`GroupActionRequest`]。
///
/// 未知字段一律拒绝：调用方把 `userId` 写成 `user` 时，应该当场看到错误，
/// 而不是平台返回一个“参数缺失”的模糊报错。
fn parse_request(
    action: &Value<'_>,
    options: Option<&Value<'_>>,
) -> Result<GroupActionRequest, String> {
    let raw_action = text_of(action, "ctx.group.perform 的 action")?;
    let action = GroupActionKind::parse(&raw_action).ok_or_else(|| {
        invalid(format!(
            "未知群管动作 {raw_action:?}；可用：mute / unmute / kick / recall / set_card / set_admin / set_whole_ban / set_title / approve_join / reject_join / add_blacklist / remove_blacklist"
        ))
    })?;

    let Some(options) = options else {
        return Err(invalid("ctx.group.perform 缺少 options"));
    };
    if options.is_undefined() || options.is_null() {
        return Err(invalid("ctx.group.perform 缺少 options"));
    }
    let Some(object) = options.as_object() else {
        return Err(invalid("ctx.group.perform 的 options 必须是对象"));
    };

    for key in object.keys::<String>() {
        let key = key.map_err(|error| invalid(format!("读取 options 字段失败：{error}")))?;
        if !matches!(
            key.as_str(),
            "conversationId"
                | "user"
                | "messageId"
                | "requestId"
                | "requestSubType"
                | "addToMemberBlacklist"
                | "text"
                | "durationSeconds"
                | "enabled"
        ) {
            return Err(invalid(format!(
                "ctx.group.perform 不认识 options.{key}；可用字段：conversationId / user / messageId / requestId / requestSubType / addToMemberBlacklist / text / durationSeconds / enabled"
            )));
        }
    }

    let conversation = get_required_string(object, "conversationId")?;
    let user = get_optional_string(object, "user")?;
    let message_id = get_optional_string(object, "messageId")?;
    let request_id = get_optional_string(object, "requestId")?;
    let request_sub_type = get_optional_string(object, "requestSubType")?;
    let add_to_member_blacklist = get_optional_bool(object, "addToMemberBlacklist")?;
    let text = get_optional_string(object, "text")?;
    let duration_seconds = get_optional_u32(object, "durationSeconds")?;
    let enabled = get_optional_bool(object, "enabled")?;

    Ok(GroupActionRequest {
        conversation,
        action,
        user,
        message_id,
        request_id,
        request_sub_type,
        add_to_member_blacklist,
        text,
        duration_seconds,
        enabled,
    })
}

fn get_required_string(object: &Object<'_>, key: &str) -> Result<String, String> {
    required_string(object, key, "ctx.group.perform")
}

fn get_optional_string(object: &Object<'_>, key: &str) -> Result<Option<String>, String> {
    optional_string(object, key, "ctx.group.perform")
}

fn get_optional_u32(object: &Object<'_>, key: &str) -> Result<Option<u32>, String> {
    optional_u32(object, key, "ctx.group.perform")
}

fn get_optional_bool(object: &Object<'_>, key: &str) -> Result<Option<bool>, String> {
    optional_bool(object, key, "ctx.group.perform")
}

fn required_string(object: &Object<'_>, key: &str, what: &str) -> Result<String, String> {
    match object.get::<_, Option<Value<'_>>>(key) {
        Ok(Some(value)) if !value.is_undefined() && !value.is_null() => {
            text_of(&value, &format!("{what} 的 options.{key}"))
        }
        Ok(_) => Err(invalid(format!("{what} 缺少 options.{key}"))),
        Err(error) => Err(invalid(format!("读取 options.{key} 失败：{error}"))),
    }
}

fn optional_string(object: &Object<'_>, key: &str, what: &str) -> Result<Option<String>, String> {
    match object.get::<_, Option<Value<'_>>>(key) {
        Ok(Some(value)) if !value.is_undefined() && !value.is_null() => {
            Ok(Some(text_of(&value, &format!("{what} 的 options.{key}"))?))
        }
        Ok(_) => Ok(None),
        Err(error) => Err(invalid(format!("读取 options.{key} 失败：{error}"))),
    }
}

fn optional_u32(object: &Object<'_>, key: &str, what: &str) -> Result<Option<u32>, String> {
    match object.get::<_, Option<Value<'_>>>(key) {
        Ok(Some(value)) if !value.is_undefined() && !value.is_null() => value
            .get::<u32>()
            .map(Some)
            .map_err(|_| invalid(format!("{what} 的 options.{key} 必须是非负整数"))),
        Ok(_) => Ok(None),
        Err(error) => Err(invalid(format!("读取 options.{key} 失败：{error}"))),
    }
}

fn optional_bool(object: &Object<'_>, key: &str, what: &str) -> Result<Option<bool>, String> {
    match object.get::<_, Option<Value<'_>>>(key) {
        Ok(Some(value)) if !value.is_undefined() && !value.is_null() => value
            .get::<bool>()
            .map(Some)
            .map_err(|_| invalid(format!("{what} 的 options.{key} 必须是布尔值"))),
        Ok(_) => Ok(None),
        Err(error) => Err(invalid(format!("读取 options.{key} 失败：{error}"))),
    }
}

fn optional_string_array(
    object: &Object<'_>,
    key: &str,
    what: &str,
) -> Result<Option<Vec<String>>, String> {
    let Some(value) = object
        .get::<_, Option<Value<'_>>>(key)
        .map_err(|error| invalid(format!("读取 options.{key} 失败：{error}")))?
    else {
        return Ok(None);
    };
    if value.is_undefined() || value.is_null() {
        return Ok(None);
    }
    let Some(array) = value.as_array() else {
        return Err(invalid(format!("{what} 的 options.{key} 必须是数组")));
    };
    let mut values = Vec::with_capacity(array.len());
    for item in array.iter::<Value<'_>>() {
        let item = item.map_err(|error| invalid(format!("读取 options.{key} 失败：{error}")))?;
        values.push(text_of(&item, &format!("{what} 的 options.{key} 元素"))?);
    }
    Ok(Some(values))
}

/// `groupIds` 既接受字符串（推荐，避免 JS 精度问题），也接受安全整数。
fn optional_group_ids(
    object: &Object<'_>,
    key: &str,
    what: &str,
) -> Result<Option<Vec<String>>, String> {
    let Some(value) = object
        .get::<_, Option<Value<'_>>>(key)
        .map_err(|error| invalid(format!("读取 options.{key} 失败：{error}")))?
    else {
        return Ok(None);
    };
    if value.is_undefined() || value.is_null() {
        return Ok(None);
    }
    let Some(array) = value.as_array() else {
        return Err(invalid(format!("{what} 的 options.{key} 必须是数组")));
    };
    let mut values = Vec::with_capacity(array.len());
    for item in array.iter::<Value<'_>>() {
        let item = item.map_err(|error| invalid(format!("读取 options.{key} 失败：{error}")))?;
        if let Some(text) = item.as_string() {
            values.push(
                text.to_string()
                    .map_err(|_| invalid(format!("{what} 的 options.{key} 不是合法 UTF-8")))?,
            );
            continue;
        }
        if let Some(number) = item.as_number()
            && number.fract() == 0.0
            && number > 0.0
            && number <= 9_007_199_254_740_991.0
        {
            values.push(format!("{number:.0}"));
            continue;
        }
        return Err(invalid(format!(
            "{what} 的 options.{key} 元素必须是字符串或安全整数"
        )));
    }
    Ok(Some(values))
}

fn text_of(value: &Value<'_>, what: &str) -> Result<String, String> {
    match value.as_string() {
        Some(text) => text
            .to_string()
            .map_err(|_| invalid(format!("{what} 不是合法的 UTF-8"))),
        None => Err(invalid(format!("{what} 必须是字符串"))),
    }
}

fn invalid(message: impl Into<String>) -> String {
    format!("HBOT_GROUP_INVALID: {}", message.into())
}

/// 一次群管调用的结果：成功是 `undefined`，失败是 rejection。
struct GroupReply(Result<(), String>);

impl<'js> GroupReply {
    fn into_js(self, ctx: &Ctx<'js>) -> rquickjs::Result<Value<'js>> {
        match self.0 {
            Ok(()) => Ok(Value::new_undefined(ctx.clone())),
            Err(message) => Err(Exception::throw_message(ctx, &message)),
        }
    }
}

/// 一次入群申请查询的结果：成功是 `{ requests, nextCursor }`，失败是 rejection。
struct JoinRequestsReply(Result<GroupJoinRequestPage, String>);

impl<'js> JoinRequestsReply {
    fn into_js(self, ctx: &Ctx<'js>) -> rquickjs::Result<Value<'js>> {
        let page = match self.0 {
            Ok(page) => page,
            Err(message) => return Err(Exception::throw_message(ctx, &message)),
        };
        let out = Object::new(ctx.clone())?;
        let requests = Array::new(ctx.clone())?;
        for (index, request) in page.requests.iter().enumerate() {
            let item = Object::new(ctx.clone())?;
            item.set("requestId", request.request_id.as_str())?;
            item.set("user", request.user.as_str())?;
            item.set("username", request.username.as_str())?;
            item.set("applyAt", request.apply_at.as_str())?;
            item.set("source", request.apply_source.as_str())?;
            item.set("bot", request.bot)?;
            if let Some(invited_by) = &request.invited_by {
                item.set("invitedBy", invited_by.as_str())?;
            }
            if let Some(method) = &request.verify_method {
                item.set("verifyMethod", method.as_str())?;
            }
            if let Some(message) = &request.verify_message {
                item.set("verifyMessage", message.as_str())?;
            }
            if let Some(risk_tips) = &request.risk_tips {
                item.set("riskTips", risk_tips.as_str())?;
            }
            let qa = Array::new(ctx.clone())?;
            for (qa_index, entry) in request.review_qa.iter().enumerate() {
                let entry_obj = Object::new(ctx.clone())?;
                entry_obj.set("question", entry.question.as_str())?;
                entry_obj.set("answer", entry.answer.as_str())?;
                qa.set(qa_index, entry_obj)?;
            }
            item.set("reviewQa", qa)?;
            requests.set(index, item)?;
        }
        out.set("requests", requests)?;
        out.set("nextCursor", page.next_cursor.as_str())?;
        Ok(out.into_value())
    }
}

/// 一次群黑名单查询的结果：成功是 `{ users, nextCursor }`，失败是 rejection。
struct BlacklistReply(Result<GroupBlacklistPage, String>);

impl<'js> BlacklistReply {
    fn into_js(self, ctx: &Ctx<'js>) -> rquickjs::Result<Value<'js>> {
        let page = match self.0 {
            Ok(page) => page,
            Err(message) => return Err(Exception::throw_message(ctx, &message)),
        };
        let out = Object::new(ctx.clone())?;
        let users = Array::new(ctx.clone())?;
        for (index, user) in page.users.iter().enumerate() {
            let item = Object::new(ctx.clone())?;
            item.set("user", user.user.as_str())?;
            item.set("username", user.username.as_str())?;
            if let Some(union_id) = &user.union_id {
                item.set("unionId", union_id.as_str())?;
            }
            item.set("bannedAt", user.banned_at.as_str())?;
            item.set("bot", user.bot)?;
            users.set(index, item)?;
        }
        out.set("users", users)?;
        out.set("nextCursor", page.next_cursor.as_str())?;
        Ok(out.into_value())
    }
}

/// 一次群成员列表查询的结果：成功是 `{ members, nextCursor }`，失败是 rejection。
struct MembersReply(Result<GroupMemberPage, String>);

impl<'js> MembersReply {
    fn into_js(self, ctx: &Ctx<'js>) -> rquickjs::Result<Value<'js>> {
        let page = match self.0 {
            Ok(page) => page,
            Err(message) => return Err(Exception::throw_message(ctx, &message)),
        };
        let out = Object::new(ctx.clone())?;
        let members = Array::new(ctx.clone())?;
        for (index, member) in page.members.iter().enumerate() {
            let item = Object::new(ctx.clone())?;
            item.set("user", member.user.as_str())?;
            item.set("username", member.username.as_str())?;
            item.set("role", member.role.as_str())?;
            if let Some(bot) = member.bot {
                item.set("bot", bot)?;
            }
            if let Some(union_id) = &member.union_id {
                item.set("unionId", union_id.as_str())?;
            }
            if let Some(title) = &member.title {
                item.set("title", title.as_str())?;
            }
            members.set(index, item)?;
        }
        out.set("members", members)?;
        out.set("nextCursor", page.next_cursor.as_str())?;
        Ok(out.into_value())
    }
}

/// 一次入群自动审批策略列表查询的结果。
struct StrategyPageReply(Result<JoinApprovalStrategyPage, String>);

impl<'js> StrategyPageReply {
    fn into_js(self, ctx: &Ctx<'js>) -> rquickjs::Result<Value<'js>> {
        let page = match self.0 {
            Ok(page) => page,
            Err(message) => return Err(Exception::throw_message(ctx, &message)),
        };
        let out = Object::new(ctx.clone())?;
        let strategies = Array::new(ctx.clone())?;
        for (index, strategy) in page.strategies.iter().enumerate() {
            let item = Object::new(ctx.clone())?;
            item.set("strategyId", strategy.strategy_id.as_str())?;
            item.set("groupOpenids", string_array(ctx, &strategy.group_openids)?)?;
            item.set("groupIds", string_array(ctx, &strategy.group_ids)?)?;
            item.set("whitelistUserCount", strategy.whitelist_user_count)?;
            item.set("isEnable", strategy.is_enable)?;
            item.set("expireAt", strategy.expire_at.as_str())?;
            item.set("createdAt", strategy.created_at.as_str())?;
            item.set("updatedAt", strategy.updated_at.as_str())?;
            item.set("remark", strategy.remark.as_str())?;
            strategies.set(index, item)?;
        }
        out.set("strategies", strategies)?;
        out.set("nextCursor", page.next_cursor.as_str())?;
        Ok(out.into_value())
    }
}

/// 创建策略的结果。
struct StrategyCreatedReply(Result<JoinApprovalStrategyCreated, String>);

impl<'js> StrategyCreatedReply {
    fn into_js(self, ctx: &Ctx<'js>) -> rquickjs::Result<Value<'js>> {
        let created = match self.0 {
            Ok(created) => created,
            Err(message) => return Err(Exception::throw_message(ctx, &message)),
        };
        let out = Object::new(ctx.clone())?;
        out.set("strategyId", created.strategy_id.as_str())?;
        out.set("isEnable", created.is_enable)?;
        out.set("expireAt", created.expire_at.as_str())?;
        Ok(out.into_value())
    }
}

/// 修改策略的结果。
struct StrategyUpdatedReply(Result<JoinApprovalStrategyUpdated, String>);

impl<'js> StrategyUpdatedReply {
    fn into_js(self, ctx: &Ctx<'js>) -> rquickjs::Result<Value<'js>> {
        let updated = match self.0 {
            Ok(updated) => updated,
            Err(message) => return Err(Exception::throw_message(ctx, &message)),
        };
        let out = Object::new(ctx.clone())?;
        out.set("isEnable", updated.is_enable)?;
        out.set("expireAt", updated.expire_at.as_str())?;
        Ok(out.into_value())
    }
}

/// 白名单修改的结果。
struct WhitelistReply(Result<JoinApprovalWhitelistResult, String>);

impl<'js> WhitelistReply {
    fn into_js(self, ctx: &Ctx<'js>) -> rquickjs::Result<Value<'js>> {
        let result = match self.0 {
            Ok(result) => result,
            Err(message) => return Err(Exception::throw_message(ctx, &message)),
        };
        let out = Object::new(ctx.clone())?;
        out.set("strategyId", result.strategy_id.as_str())?;
        out.set("whitelistUserCount", result.whitelist_user_count)?;
        out.set("updatedAt", result.updated_at.as_str())?;
        Ok(out.into_value())
    }
}

fn string_array<'js>(ctx: &Ctx<'js>, values: &[String]) -> rquickjs::Result<Array<'js>> {
    let array = Array::new(ctx.clone())?;
    for (index, value) in values.iter().enumerate() {
        array.set(index, value.as_str())?;
    }
    Ok(array)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rquickjs::{Context, Runtime};

    fn parse(source: &str) -> Result<PageQuery, String> {
        parse_with(source, "ctx.group.listJoinRequests")
    }

    fn parse_with(source: &str, what: &str) -> Result<PageQuery, String> {
        let runtime = Runtime::new().expect("runtime");
        let context = Context::full(&runtime).expect("context");
        context.with(|ctx| {
            let value: Value = ctx.eval(source).expect("fixture evaluates");
            parse_page_query(Some(&value), what)
        })
    }

    #[test]
    fn list_query_accepts_documented_fields() {
        let query = parse("({ conversationId: 'g1', cursor: 'c1', limit: 5 })").expect("合法查询");
        assert_eq!(query.conversation, "g1");
        assert_eq!(query.cursor.as_deref(), Some("c1"));
        assert_eq!(query.limit, Some(5));
    }

    #[test]
    fn list_query_rejects_unknown_fields_and_bad_types() {
        assert!(
            parse("({ conversationId: 'g1', limit: 5, page: 2 })")
                .expect_err("未知字段必须拒绝")
                .contains("options.page")
        );
        assert!(
            parse("({ limit: 5 })")
                .expect_err("缺 conversationId 必须拒绝")
                .contains("conversationId")
        );
        assert!(
            parse("({ conversationId: 'g1', limit: '5' })")
                .expect_err("limit 类型必须拒绝")
                .contains("options.limit")
        );
    }

    #[test]
    fn blacklist_query_reports_its_own_entry_point() {
        let error = parse_with(
            "({ conversationId: 'g1', page: 2 })",
            "ctx.group.listBlacklist",
        )
        .expect_err("未知字段必须拒绝");
        assert!(error.contains("ctx.group.listBlacklist"));
        assert!(error.contains("options.page"));
    }

    #[test]
    fn members_reply_only_emits_optional_fields_the_platform_gave() {
        let page = GroupMemberPage {
            members: vec![
                hbot_core::GroupMember {
                    user: "u1".to_owned(),
                    username: "群主".to_owned(),
                    role: hbot_core::GroupMemberRole::Owner,
                    bot: Some(false),
                    union_id: Some("union-1".to_owned()),
                    title: None,
                },
                hbot_core::GroupMember {
                    user: "u2".to_owned(),
                    username: "成员".to_owned(),
                    role: hbot_core::GroupMemberRole::Member,
                    bot: None,
                    union_id: None,
                    title: Some("值班".to_owned()),
                },
            ],
            next_cursor: "c2".to_owned(),
        };
        let runtime = Runtime::new().expect("runtime");
        let context = Context::full(&runtime).expect("context");
        context.with(|ctx| {
            let value = MembersReply(Ok(page))
                .into_js(&ctx)
                .expect("成员页应转成 JS");
            ctx.globals().set("out", value).expect("set out");
            let user: String = ctx.eval("out.members[0].user").expect("user");
            let next: String = ctx.eval("out.nextCursor").expect("cursor");
            assert_eq!(user, "u1");
            assert_eq!(next, "c2");
            let first_has_title: bool = ctx.eval("'title' in out.members[0]").expect("title key");
            let second_has_bot: bool = ctx.eval("'bot' in out.members[1]").expect("bot key");
            let second_title: String = ctx.eval("out.members[1].title").expect("title");
            assert!(!first_has_title, "平台没给 title 时不能编一个");
            assert!(!second_has_bot, "平台没给 bot 时不能编一个");
            assert_eq!(second_title, "值班");
        });
    }

    fn eval<T>(source: &str, extract: impl FnOnce(&Value<'_>) -> T) -> T {
        let runtime = Runtime::new().expect("runtime");
        let context = Context::full(&runtime).expect("context");
        context.with(|ctx| {
            let value: Value = ctx.eval(source).expect("fixture evaluates");
            extract(&value)
        })
    }

    #[test]
    fn strategy_list_options_are_optional_and_bounded() {
        let (cursor, limit) = parse_strategy_list(None).expect("省略 options 应当合法");
        assert_eq!(cursor, None);
        assert_eq!(limit, None);
        eval("({ cursor: 'c1', limit: 50 })", |value| {
            let (cursor, limit) = parse_strategy_list(Some(value)).expect("合法查询");
            assert_eq!(cursor.as_deref(), Some("c1"));
            assert_eq!(limit, Some(50));
        });
        eval("({ page: 1 })", |value| {
            let error = parse_strategy_list(Some(value)).expect_err("未知字段必须拒绝");
            assert!(error.contains("listJoinApprovalStrategies"));
            assert!(error.contains("options.page"));
        });
    }

    #[test]
    fn create_strategy_accepts_string_or_safe_integer_group_ids() {
        eval(
            "({ groupIds: ['10001', 10002], isEnable: false, expireAt: '2027-01-01T00:00:00Z', remark: '备注' })",
            |value| {
                let request = parse_create_strategy(Some(value)).expect("合法创建参数");
                assert_eq!(request.group_ids, vec!["10001", "10002"]);
                assert!(request.group_openids.is_empty());
                assert!(!request.is_enable);
                assert_eq!(request.expire_at.as_deref(), Some("2027-01-01T00:00:00Z"));
                assert_eq!(request.remark.as_deref(), Some("备注"));
            },
        );
        eval("({ groupIds: [Number.MAX_SAFE_INTEGER + 2] })", |value| {
            let error = parse_create_strategy(Some(value)).expect_err("超出安全整数必须拒绝");
            assert!(error.contains("安全整数"), "{error}");
        });
        eval("({ groupOpenids: ['G1'], unknown: true })", |value| {
            let error = parse_create_strategy(Some(value)).expect_err("未知字段必须拒绝");
            assert!(error.contains("options.unknown"), "{error}");
        });
    }

    #[test]
    fn update_strategy_parses_group_action_and_requires_op() {
        eval(
            "({ strategyId: 'S-1', groupAction: { op: 'del', groupIds: ['10001'] } })",
            |value| {
                let request = parse_update_strategy(Some(value)).expect("合法修改参数");
                let action = request.group_action.expect("应当有 groupAction");
                assert_eq!(action.op, Some(JoinApprovalGroupOp::Remove));
                assert_eq!(action.group_ids, vec!["10001"]);
            },
        );
        eval(
            "({ strategyId: 'S-1', groupAction: { groupIds: ['10001'] } })",
            |value| {
                let error = parse_update_strategy(Some(value)).expect_err("缺 op 必须拒绝");
                assert!(error.contains("op"), "{error}");
            },
        );
        eval(
            "({ strategyId: 'S-1', groupAction: { op: 'move', groupIds: ['1'] } })",
            |value| {
                let error = parse_update_strategy(Some(value)).expect_err("未知 op 必须拒绝");
                assert!(error.contains("add 或 del"), "{error}");
            },
        );
    }

    #[test]
    fn strategy_id_options_reject_extra_fields() {
        eval("({ strategyId: 'S-1' })", |value| {
            assert_eq!(
                parse_strategy_id_options(Some(value), "ctx.group.deleteJoinApprovalStrategy")
                    .expect("合法参数"),
                "S-1"
            );
        });
        eval("({ strategyId: 'S-1', force: true })", |value| {
            let error =
                parse_strategy_id_options(Some(value), "ctx.group.deleteJoinApprovalStrategy")
                    .expect_err("未知字段必须拒绝");
            assert!(error.contains("options.force"), "{error}");
        });
    }

    #[test]
    fn whitelist_update_parses_op_and_user_list() {
        eval(
            "({ strategyId: 'S-1', op: 'add', whitelistUsers: ['12345', '67890'] })",
            |value| {
                let request = parse_whitelist_update(Some(value)).expect("合法白名单参数");
                assert_eq!(request.op, JoinApprovalGroupOp::Add);
                assert_eq!(request.whitelist_users, vec!["12345", "67890"]);
            },
        );
        eval(
            "({ strategyId: 'S-1', op: 'add', whitelistUsers: '12345' })",
            |value| {
                let error = parse_whitelist_update(Some(value)).expect_err("非数组必须拒绝");
                assert!(error.contains("必须是数组"), "{error}");
            },
        );
        eval(
            "({ strategyId: 'S-1', op: 'remove', whitelistUsers: [] })",
            |value| {
                let error = parse_whitelist_update(Some(value)).expect_err("未知 op 必须拒绝");
                assert!(error.contains("add 或 del"), "{error}");
            },
        );
    }
}
