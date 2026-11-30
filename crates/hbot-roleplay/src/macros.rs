//! 宏展开：`{{char}}`、`{{user}}`、`{{if::…}}`、`{{random::…}}`、变量宏等。
//!
//! 只认固定的一份名单；不认识的宏原样保留（与 ST 的行为一致），这样"作者写了
//! 一个本实现没有的宏"会显式留在提示词里，而不是被悄悄删掉。
//!
//! 变量宏的读写容器由调用方传入（[`VariableStore`]）；这一层不决定变量存在
//! 哪里，只负责展开与修改。支持的写法见 `docs/20-roleplay.md`。

use std::cell::RefCell;
use std::collections::BTreeMap;

use serde_json::Value;

/// 变量宏的运行时容器。
///
/// `chat` 对应 `{{getvar}}` / `{{setvar}}`，`global` 对应
/// `{{getglobalvar}}` / `{{setglobalvar}}`。宿主当前把两份都按 Bot 保存：
/// 接口没有 chat id，无法做到真正的“每段聊天独立”。
#[derive(Debug, Clone, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct VariableStore {
    /// 局部变量。
    pub chat: BTreeMap<String, Value>,
    /// 全局变量（当前同样按 Bot 落盘）。
    pub global: BTreeMap<String, Value>,
}

impl VariableStore {
    /// 两份命名空间都为空。
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.chat.is_empty() && self.global.is_empty()
    }

    fn map(&self, global: bool) -> &BTreeMap<String, Value> {
        if global { &self.global } else { &self.chat }
    }

    fn map_mut(&mut self, global: bool) -> &mut BTreeMap<String, Value> {
        if global {
            &mut self.global
        } else {
            &mut self.chat
        }
    }
}

/// 生成时刻，供 `{{time}}` / `{{date}}` / `{{weekday}}` 使用。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MacroClock {
    /// `HH:MM`。
    pub time: String,
    /// `YYYY-MM-DD`。
    pub date: String,
    /// 英文星期名（Sunday…Saturday）。
    pub weekday: String,
    /// `HH:MM:SS`。
    pub isotime: String,
    /// `YYYY-MM-DD`。
    pub isodate: String,
}

impl MacroClock {
    /// 由 Unix 毫秒与固定时区偏移构造。
    ///
    /// 这里不读系统时区：同一个 bot 在不同机器上要给出同样的结果，偏移由调用方
    /// （`.hbot/roleplay/<bot>.json` 的 `utc_offset_minutes`）显式给。
    #[must_use]
    pub fn from_unix_millis(millis: i64, offset_minutes: i32) -> Self {
        let shifted = millis.saturating_add(i64::from(offset_minutes).saturating_mul(60_000));
        let days = shifted.div_euclid(86_400_000);
        let of_day = shifted.rem_euclid(86_400_000);
        let (year, month, day) = civil_from_days(days);
        let hour = of_day / 3_600_000;
        let minute = (of_day / 60_000) % 60;
        let second = (of_day / 1_000) % 60;
        const WEEKDAYS: [&str; 7] = [
            "Sunday",
            "Monday",
            "Tuesday",
            "Wednesday",
            "Thursday",
            "Friday",
            "Saturday",
        ];
        // 1970-01-01 是星期四：0 号下标是周日，所以要 +4。
        let weekday = WEEKDAYS[usize::try_from((days + 4).rem_euclid(7)).unwrap_or(0)];
        Self {
            time: format!("{hour:02}:{minute:02}"),
            date: format!("{year:04}-{month:02}-{day:02}"),
            weekday: weekday.to_owned(),
            isotime: format!("{hour:02}:{minute:02}:{second:02}"),
            isodate: format!("{year:04}-{month:02}-{day:02}"),
        }
    }
}

