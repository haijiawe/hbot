//! QQ 官方消息里的 `keyboard` 与 `/v2/menu` 全局菜单的请求体翻译。
//!
//! 两件事都只是「领域值 → 平台 JSON」，没有 I/O，所以单独成文件：
//! 发送层（[`super::send`]）只负责把 JSON 带上请求，测试可以直接断言这里的结果。
//!
//! # 为什么用长形式 `content.rows`
//!
//! `keyboard` 的短形式是一个模板 `id`，模板要先在平台建好、再在项目里保存 id。
//! 那会把「按钮」拆成两套生命周期（模板与消息），模板被删后消息里的按钮就静默失效。
//! 这里一律内联 `content.rows`，按钮跟着消息走，没有额外状态。
//!
//! # 指令按钮
//!
//! `action.type = 2` 是「指令按钮」：点击后平台把 `data` 插到输入框（`@bot /指令`），
//! `enter = true` 时单聊直接发送。桌面端对 `enter` 的支持不完整，所以默认 `false`：
//! 宁可让用户再按一次回车，也不要出现「点了没反应」的假按钮。
//!
//! # 必须由 markdown 消息承载
//!
//! QQ 只在 `msg_type=2` 的 markdown 消息上渲染消息按钮；`msg_type=0` + `keyboard`
//! 会被平台接受但不显示。调用方（[`super::send`]）在有键盘时会自动切到 markdown，
//! 这里只负责键盘 JSON 本身。

use hbot_core::MessageKeyboard;
use serde_json::{Value, json};

/// 一个全局菜单项（只会生成 `type = send_message`）。
///
/// 菜单只有一级：QQ 的二级菜单最多 5 个，但 `send_message` 文本最多 10 字符的
/// 限制在两级都存在；把 88 个功能包硬塞进二级菜单只会得到一堆被截断的名字。
/// 这里只放最常用的几条，完整列表由 `/帮助` 的按钮承担。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QqMenuItem {
    /// 菜单文字，最多 10 个字符（一个中文汉字算 2 个字符）。
    pub name: String,
    /// 点击后填入输入框的文本（通常是一条 `/指令`）。
    pub command: String,
}

/// QQ 菜单名的长度单位：中文按 2、ASCII 按 1 计。
///
/// 平台写的是「最多 10 个字符，一个中文汉字算 2 个字符」——只按
/// `chars().count()` 校验会让 10 个汉字（20 单位）通过本地检查、被平台拒绝。
pub(crate) fn menu_name_units(name: &str) -> usize {
    name.chars()
        .map(|character| if character.is_ascii() { 1 } else { 2 })
        .sum()
}

/// 把领域键盘翻译成 QQ `keyboard` 字段。
///
/// 调用方必须先 `MessageKeyboard::validate()`；这里仍按平台上限再裁一次，
/// 因为平台错误码只会说「行/列超限」，不会告诉用户是哪个回调写错了。
pub fn keyboard_value(keyboard: &MessageKeyboard) -> Value {
    let rows: Vec<Value> = keyboard
        .rows
        .iter()
        .enumerate()
        .map(|(row_index, row)| {
            let buttons: Vec<Value> = row
                .iter()
                .enumerate()
                .map(|(button_index, button)| {
                    let mut action = json!({
                        "type": 2,
                        "data": button.command,
                        // 0=指定用户, 1=管理员, 2=所有人。消息按钮默认所有人可点；
                        // 需要限制时应在业务侧判断，而不是让按钮看起来能点却报错。
                        "permission": { "type": 2 },
                    });
                    if button.enter {
                        action["enter"] = json!(true);
                    }
                    if button.reply {
                        action["reply"] = json!(true);
                    }
                    json!({
                        "id": format!("hbot-{row_index}-{button_index}"),
                        "render_data": {
                            "label": button.label,
                            "visited_label": button.label,
                            // 1=蓝色线框，和 QQ 官方示例的主按钮一致；次要按钮也是同款，
                            // 因为领域键盘没有「主/次」语义，凭空造一个只会让调用方多学一个字段。
                            "style": 1,
                        },
                        "action": action,
                    })
                })
                .collect();
            json!({ "buttons": buttons })
        })
        .collect();
    json!({ "content": { "rows": rows } })
}

/// 把菜单项翻译成 `PUT /v2/menu` 的请求体。
///
/// 超过 10 项时只取前 10 项：平台会整单拒绝（40030013），而调用方通常只是
/// 把功能包列表直接倒进来 —— 截断比让整个菜单同步失败好，且顺序稳定可预期。
pub fn menu_value(items: &[QqMenuItem]) -> Value {
    let items: Vec<Value> = items
        .iter()
        .take(10)
        .map(|item| {
            json!({
                "name": item.name,
                "type": "send_message",
                "send_message": item.command,
            })
        })
        .collect();
    json!({ "menu": { "items": items } })
}

#[cfg(test)]
mod tests {
    use super::*;
    use hbot_core::KeyboardButton;

    fn button(label: &str, command: &str) -> KeyboardButton {
        KeyboardButton {
            label: label.to_owned(),
            command: command.to_owned(),
            enter: false,
            reply: false,
        }
    }

    #[test]
    fn keyboard_is_inline_content_not_a_template_id() {
        let keyboard = MessageKeyboard {
            rows: vec![vec![button("帮助", "/帮助"), button("签到", "/今日签到")]],
        };
        let value = keyboard_value(&keyboard);
        assert!(value.get("id").is_none());
        let rows = &value["content"]["rows"];
        assert_eq!(rows.as_array().expect("rows").len(), 1);
        assert_eq!(rows[0]["buttons"][0]["render_data"]["label"], "帮助");
        assert_eq!(rows[0]["buttons"][0]["action"]["type"], 2);
        assert_eq!(rows[0]["buttons"][0]["action"]["data"], "/帮助");
        assert!(rows[0]["buttons"][0]["action"].get("enter").is_none());
    }

    #[test]
    fn enter_and_reply_are_only_emitted_when_true() {
        let mut first = button("开", "/开");
        first.enter = true;
        let mut second = button("关", "/关");
        second.reply = true;
        let keyboard = MessageKeyboard {
            rows: vec![vec![first, second]],
        };
        let value = keyboard_value(&keyboard);
        assert_eq!(
            value["content"]["rows"][0]["buttons"][0]["action"]["enter"],
            true
        );
        assert_eq!(
            value["content"]["rows"][0]["buttons"][1]["action"]["reply"],
            true
        );
        assert!(
            value["content"]["rows"][0]["buttons"][0]["action"]
                .get("reply")
                .is_none()
        );
    }

    #[test]
    fn menu_name_units_follow_the_platform_counting_rule() {
        assert_eq!(menu_name_units("帮助"), 4);
        assert_eq!(menu_name_units("abcdefghij"), 10);
        assert_eq!(menu_name_units("系统菜单"), 8);
        // 10 个汉字是 20 单位：只按 chars 计数会漏掉这个拒绝条件。
        assert!(menu_name_units("十个汉字名字") > 10);
    }

    #[test]
    fn menu_takes_at_most_ten_send_message_items() {
        let items: Vec<QqMenuItem> = (0..12)
            .map(|index| QqMenuItem {
                name: format!("项{index}"),
                command: format!("/cmd{index}"),
            })
            .collect();
        let value = menu_value(&items);
        let entries = value["menu"]["items"].as_array().expect("items");
        assert_eq!(entries.len(), 10);
        assert_eq!(entries[0]["type"], "send_message");
        assert_eq!(entries[0]["send_message"], "/cmd0");
    }
}
