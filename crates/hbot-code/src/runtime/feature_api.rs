//! `ctx.feature` —— 功能包开关与配置的 JS 面。
//!
//! 快照由宿主在每条消息事件里拼好（`hbot-rpc` 读 `compiled.features()` + 会话状态），
//! 这里只负责查表、抛带稳定码的错误，不碰数据库、不自己算默认值。
//!
//! 三个方法是同步的：数据已经在事件里，没有 I/O 可等。功能包用它们决定
//! 「这个会话要不要处理这条消息」：
//!
//! ```ts
//! if (!ctx.feature.enabled("signin")) return;
//! const config = ctx.feature.config("signin");
//! ```

use std::sync::Arc;

use rquickjs::{Ctx, Exception, Function, Object, Value};

use crate::error::CodeError;
use crate::feature::{FeatureSlot, FeatureState, UNKNOWN_CODE};

/// 装 `__hbot.feature = { enabled, config, list }`。
pub(crate) fn install<'js>(
    ctx: &Ctx<'js>,
    slot: &Arc<FeatureSlot>,
) -> Result<Object<'js>, CodeError> {
    let enabled = {
        let slot = Arc::clone(slot);
        Function::new(
            ctx.clone(),
            move |handle: Ctx<'js>, id: String| -> rquickjs::Result<bool> {
                let state = lookup(&handle, &slot, &id)?;
                Ok(state.enabled)
            },
        )
        .and_then(|function| function.with_name("enabled"))
        .map_err(super::js_error)?
    };

    let config = {
        let slot = Arc::clone(slot);
        Function::new(
            ctx.clone(),
            move |handle: Ctx<'js>, id: String| -> rquickjs::Result<Value<'js>> {
                let state = lookup(&handle, &slot, &id)?;
                handle
                    .json_parse(state.config.to_string())
                    .map_err(|error| {
                        Exception::throw_message(
                            &handle,
                            &format!("{UNKNOWN_CODE}: 配置不是合法 JSON：{error}"),
                        )
                    })
            },
        )
        .and_then(|function| function.with_name("config"))
        .map_err(super::js_error)?
    };

    let list = {
        let slot = Arc::clone(slot);
        Function::new(
            ctx.clone(),
            move |handle: Ctx<'js>| -> rquickjs::Result<Value<'js>> {
                let states = slot.states();
                handle.json_parse(serde_json::to_string(&states).map_err(|error| {
                    Exception::throw_message(
                        &handle,
                        &format!("{UNKNOWN_CODE}: 功能包列表无法序列化：{error}"),
                    )
                })?)
            },
        )
        .and_then(|function| function.with_name("list"))
        .map_err(super::js_error)?
    };

    let object = Object::new(ctx.clone()).map_err(super::js_error)?;
    object.set("enabled", enabled).map_err(super::js_error)?;
    object.set("config", config).map_err(super::js_error)?;
    object.set("list", list).map_err(super::js_error)?;
    Ok(object)
}

fn lookup<'js>(ctx: &Ctx<'js>, slot: &FeatureSlot, id: &str) -> rquickjs::Result<FeatureState> {
    slot.get(id).ok_or_else(|| {
        let mut known: Vec<String> = slot.states().into_iter().map(|state| state.id).collect();
        known.sort();
        let known = if known.is_empty() {
            "（这个项目还没有功能包）".to_owned()
        } else {
            known.join(" / ")
        };
        Exception::throw_message(
            ctx,
            &format!(
                "{UNKNOWN_CODE}: 没有功能包 `{id}`；已加载：{known}。\
                 先在 src/features/{id}/feature.json 写清单，并确认编译已加载"
            ),
        )
    })
}