/// 宏展开所需的上下文；全部借用，避免每次展开复制角色卡。
pub struct MacroContext<'a> {
    /// 角色名。
    pub char_name: &'a str,
    /// 用户名。
    pub user_name: &'a str,
    /// 角色描述。
    pub description: &'a str,
    /// 性格。
    pub personality: &'a str,
    /// 场景。
    pub scenario: &'a str,
    /// 用户 persona 描述。
    pub persona: &'a str,
    /// 示例对话原文。
    pub mes_examples: &'a str,
    /// 开场白。
    pub first_mes: &'a str,
    /// 生成时刻。
    pub clock: &'a MacroClock,
    /// 变量容器；`None` 时变量宏原样保留。
    pub variables: Option<&'a RefCell<VariableStore>>,
    /// 是否允许 `setvar` / `deletevar` 真正写容器。
    ///
    /// token 预算探测会把它设为 `false`：只读 `getvar`，不产生副作用。
    pub write_variables: bool,
}

impl MacroContext<'_> {
    /// 同一份上下文的只读副本，供预算探测使用。
    pub(crate) fn read_only(&self) -> Self {
        Self {
            char_name: self.char_name,
            user_name: self.user_name,
            description: self.description,
            personality: self.personality,
            scenario: self.scenario,
            persona: self.persona,
            mes_examples: self.mes_examples,
            first_mes: self.first_mes,
            clock: self.clock,
            variables: self.variables,
            write_variables: false,
        }
    }
}

/// 展开一段文本。
///
/// `seed` 决定 `{{random::…}}` / `{{pick::…}}` 选哪一个，保证同一轮重生成
/// 得到同样的结果；换一轮就换 seed。
#[must_use]
pub fn expand(text: &str, context: &MacroContext<'_>, seed: u64) -> String {
    let conditioned = expand_conditionals(text, context, seed, 0);
    let mut current = conditioned;
    for _ in 0..3 {
        let next = expand_pass(&current, context, seed);
        if next == current {
            break;
        }
        current = next;
    }
    current
        .replace("<BOT>", context.char_name)
        .replace("<USER>", context.user_name)
}

/// 展开 `{{if::条件::真::假}}`；支持嵌套，最多 8 层。
fn expand_conditionals(text: &str, context: &MacroContext<'_>, seed: u64, depth: usize) -> String {
    if depth > 8 {
        return text.to_owned();
    }
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find("{{if::") {
        out.push_str(&rest[..start]);
        let Some(end) = token_end(rest, start) else {
            out.push_str(&rest[start..]);
            return out;
        };
        let inner = &rest[start + 2..end - 2];
        let body = inner.strip_prefix("if::").unwrap_or(inner);
        let parts = split_top_level(body, "::", 3);
        let condition = parts.first().copied().unwrap_or_default();
        let yes = parts.get(1).copied().unwrap_or_default();
        let no = parts.get(2).copied().unwrap_or_default();
        let condition = expand_pass(condition, context, seed);
        let chosen = if truthy(&condition) { yes } else { no };
        out.push_str(&expand_conditionals(chosen, context, seed, depth + 1));
        rest = &rest[end..];
    }
    out.push_str(rest);
    out
}

/// 一轮普通宏替换。`{{if::…}}` 不在这里处理（它需要先选分支）。
fn expand_pass(text: &str, context: &MacroContext<'_>, seed: u64) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    let mut index = 0_u64;
    while let Some(start) = rest.find("{{") {
        out.push_str(&rest[..start]);
        let Some(end) = token_end(rest, start) else {
            out.push_str(&rest[start..]);
            return out;
        };
        let inner = &rest[start + 2..end - 2];
        match token_value(inner, context, seed, index) {
            Some(value) => out.push_str(&value),
            None => {
                out.push_str("{{");
                out.push_str(inner);
                out.push_str("}}");
            }
        }
        rest = &rest[end..];
        index += 1;
    }
    out.push_str(rest);
    out
}

