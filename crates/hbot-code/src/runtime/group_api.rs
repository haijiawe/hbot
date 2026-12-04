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
use hbot_core::{GroupActionKind, GroupActionRequest, GroupBlacklistPage, GroupJoinRequestPage};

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
        conversation: get_required_string(object, "conversationId")?,
        cursor: get_optional_string(object, "cursor")?,
        limit: get_optional_u32(object, "limit")?,
    })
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
    match object.get::<_, Option<Value<'_>>>(key) {
        Ok(Some(value)) if !value.is_undefined() && !value.is_null() => {
            text_of(&value, &format!("ctx.group.perform 的 options.{key}"))
        }
        Ok(_) => Err(invalid(format!("ctx.group.perform 缺少 options.{key}"))),
        Err(error) => Err(invalid(format!("读取 options.{key} 失败：{error}"))),
    }
}

fn get_optional_string(object: &Object<'_>, key: &str) -> Result<Option<String>, String> {
    match object.get::<_, Option<Value<'_>>>(key) {
        Ok(Some(value)) if !value.is_undefined() && !value.is_null() => Ok(Some(text_of(
            &value,
            &format!("ctx.group.perform 的 options.{key}"),
        )?)),
        Ok(_) => Ok(None),
        Err(error) => Err(invalid(format!("读取 options.{key} 失败：{error}"))),
    }
}

fn get_optional_u32(object: &Object<'_>, key: &str) -> Result<Option<u32>, String> {
    match object.get::<_, Option<Value<'_>>>(key) {
        Ok(Some(value)) if !value.is_undefined() && !value.is_null() => value
            .get::<u32>()
            .map(Some)
            .map_err(|_| invalid(format!("options.{key} 必须是非负整数"))),
        Ok(_) => Ok(None),
        Err(error) => Err(invalid(format!("读取 options.{key} 失败：{error}"))),
    }
}

fn get_optional_bool(object: &Object<'_>, key: &str) -> Result<Option<bool>, String> {
    match object.get::<_, Option<Value<'_>>>(key) {
        Ok(Some(value)) if !value.is_undefined() && !value.is_null() => value
            .get::<bool>()
            .map(Some)
            .map_err(|_| invalid(format!("options.{key} 必须是布尔值"))),
        Ok(_) => Ok(None),
        Err(error) => Err(invalid(format!("读取 options.{key} 失败：{error}"))),
    }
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
}
