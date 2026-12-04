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
use rquickjs::{Ctx, Exception, Function, Object, Value};

use crate::error::CodeError;
use crate::group::GroupSlot;
use hbot_core::{GroupActionKind, GroupActionRequest};

/// 装 `__hbot.group = { perform }`。
pub(crate) fn install<'js>(
    ctx: &Ctx<'js>,
    slot: &Arc<GroupSlot>,
) -> Result<Object<'js>, CodeError> {
    let slot = Arc::clone(slot);
    let perform = Function::new(
        ctx.clone(),
        Async(
            move |handle: Ctx<'js>, action: Value<'js>, options: Opt<Value<'js>>| {
                let prepared = parse_request(&action, options.0.as_ref());
                let slot = Arc::clone(&slot);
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
    Ok(object)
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