/// 按 `::` 切分，但跳过 `{{…}}` 内部的分隔符；最多切出 `max_parts` 段。
fn split_top_level<'a>(text: &'a str, separator: &str, max_parts: usize) -> Vec<&'a str> {
    let bytes = text.as_bytes();
    let separator = separator.as_bytes();
    let mut parts = Vec::new();
    let mut depth = 0_u32;
    let mut start = 0_usize;
    let mut index = 0_usize;
    while index < bytes.len() {
        if index + 1 < bytes.len() && bytes[index] == b'{' && bytes[index + 1] == b'{' {
            depth += 1;
            index += 2;
            continue;
        }
        if index + 1 < bytes.len() && bytes[index] == b'}' && bytes[index + 1] == b'}' {
            depth = depth.saturating_sub(1);
            index += 2;
            continue;
        }
        if depth == 0 && parts.len() + 1 < max_parts && bytes[index..].starts_with(separator) {
            parts.push(&text[start..index]);
            index += separator.len();
            start = index;
            continue;
        }
        index += 1;
    }
    parts.push(&text[start..]);
    parts
}

/// 从一个 `{{` 开始找配对的 `}}`（按嵌套层数配对）；返回闭合之后的下标。
fn token_end(text: &str, start: usize) -> Option<usize> {
    let bytes = text.as_bytes();
    let mut depth = 0_u32;
    let mut index = start;
    while index + 1 < bytes.len() {
        if bytes[index] == b'{' && bytes[index + 1] == b'{' {
            depth += 1;
            index += 2;
            continue;
        }
        if bytes[index] == b'}' && bytes[index + 1] == b'}' {
            depth = depth.saturating_sub(1);
            index += 2;
            if depth == 0 {
                return Some(index);
            }
            continue;
        }
        index += 1;
    }
    None
}

fn token_value(inner: &str, context: &MacroContext<'_>, seed: u64, index: u64) -> Option<String> {
    let inner = inner.trim();
    if inner.starts_with("//") {
        return Some(String::new());
    }
    if let Some(rest) = inner.strip_prefix("random::") {
        return Some(pick_variant(rest, seed, index));
    }
    if let Some(rest) = inner.strip_prefix("pick::") {
        return Some(pick_variant(rest, seed, index));
    }
    if let Some(rest) = inner
        .strip_prefix("roll::")
        .or_else(|| inner.strip_prefix("roll:"))
    {
        return Some(roll_value(rest, seed, index));
    }
    if let Some(value) = variable_macro(inner, context) {
        return Some(value);
    }
    let value = match inner.to_ascii_lowercase().as_str() {
        "char" | "charname" => context.char_name,
        "user" | "username" => context.user_name,
        "description" => context.description,
        "personality" => context.personality,
        "scenario" => context.scenario,
        "persona" => context.persona,
        "mesexamples" | "mes_examples" => context.mes_examples,
        "charfirstmessage" | "first_mes" => context.first_mes,
        "time" => &context.clock.time,
        "date" => &context.clock.date,
        "weekday" => &context.clock.weekday,
        "isotime" => &context.clock.isotime,
        "isodate" => &context.clock.isodate,
        "newline" => "\n",
        "space" => " ",
        "noop" | "trim" => "",
        _ => return None,
    };
    Some(value.to_owned())
}

