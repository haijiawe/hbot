use std::collections::BTreeMap;
use std::time::Duration;

use hbot_agent::{ToolCallRequest, ToolOutput};
use hbot_core::redact::{redact_json, redact_text};
use serde_json::Value;

/// 参数进日志的字符上限（脱敏之后再截断）。
pub const MAX_ARG_CHARS: usize = 400;

/// 工具输出进日志的字符上限。
pub const MAX_OUTPUT_CHARS: usize = 240;

/// 单个参数**值**进日志的字符上限（先按值截断，再整体截断：否则一段长文件内容
/// 会把同一行里的其它参数全挤出 400 字符，日志就只剩半截正文）。
pub const MAX_ARG_VALUE_CHARS: usize = 120;

/// 整轮错误进日志的字符上限。
pub const MAX_ERROR_CHARS: usize = 400;

/// 工具参数进日志的形状（按值截断 + 脱敏 + 整体截断）。
pub fn describe_arguments(arguments: &Value) -> String {
    // `serde_json::Map` 默认是 BTreeMap：这里再排一次序，保证同样的参数写出同样的行
    // （日志 diff 与测试断言都需要稳定顺序）。
    let bounded = truncate_values(arguments, MAX_ARG_VALUE_CHARS);
    let redacted = sort_keys(&redact_json(&bounded));
    truncate_chars(&redacted.to_string(), MAX_ARG_CHARS)
}

/// 工具输出进日志的形状（脱敏 + 截断）。
pub fn describe_output(output: &ToolOutput) -> String {
    let text = redact_text(&output.content);
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    truncate_chars(&text, MAX_OUTPUT_CHARS)
}

/// 一次工具调用的日志行：工具名 + 成功/失败 + 耗时（+ 脱敏参数/输出）。
///
/// 返回 `(level, line)`：成功是 `info`，失败是 `error`（`logs_tail` 按它着色，用户
/// 一眼能看到哪一步炸了）。
pub fn tool_result_line(
    call: &ToolCallRequest,
    output: &ToolOutput,
    elapsed: Duration,
) -> (&'static str, String) {
    let millis = elapsed.as_millis();
    let arguments = describe_arguments(&call.arguments);
    if output.is_error {
        (
            "error",
            format!(
                "agent 工具 {} 失败（{millis} ms）参数 {arguments} 输出 {}",
                call.name,
                describe_output(output)
            ),
        )
    } else {
        (
            "info",
            format!(
                "agent 工具 {} 成功（{millis} ms）参数 {arguments}",
                call.name
            ),
        )
    }
}

/// 整轮失败的日志行。
pub fn turn_failure_line(error: &str) -> String {
    format!(
        "agent 本轮失败：{}",
        truncate_chars(&redact_text(error), MAX_ERROR_CHARS)
    )
}

/// 整轮取消的日志行（不是失败，别让用户以为炸了）。
pub fn turn_cancel_line() -> String {
    "agent 本轮已取消".to_owned()
}

/// 一次模型请求的 token 用量：账本按会话相加；不含成本（宿主还没有价目表）。
pub fn usage_line(usage: &hbot_agent::Usage) -> String {
    format!(
        "agent usage prompt={} completion={} total={}",
        usage.prompt_tokens, usage.completion_tokens, usage.total_tokens
    )
}

/// 稳定顺序：`serde_json` 默认 `BTreeMap` 已经有序，这里只在开了 `preserve_order`
/// 时兜底（编排形状不变，排序是可预测日志的一部分）。
fn sort_keys(value: &Value) -> Value {
    match value {
        Value::Object(map) => {
            let mut sorted: BTreeMap<&String, Value> = BTreeMap::new();
            for (key, item) in map {
                sorted.insert(key, sort_keys(item));
            }
            Value::Object(sorted.into_iter().map(|(k, v)| (k.clone(), v)).collect())
        }
        Value::Array(items) => Value::Array(items.iter().map(sort_keys).collect()),
        other => other.clone(),
    }
}

/// 把每个字符串值截到 `max` 个字符（递归）。
fn truncate_values(value: &Value, max: usize) -> Value {
    match value {
        Value::Object(map) => Value::Object(
            map.iter()
                .map(|(key, item)| (key.clone(), truncate_values(item, max)))
                .collect(),
        ),
        Value::Array(items) => Value::Array(
            items
                .iter()
                .map(|item| truncate_values(item, max))
                .collect(),
        ),
        Value::String(text) => Value::String(truncate_chars(text, max)),
        other => other.clone(),
    }
}

/// 按字符截断（不切 UTF-8），超长补 `…`。
fn truncate_chars(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_owned();
    }
    let mut out: String = text.chars().take(max).collect();
    out.push('…');
    out
}