fn variable_macro(inner: &str, context: &MacroContext<'_>) -> Option<String> {
    let cell = context.variables?;
    let lower = inner.to_ascii_lowercase();
    let specs = [
        ("getglobalvarkey::", VariableOp::GetKey, true),
        ("getglobalvarkey:", VariableOp::GetKey, true),
        ("setglobalvarkey::", VariableOp::SetKey, true),
        ("setglobalvarkey:", VariableOp::SetKey, true),
        ("getglobalvar::", VariableOp::Get, true),
        ("getglobalvar:", VariableOp::Get, true),
        ("setglobalvar::", VariableOp::Set, true),
        ("setglobalvar:", VariableOp::Set, true),
        ("addglobalvar::", VariableOp::Add, true),
        ("addglobalvar:", VariableOp::Add, true),
        ("incglobalvar::", VariableOp::Inc, true),
        ("incglobalvar:", VariableOp::Inc, true),
        ("decglobalvar::", VariableOp::Dec, true),
        ("decglobalvar:", VariableOp::Dec, true),
        ("deleteglobalvar::", VariableOp::Delete, true),
        ("deleteglobalvar:", VariableOp::Delete, true),
        ("delglobalvar::", VariableOp::Delete, true),
        ("delglobalvar:", VariableOp::Delete, true),
        ("hasglobalvar::", VariableOp::Has, true),
        ("hasglobalvar:", VariableOp::Has, true),
        ("getvarkey::", VariableOp::GetKey, false),
        ("getvarkey:", VariableOp::GetKey, false),
        ("setvarkey::", VariableOp::SetKey, false),
        ("setvarkey:", VariableOp::SetKey, false),
        ("getvar::", VariableOp::Get, false),
        ("getvar:", VariableOp::Get, false),
        ("setvar::", VariableOp::Set, false),
        ("setvar:", VariableOp::Set, false),
        ("addvar::", VariableOp::Add, false),
        ("addvar:", VariableOp::Add, false),
        ("incvar::", VariableOp::Inc, false),
        ("incvar:", VariableOp::Inc, false),
        ("decvar::", VariableOp::Dec, false),
        ("decvar:", VariableOp::Dec, false),
        ("deletevar::", VariableOp::Delete, false),
        ("deletevar:", VariableOp::Delete, false),
        ("hasvar::", VariableOp::Has, false),
        ("hasvar:", VariableOp::Has, false),
    ];
    let (op, global, rest) = specs.iter().find_map(|(prefix, op, global)| {
        lower
            .strip_prefix(prefix)
            .map(|_| (*op, *global, &inner[prefix.len()..]))
    })?;

    match op {
        VariableOp::Get => {
            let name = rest.trim();
            if name.is_empty() {
                return Some(String::new());
            }
            Some(
                cell.borrow()
                    .map(global)
                    .get(name)
                    .map(variable_text)
                    .unwrap_or_default(),
            )
        }
        VariableOp::Set => {
            let (name, value) = split_var_pair(rest);
            let name = name.trim();
            if name.is_empty() {
                return Some(String::new());
            }
            let parsed = parse_variable_value(value);
            let text = variable_text(&parsed);
            if context.write_variables {
                cell.borrow_mut()
                    .map_mut(global)
                    .insert(name.to_owned(), parsed);
            }
            Some(text)
        }
        VariableOp::Add => {
            let (name, value) = split_var_pair(rest);
            let name = name.trim();
            if name.is_empty() {
                return Some(String::new());
            }
            let current = cell
                .borrow()
                .map(global)
                .get(name)
                .cloned()
                .unwrap_or(Value::Null);
            let next = add_value(&current, value);
            let text = variable_text(&next);
            if context.write_variables {
                cell.borrow_mut()
                    .map_mut(global)
                    .insert(name.to_owned(), next);
            }
            Some(text)
        }
        VariableOp::Inc | VariableOp::Dec => {
            let name = rest.trim();
            if name.is_empty() {
                return Some(String::new());
            }
            let delta = if matches!(op, VariableOp::Inc) { 1 } else { -1 };
            let current = cell
                .borrow()
                .map(global)
                .get(name)
                .cloned()
                .unwrap_or(Value::Null);
            let next = add_value(&current, &delta.to_string());
            let text = variable_text(&next);
            if context.write_variables {
                cell.borrow_mut()
                    .map_mut(global)
                    .insert(name.to_owned(), next);
            }
            Some(text)
        }
        VariableOp::GetKey => {
            let (name, key) = split_var_pair(rest);
            let (name, key) = (name.trim(), key.trim());
            Some(json_key(cell.borrow().map(global).get(name), key).unwrap_or_default())
        }
        VariableOp::SetKey => {
            let (name, key, value) = split_var_triple(rest);
            let (name, key) = (name.trim(), key.trim());
            if name.is_empty() || key.is_empty() {
                return Some(String::new());
            }
            if context.write_variables {
                let current = cell
                    .borrow()
                    .map(global)
                    .get(name)
                    .cloned()
                    .unwrap_or(Value::Null);
                let next = set_json_key(current, key, value);
                cell.borrow_mut()
                    .map_mut(global)
                    .insert(name.to_owned(), next);
            }
            Some(value.to_owned())
        }
        VariableOp::Delete => {
            let name = rest.trim();
            if context.write_variables && !name.is_empty() {
                cell.borrow_mut().map_mut(global).remove(name);
            }
            Some(String::new())
        }
        VariableOp::Has => {
            let name = rest.trim();
            let found = !name.is_empty() && cell.borrow().map(global).contains_key(name);
            Some(found.to_string())
        }
    }
}

#[derive(Debug, Clone, Copy)]
enum VariableOp {
    Get,
    Set,
    Add,
    Inc,
    Dec,
    GetKey,
    SetKey,
    Delete,
    Has,
}

fn split_var_pair(rest: &str) -> (&str, &str) {
    rest.split_once("::")
        .or_else(|| rest.split_once(':'))
        .unwrap_or((rest, ""))
}

fn split_var_triple(rest: &str) -> (&str, &str, &str) {
    let separator = if rest.matches("::").count() >= 2 {
        "::"
    } else {
        ":"
    };
    let mut parts = rest.splitn(3, separator);
    (
        parts.next().unwrap_or(""),
        parts.next().unwrap_or(""),
        parts.next().unwrap_or(""),
    )
}

fn add_value(current: &Value, value: &str) -> Value {
    if let Value::Array(items) = current {
        let mut items = items.clone();
        items.push(Value::String(value.to_owned()));
        return Value::Array(items);
    }
    let text = variable_text(current);
    let current_number = text.trim().parse::<f64>().ok();
    let increment = value.trim().parse::<f64>().ok();
    let Some((base, delta)) = current_number.zip(increment) else {
        return Value::String(format!("{text}{value}"));
    };
    let sum = base + delta;
    if sum.fract() == 0.0 && sum >= i64::MIN as f64 && sum <= i64::MAX as f64 {
        Value::from(sum as i64)
    } else {
        serde_json::Number::from_f64(sum).map_or(Value::Null, Value::Number)
    }
}

fn json_key(value: Option<&Value>, key: &str) -> Option<String> {
    let item = match value? {
        Value::Array(items) => key.parse::<usize>().ok().and_then(|index| items.get(index)),
        Value::Object(object) => object.get(key),
        _ => None,
    }?;
    Some(variable_text(item))
}

fn set_json_key(current: Value, key: &str, value: &str) -> Value {
    let mut root = match current {
        Value::Array(items) => Value::Array(items),
        Value::Object(object) => Value::Object(object),
        _ => {
            if let Ok(index) = key.parse::<usize>() {
                let mut items = Vec::new();
                items.resize(index + 1, Value::Null);
                Value::Array(items)
            } else {
                Value::Object(serde_json::Map::new())
            }
        }
    };
    let parsed = parse_variable_value(value);
    match &mut root {
        Value::Array(items) => {
            if let Ok(index) = key.parse::<usize>() {
                if items.len() <= index {
                    items.resize(index + 1, Value::Null);
                }
                items[index] = parsed;
            }
        }
        Value::Object(object) => {
            object.insert(key.to_owned(), parsed);
        }
        _ => {}
    }
    root
}

fn parse_variable_value(value: &str) -> Value {
    serde_json::from_str::<Value>(value)
        .ok()
        .filter(|value| !value.is_null())
        .unwrap_or_else(|| Value::String(value.to_owned()))
}

fn variable_text(value: &Value) -> String {
    match value {
        Value::Null => String::new(),
        Value::String(text) => text.clone(),
        Value::Bool(flag) => flag.to_string(),
        Value::Number(number) => number.to_string(),
        other => other.to_string(),
    }
}

fn pick_variant(rest: &str, seed: u64, index: u64) -> String {
    // ST 的 `{{random::a::b}}` 与 `{{random:a,b}}` 都存在：先按 `::` 切，
    // 只有一个候选时再按逗号切。
    let mut variants: Vec<&str> = rest
        .split("::")
        .map(str::trim)
        .filter(|item| !item.is_empty())
        .collect();
    if variants.len() <= 1 {
        variants = rest
            .split(',')
            .map(str::trim)
            .filter(|item| !item.is_empty())
            .collect();
    }
    if variants.is_empty() {
        return String::new();
    }
    let value = mix64(seed ^ index.wrapping_mul(0x9E37_79B9_7F4A_7C15));
    let picked = usize::try_from(value % variants.len() as u64).unwrap_or(0);
    variants[picked].to_owned()
}

/// `{{roll::2d6}}`：每颗骰子按 seed + token 下标确定，同一轮重生成不抖。
///
/// 支持 `NdM` / `NwM` / 裸面数；没有加减修正，与 Troupe 的 `macro_roll` 一致。
fn roll_value(spec: &str, seed: u64, index: u64) -> String {
    let spec = spec.trim();
    if spec.is_empty() {
        return String::new();
    }
    let (count, sides) = if let Some((count, sides)) = spec.split_once('d') {
        (
            count.trim().parse::<u64>().unwrap_or(1).clamp(1, 100),
            sides.trim().parse::<u64>().unwrap_or(6).clamp(1, 1_000),
        )
    } else if let Some((count, sides)) = spec.split_once('w') {
        (
            count.trim().parse::<u64>().unwrap_or(1).clamp(1, 100),
            sides.trim().parse::<u64>().unwrap_or(6).clamp(1, 1_000),
        )
    } else {
        (1, spec.parse::<u64>().unwrap_or(6).clamp(1, 1_000))
    };
    let base = seed ^ index.wrapping_mul(0x9E37_79B9_7F4A_7C15);
    let mut total = 0_u64;
    let mut values = Vec::with_capacity(usize::try_from(count).unwrap_or(1));
    for die in 0..count {
        let value = mix64(base ^ die.wrapping_mul(0xD1B5_4A32_D192_ED03)) % sides + 1;
        total = total.saturating_add(value);
        values.push(value.to_string());
    }
    if count == 1 {
        total.to_string()
    } else {
        format!("{total} ({})", values.join(" + "))
    }
}

fn mix64(mut value: u64) -> u64 {
    value ^= value >> 30;
    value = value.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    value ^= value >> 27;
    value = value.wrapping_mul(0x94D0_49BB_1331_11EB);
    value ^ (value >> 31)
}

fn truthy(value: &str) -> bool {
    let value = value.trim();
    if let Some(rest) = value.strip_prefix('!') {
        return !truthy(rest);
    }
    if value.starts_with("{{") && value.ends_with("}}") {
        let inner = value[2..value.len() - 2].trim();
        return !inner.is_empty();
    }
    !matches!(
        value.to_ascii_lowercase().as_str(),
        "" | "0" | "false" | "off" | "no" | "null" | "none"
    )
}

/// Howard Hinnant 的 `civil_from_days`：把 1970-01-01 起的天数换成公历。
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let year = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = mp + if mp < 10 { 3 } else { -9 };
    (
        year + if month <= 2 { 1 } else { 0 },
        u32::try_from(month).unwrap_or(1),
        u32::try_from(day).unwrap_or(1),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn clock() -> MacroClock {
        MacroClock {
            time: "14:03".to_owned(),
            date: "2026-11-29".to_owned(),
            weekday: "Sunday".to_owned(),
            isotime: "14:03:09".to_owned(),
            isodate: "2026-11-29".to_owned(),
        }
    }

    fn context<'a>(clock: &'a MacroClock) -> MacroContext<'a> {
        MacroContext {
            char_name: "阿尔",
            user_name: "旅人",
            description: "守夜人",
            personality: "寡言",
            scenario: "雨夜",
            persona: "来自北方的商人",
            mes_examples: "示例",
            first_mes: "……又是你。",
            clock,
            variables: None,
            write_variables: false,
        }
    }

    #[test]
    fn expands_basic_macros_and_aliases() {
        let clock = clock();
        let context = context(&clock);
        assert_eq!(
            expand("{{char}} / <BOT> / {{user}} / <USER>", &context, 0),
            "阿尔 / 阿尔 / 旅人 / 旅人"
        );
        assert_eq!(
            expand(
                "{{description}}，{{personality}}，{{scenario}}",
                &context,
                0
            ),
            "守夜人，寡言，雨夜"
        );
        assert_eq!(
            expand("{{time}} {{date}} {{weekday}}", &context, 0),
            "14:03 2026-11-29 Sunday"
        );
    }

    #[test]
    fn unknown_macros_stay_visible() {
        let clock = clock();
        let context = context(&clock);
        assert_eq!(
            expand("{{unknown_macro}}", &context, 0),
            "{{unknown_macro}}"
        );
    }

    #[test]
    fn resolves_if_tokens_and_nested_tokens() {
        let clock = clock();
        let context = context(&clock);
        assert_eq!(
            expand("{{if::{{char}}::有名字::没名字}}", &context, 0),
            "有名字"
        );
        assert_eq!(expand("{{if::::真::假}}", &context, 0), "假");
        assert_eq!(expand("{{if::!0::真::假}}", &context, 0), "真");
        assert_eq!(
            expand("前{{if::1::中{{if::1::内::错}}::错}}后", &context, 0),
            "前中内后"
        );
    }

    #[test]
    fn random_and_pick_are_deterministic_per_seed() {
        let clock = clock();
        let context = context(&clock);
        let first = expand("{{random::甲,乙,丙}}", &context, 7);
        let second = expand("{{random::甲,乙,丙}}", &context, 7);
        assert_eq!(first, second);
        assert!(["甲", "乙", "丙"].contains(&first.as_str()));
        let picked = expand("{{pick::甲::乙}}", &context, 7);
        assert!(["甲", "乙"].contains(&picked.as_str()));
    }

    #[test]
    fn roll_is_deterministic_and_bounded() {
        let clock = clock();
        let context = context(&clock);
        let first = expand("{{roll::2d6}}", &context, 7);
        let second = expand("{{roll::2d6}}", &context, 7);
        assert_eq!(first, second);
        let body = first
            .split_once(' ')
            .map(|(total, _)| total)
            .unwrap_or(&first);
        let total: u32 = body.parse().expect("掷骰结果应是数字");
        assert!((2..=12).contains(&total), "2d6 合计越界：{first}");
        assert!(first.contains(" + "), "多颗骰子应展示明细：{first}");
        let single: u32 = expand("{{roll:6}}", &context, 7)
            .parse()
            .expect("单骰结果应是数字");
        assert!((1..=6).contains(&single));
        assert_eq!(expand("{{roll::}}", &context, 7), "");
    }

    #[test]
    fn strips_comments() {
        let clock = clock();
        let context = context(&clock);
        assert_eq!(expand("甲{{// 这是注释}}乙", &context, 0), "甲乙");
    }

    #[test]
    fn clock_uses_explicit_offset() {
        // 2024-01-01T00:00:00Z = 1_704_067_200_000
        let utc = MacroClock::from_unix_millis(1_704_067_200_000, 0);
        assert_eq!(utc.date, "2024-01-01");
        assert_eq!(utc.time, "00:00");
        assert_eq!(utc.weekday, "Monday");
        let east8 = MacroClock::from_unix_millis(1_704_067_200_000, 480);
        assert_eq!(east8.date, "2024-01-01");
        assert_eq!(east8.time, "08:00");
    }

    #[test]
    fn variable_macros_read_write_delete_and_require_a_store() {
        let clock = clock();
        let store = RefCell::new(VariableStore::default());
        let mut ctx = context(&clock);
        ctx.variables = Some(&store);
        ctx.write_variables = true;
        assert_eq!(
            expand(
                "{{setvar::mood::紧张}}/{{getvar::mood}}/{{hasvar::mood}}/{{deletevar::mood}}/{{hasvar::mood}}",
                &ctx,
                0,
            ),
            "紧张/紧张/true//false"
        );
        assert!(!store.borrow().chat.contains_key("mood"));
        assert_eq!(
            expand(
                "{{setglobalvar::weather::snow}}/{{getglobalvar::weather}}",
                &ctx,
                0,
            ),
            "snow/snow"
        );
        assert_eq!(store.borrow().global["weather"], serde_json::json!("snow"));

        assert_eq!(expand("{{setvar::mood::紧张}}", &ctx, 0), "紧张");
        assert_eq!(store.borrow().chat["mood"], serde_json::json!("紧张"));

        // 预算探测用只读上下文：能读，不写。
        let read_only = ctx.read_only();
        assert_eq!(
            expand("{{setvar::mood::平静}}{{getvar::mood}}", &read_only, 0),
            "平静紧张"
        );
        assert_eq!(store.borrow().chat["mood"], serde_json::json!("紧张"));

        let no_store = context(&clock);
        assert_eq!(expand("{{getvar::mood}}", &no_store, 0), "{{getvar::mood}}");
        assert_eq!(
            expand("{{addvar::mood::1}}", &no_store, 0),
            "{{addvar::mood::1}}"
        );
    }

    #[test]
    fn variable_add_increment_and_key_macros() {
        let clock = clock();
        let store = RefCell::new(VariableStore::default());
        let mut ctx = context(&clock);
        ctx.variables = Some(&store);
        ctx.write_variables = true;

        assert_eq!(
            expand(
                "{{addvar::count::2}}/{{incvar::count}}/{{decvar::count}}/{{getvar::count}}",
                &ctx,
                0
            ),
            "2/3/2/2"
        );
        assert_eq!(store.borrow().chat["count"], serde_json::json!(2));

        assert_eq!(
            expand(
                "{{setvar::bag::[]}}|{{addvar::bag::苹果}}|{{getvar::bag}}",
                &ctx,
                0
            ),
            "[]|[\"苹果\"]|[\"苹果\"]"
        );
        assert_eq!(
            expand(
                "{{setvar::obj::stub}}|{{setvarkey::obj::hp::7}}|{{getvarkey::obj::hp}}",
                &ctx,
                0
            ),
            "stub|7|7"
        );
        assert_eq!(
            expand(
                "{{setvarkey::list::2::x}}|{{getvarkey::list::2}}|{{getvarkey::list::0}}",
                &ctx,
                0
            ),
            "x|x|"
        );
        assert_eq!(
            expand(
                "{{addglobalvar::score::5}}/{{incglobalvar::score}}/{{decglobalvar::score}}",
                &ctx,
                0
            ),
            "5/6/5"
        );
        assert_eq!(
            expand(
                "{{setglobalvarkey::player::name::甲}}/{{getglobalvarkey::player::name}}",
                &ctx,
                0
            ),
            "甲/甲"
        );

        // 预算探测：能算出新值，但不改 store。
        let read_only = ctx.read_only();
        assert_eq!(
            expand("{{addvar::count::10}}/{{incvar::count}}", &read_only, 0),
            "12/3"
        );
        assert_eq!(store.borrow().chat["count"], serde_json::json!(2));
        assert_eq!(expand("{{setvarkey::obj::hp::99}}", &read_only, 0), "99");
        assert_eq!(store.borrow().chat["obj"], serde_json::json!({"hp": 7}));
    }
}
