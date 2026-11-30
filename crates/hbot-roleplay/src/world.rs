//! 世界书：条目解析与关键词激活。
//!
//! 只实现 hbot 需要的子集：主键/次级键、`constant`、`selectiveLogic`、顺序、
//! 落点、深度、概率、大小写与整词匹配。递归扫描、`min_activations` 与
//! `sticky`/`cooldown`/`delay` 与 inclusion group 的组内竞争由
//! `prompt::budget_world` 组合本模块完成；更复杂的整组概率调度未实现，
//! 见 `docs/20-roleplay.md` 的边界一节。

use serde_json::Value;

/// 条目落点。
///
/// `AtDepth(n)` 表示插到对话历史倒数第 `n` 条之前（`0` = 最后一条之后），
/// 由 `bot_chat` 真正插入消息数组；`prefix` 拿不到消息边界，会把它并进 system。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Position {
    /// 角色描述之前。
    BeforeChar,
    /// 角色描述之后。
    AfterChar,
    /// 历史深度注入。
    AtDepth(usize),
    /// 示例对话之前（当前降级为 `AfterChar`）。
    ExampleTop,
    /// 示例对话之后（当前降级为 `AfterChar`）。
    ExampleBottom,
}

/// 深度注入消息的角色。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DepthRole {
    /// system 消息。
    #[default]
    System,
    /// user 消息。
    User,
    /// assistant 消息。
    Assistant,
}

/// 一条世界书条目。
#[derive(Debug, Clone, PartialEq)]
pub struct WorldEntry {
    /// 主键：命中任意一个即可参与激活（`constant` 条目忽略它）。
    pub keys: Vec<String>,
    /// 次级键：非空时按 [`Self::selective_logic`] 再判一次。
    pub secondary_keys: Vec<String>,
    /// 正文。
    pub content: String,
    /// 是否启用。
    pub enabled: bool,
    /// 常驻：不看主键。
    pub constant: bool,
    /// 0 = AND_ANY（默认）、1 = AND_ALL、2 = NOT_ANY、3 = NOT_ALL。
    pub selective_logic: i64,
    /// 越大越靠前，也越先占世界书预算。
    pub insertion_order: i64,
    /// 落点。
    pub position: Position,
    /// 深度注入的深度（`AtDepth` 用；其它落点只记统计）。
    pub depth: usize,
    /// 条目自己的扫描深度（最近多少条消息）；`None` 用全局默认。
    pub scan_depth: Option<usize>,
    /// 激活后继续常驻多少轮；0 = 不常驻。
    pub sticky: usize,
    /// 激活后冷却多少轮；0 = 不冷却。
    pub cooldown: usize,
    /// 聊到第几条消息后才允许激活；0 = 立即允许。
    pub delay: usize,
    /// 深度注入的消息角色。
    pub role: DepthRole,
    /// 触发概率 0–100。
    pub probability: u8,
    /// 主键是否区分大小写。
    pub case_sensitive: bool,
    /// 主键是否要求整词匹配（只对 ASCII 键生效）。
    pub match_whole_words: bool,
    /// 主键/次键是否按正则解释。
    pub use_regex: bool,
    /// 备注 / 名称，用于统计与排错。
    pub comment: String,
    /// inclusion group 原样保留；同组条目按 `group_weight` 选一条。
    pub group: String,
    /// 同组竞争时的权重；越大越优先，默认 100。
    pub group_weight: f32,
}

impl WorldEntry {
    /// 从一条 ST 形状的 JSON 解析；不是对象或正文为空时返回 `None`。
    #[must_use]
    pub fn from_value(value: &Value) -> Option<Self> {
        let object = value.as_object()?;
        let content = text(object.get("content")).unwrap_or_default();
        if content.trim().is_empty() {
            return None;
        }
        let extensions = object.get("extensions");
        let depth = integer(object.get("depth"))
            .or_else(|| extensions.and_then(|ext| integer(ext.get("depth"))))
            .unwrap_or(4)
            .clamp(0, 10_000) as usize;
        let position = position_of(object.get("position"), extensions, depth);
        let scan_depth = integer(object.get("scanDepth"))
            .or_else(|| integer(object.get("scan_depth")))
            .or_else(|| extensions.and_then(|ext| integer(ext.get("scanDepth"))))
            .map(|value| value.clamp(0, 10_000) as usize);
        let timing = |name: &str| {
            integer(object.get(name))
                .or_else(|| extensions.and_then(|ext| integer(ext.get(name))))
                .unwrap_or(0)
                .clamp(0, 10_000) as usize
        };
        let role = role_of(object.get("role"), extensions);
        let probability = integer(object.get("probability"))
            .unwrap_or(100)
            .clamp(0, 100) as u8;
        let selective_logic = integer(object.get("selectiveLogic"))
            .unwrap_or(0)
            .clamp(0, 3);
        Some(Self {
            keys: keys_of(object.get("keys")),
            secondary_keys: keys_of(
                object
                    .get("secondary_keys")
                    .or_else(|| object.get("keysecondary")),
            ),
            content,
            enabled: boolean(object.get("enabled")).unwrap_or(true),
            constant: boolean(object.get("constant")).unwrap_or(false),
            selective_logic,
            insertion_order: integer(object.get("insertion_order"))
                .or_else(|| integer(object.get("order")))
                .unwrap_or(100),
            position,
            depth,
            scan_depth,
            sticky: timing("sticky"),
            cooldown: timing("cooldown"),
            delay: timing("delay"),
            role,
            probability,
            case_sensitive: boolean(object.get("case_sensitive")).unwrap_or(false),
            match_whole_words: boolean(object.get("match_whole_words")).unwrap_or(false),
            use_regex: boolean(object.get("use_regex"))
                .or_else(|| boolean(object.get("useRegex")))
                .or_else(|| extensions.and_then(|ext| boolean(ext.get("use_regex"))))
                .unwrap_or(false),
            comment: text(object.get("comment"))
                .or_else(|| text(object.get("name")))
                .unwrap_or_default(),
            group: text(object.get("group")).unwrap_or_default(),
            group_weight: object
                .get("groupWeight")
                .or_else(|| object.get("group_weight"))
                .or_else(|| extensions.and_then(|ext| ext.get("groupWeight")))
                .and_then(Value::as_f64)
                .unwrap_or(100.0)
                .clamp(0.0, 100.0) as f32,
        })
    }
}

/// 解析一份世界书：数组，或 `{"entries":[…]}`；其它形状返回空表。
#[must_use]
pub fn parse_entries(value: &Value) -> Vec<WorldEntry> {
    parse_entries_indexed(value)
        .into_iter()
        .map(|(_, entry)| entry)
        .collect()
}

/// 与 [`parse_entries`] 相同，但保留条目在来源数组里的原始下标。
///
/// 编辑读模型需要这个下标：保存时按它定位原对象，才能保留未展示的未知字段；
/// `parse_entries` 的过滤会把空正文条目跳过，所以不能拿过滤后的顺序反推下标。
#[must_use]
pub fn parse_entries_indexed(value: &Value) -> Vec<(usize, WorldEntry)> {
    let array = if let Some(array) = value.as_array() {
        array
    } else if let Some(array) = value.get("entries").and_then(Value::as_array) {
        array
    } else {
        return Vec::new();
    };
    array
        .iter()
        .enumerate()
        .filter_map(|(index, value)| WorldEntry::from_value(value).map(|entry| (index, entry)))
        .collect()
}

/// 按扫描文本激活条目，返回按 `insertion_order` 降序排好的引用。
///
/// `seed` 只影响概率判定：同一个 seed、同一份条目、同一段文本得到同一结果，
/// 这样测试与"重生成同一轮"都不会抖。没有消息边界时忽略条目的 `scanDepth`。
#[must_use]
pub fn activate<'a>(entries: &'a [WorldEntry], scan_text: &str, seed: u64) -> Vec<&'a WorldEntry> {
    activate_scoped(entries, &[], scan_text, 0, 0, seed)
}

/// 按"历史消息 + 本轮输入"激活条目，支持每条自己的 `scanDepth`。
///
/// `scan_depth` 是最近多少条历史消息；`0` 表示只看本轮输入。`tail_chars` 对
/// 拼好的扫描文本再做一次字符上限（0 = 不截）。`default_depth` 用于没有写
/// `scanDepth` 的条目。
#[must_use]
pub fn activate_scoped<'a>(
    entries: &'a [WorldEntry],
    history: &[String],
    input: &str,
    default_depth: usize,
    tail_chars: usize,
    seed: u64,
) -> Vec<&'a WorldEntry> {
    let mut hits: Vec<(usize, &WorldEntry)> = Vec::new();
    for (index, entry) in entries.iter().enumerate() {
        if !entry.enabled || entry.content.trim().is_empty() {
            continue;
        }
        let depth = entry.scan_depth.unwrap_or(default_depth);
        let start = history.len().saturating_sub(depth);
        let mut scan = String::new();
        for text in &history[start..] {
            scan.push_str(text);
            scan.push('\n');
        }
        scan.push_str(input);
        let scan = tail(&scan, tail_chars);
        let lowered = scan.to_lowercase();
        if !entry.constant {
            if entry.keys.is_empty() {
                continue;
            }
            if !entry.keys.iter().any(|key| {
                key_hit(
                    &lowered,
                    scan,
                    key,
                    entry.case_sensitive,
                    entry.match_whole_words,
                    entry.use_regex,
                )
            }) {
                continue;
            }
        }
        if !entry.secondary_keys.is_empty() {
            let matched = entry
                .secondary_keys
                .iter()
                .filter(|key| {
                    key_hit(
                        &lowered,
                        scan,
                        key,
                        entry.case_sensitive,
                        entry.match_whole_words,
                        entry.use_regex,
                    )
                })
                .count();
            let ok = match entry.selective_logic {
                1 => matched == entry.secondary_keys.len(),
                2 => matched == 0,
                3 => matched < entry.secondary_keys.len(),
                _ => matched >= 1,
            };
            if !ok {
                continue;
            }
        }
        if entry.probability < 100 && !roll(seed, index, entry.probability) {
            continue;
        }
        hits.push((index, entry));
    }
    hits.sort_by(|(left_index, left), (right_index, right)| {
        right
            .insertion_order
            .cmp(&left.insertion_order)
            .then(left_index.cmp(right_index))
    });
    hits.into_iter().map(|(_, entry)| entry).collect()
}

/// 一个键是否命中；`whole` 只对纯 ASCII 键生效（中文没有词边界）。
///
/// `use_regex` 时键按 `/pattern/flags` 或裸正则解释；坏正则视为不命中。
fn key_hit(
    lowered: &str,
    original: &str,
    key: &str,
    case_sensitive: bool,
    whole: bool,
    use_regex: bool,
) -> bool {
    let key = key.trim();
    if key.is_empty() {
        return false;
    }
    if use_regex {
        return crate::regex::compile_key(key, case_sensitive)
            .is_some_and(|pattern| pattern.is_match(original));
    }
    let needle = if case_sensitive {
        key.to_owned()
    } else {
        key.to_lowercase()
    };
    let haystack = if case_sensitive { original } else { lowered };
    if !whole || !needle.is_ascii() {
        return haystack.contains(&needle);
    }
    haystack.match_indices(&needle).any(|(index, _)| {
        let before_ok = haystack[..index]
            .chars()
            .next_back()
            .is_none_or(|c| !c.is_alphanumeric() && c != '_');
        let after_ok = haystack[index + needle.len()..]
            .chars()
            .next()
            .is_none_or(|c| !c.is_alphanumeric() && c != '_');
        before_ok && after_ok
    })
}

/// 确定性概率：同一 seed + 条目下标得到同一结果。
fn roll(seed: u64, index: usize, probability: u8) -> bool {
    if probability >= 100 {
        return true;
    }
    if probability == 0 {
        return false;
    }
    let mut value = seed ^ (index as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    value ^= value >> 30;
    value = value.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    value ^= value >> 27;
    value = value.wrapping_mul(0x94D0_49BB_1331_11EB);
    value ^= value >> 31;
    (value % 100) < u64::from(probability)
}

fn position_of(position: Option<&Value>, extensions: Option<&Value>, depth: usize) -> Position {
    if let Some(text) = position.and_then(Value::as_str) {
        return match text {
            "before_char" => Position::BeforeChar,
            "after_char" => Position::AfterChar,
            _ => Position::AfterChar,
        };
    }
    let number =
        integer(position).or_else(|| extensions.and_then(|ext| integer(ext.get("position"))));
    match number {
        Some(0) => Position::BeforeChar,
        Some(4) => Position::AtDepth(depth),
        Some(5) => Position::ExampleTop,
        Some(6) => Position::ExampleBottom,
        Some(_) => Position::AfterChar,
        None => Position::BeforeChar,
    }
}

fn role_of(role: Option<&Value>, extensions: Option<&Value>) -> DepthRole {
    let value = role.or_else(|| extensions.and_then(|ext| ext.get("role")));
    if let Some(text) = value.and_then(Value::as_str) {
        return match text.to_ascii_lowercase().as_str() {
            "user" => DepthRole::User,
            "assistant" => DepthRole::Assistant,
            _ => DepthRole::System,
        };
    }
    match integer(value) {
        Some(1) => DepthRole::User,
        Some(2) => DepthRole::Assistant,
        _ => DepthRole::System,
    }
}

fn tail(text: &str, chars: usize) -> &str {
    if chars == 0 || text.chars().count() <= chars {
        return text;
    }
    let skip = text.chars().count() - chars;
    let index = text
        .char_indices()
        .nth(skip)
        .map(|(index, _)| index)
        .unwrap_or(0);
    &text[index..]
}

fn keys_of(value: Option<&Value>) -> Vec<String> {
    match value {
        Some(Value::Array(items)) => items
            .iter()
            .filter_map(Value::as_str)
            .map(str::trim)
            .filter(|item| !item.is_empty())
            .map(str::to_owned)
            .collect(),
        Some(Value::String(text)) => text
            .split(',')
            .map(str::trim)
            .filter(|item| !item.is_empty())
            .map(str::to_owned)
            .collect(),
        _ => Vec::new(),
    }
}

fn text(value: Option<&Value>) -> Option<String> {
    value.and_then(Value::as_str).map(str::to_owned)
}

fn boolean(value: Option<&Value>) -> Option<bool> {
    value.and_then(Value::as_bool)
}

fn integer(value: Option<&Value>) -> Option<i64> {
    let value = value?;
    value
        .as_i64()
        .or_else(|| value.as_f64().map(|number| number as i64))
        .or_else(|| value.as_str().and_then(|text| text.trim().parse().ok()))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn entry(value: serde_json::Value) -> WorldEntry {
        WorldEntry::from_value(&value).expect("条目应该可解析")
    }

    #[test]
    fn parses_string_and_array_keys() {
        let from_array = entry(json!({"keys": ["龙", "dragon"], "content": "龙会喷火"}));
        assert_eq!(from_array.keys, vec!["龙", "dragon"]);
        let from_string = entry(json!({"keys": "龙, dragon", "content": "x"}));
        assert_eq!(from_string.keys, vec!["龙", "dragon"]);
        assert!(!from_array.secondary_keys.iter().any(String::is_empty));
    }

    #[test]
    fn constant_entries_activate_without_keys() {
        let entries = vec![
            entry(json!({"constant": true, "content": "世界只有一片海"})),
            entry(json!({"keys": ["龙"], "content": "龙会喷火"})),
        ];
        let hits = activate(&entries, "今天天气不错", 1);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].content, "世界只有一片海");
    }

    #[test]
    fn secondary_keys_follow_selective_logic() {
        let and_any = entry(json!({
            "keys": ["龙"], "secondary_keys": ["火", "冰"], "content": "元素龙"
        }));
        assert_eq!(
            activate(std::slice::from_ref(&and_any), "龙 火", 1).len(),
            1
        );
        assert_eq!(
            activate(std::slice::from_ref(&and_any), "龙 水", 1).len(),
            0
        );

        let and_all = entry(json!({
            "keys": ["龙"], "secondary_keys": ["火", "冰"], "selectiveLogic": 1, "content": "双元素龙"
        }));
        assert_eq!(
            activate(std::slice::from_ref(&and_all), "龙 火 冰", 1).len(),
            1
        );
        assert_eq!(
            activate(std::slice::from_ref(&and_all), "龙 火", 1).len(),
            0
        );
    }

    #[test]
    fn insertion_order_decides_priority() {
        let entries = vec![
            entry(json!({"constant": true, "content": "低", "insertion_order": 1})),
            entry(json!({"constant": true, "content": "高", "insertion_order": 9})),
        ];
        let hits = activate(&entries, "", 0);
        assert_eq!(hits[0].content, "高");
    }

    #[test]
    fn probability_zero_never_fires_and_hundred_always_does() {
        let never = entry(json!({"constant": true, "content": "不会出现", "probability": 0}));
        let always = entry(json!({"constant": true, "content": "总是出现", "probability": 100}));
        for seed in 0..20 {
            assert!(activate(std::slice::from_ref(&never), "", seed).is_empty());
            assert_eq!(activate(std::slice::from_ref(&always), "", seed).len(), 1);
        }
    }

    #[test]
    fn disabled_and_empty_entries_are_skipped() {
        let mut entries = vec![entry(
            json!({"constant": true, "content": "关掉的", "enabled": false}),
        )];
        entries.extend(WorldEntry::from_value(
            &json!({"constant": true, "content": "   "}),
        ));
        assert!(activate(&entries, "", 1).is_empty());
    }

    #[test]
    fn regex_keys_match_and_bad_patterns_fail_closed() {
        let regex = entry(json!({
            "keys": ["/灰.湾/"],
            "use_regex": true,
            "content": "灰湾的旧称"
        }));
        assert_eq!(
            activate(std::slice::from_ref(&regex), "灰X湾下雨", 1).len(),
            1
        );
        assert_eq!(activate(std::slice::from_ref(&regex), "灰--湾", 1).len(), 0);

        let insensitive = entry(json!({
            "keys": ["/DRAGON/i"],
            "use_regex": true,
            "content": "龙"
        }));
        assert_eq!(
            activate(std::slice::from_ref(&insensitive), "dragon", 1).len(),
            1
        );

        let bad = entry(json!({
            "keys": ["("],
            "use_regex": true,
            "content": "坏正则"
        }));
        assert!(
            activate(std::slice::from_ref(&bad), "(", 1).is_empty(),
            "坏正则不能命中，也不能拖垮其它条目"
        );
    }

    #[test]
    fn parses_character_book_entries_from_object_shape() {
        let book = json!({"entries": [
            {"keys": ["雾港"], "content": "雾港在灰湾北边", "position": "after_char", "depth": 2},
            {"keys": ["王"], "content": "国王叫阿尔", "position": 4, "extensions": {"depth": 3, "role": 2, "use_regex": true}, "scanDepth": 6}
        ]});
        let entries = parse_entries(&book);
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].position, Position::AfterChar);
        assert_eq!(entries[1].position, Position::AtDepth(3));
        assert_eq!(entries[1].scan_depth, Some(6));
        assert_eq!(entries[1].role, DepthRole::Assistant);
        assert!(!entries[0].use_regex);
        assert!(entries[1].use_regex, "extensions.use_regex 也要认");
    }

    #[test]
    fn indexed_parse_keeps_source_positions_after_filtering() {
        let book = json!({"entries": [
            {"keys": ["空"], "content": "   "},
            {"keys": ["有"], "content": "有内容"},
            {"constant": true, "content": "常驻"}
        ]});
        let indexed = parse_entries_indexed(&book);
        assert_eq!(indexed.len(), 2);
        assert_eq!(indexed[0].0, 1);
        assert_eq!(indexed[0].1.content, "有内容");
        assert_eq!(indexed[1].0, 2);
        assert_eq!(indexed[1].1.content, "常驻");
        assert_eq!(
            parse_entries(&book),
            vec![indexed[0].1.clone(), indexed[1].1.clone()]
        );
    }

    #[test]
    fn entry_scan_depth_limits_which_history_is_scanned() {
        let old = entry(json!({
            "keys": ["旧事"], "content": "旧事", "scanDepth": 1
        }));
        let history = vec!["旧事".to_owned(), "新事".to_owned()];
        assert!(
            activate_scoped(std::slice::from_ref(&old), &history, "现在", 4, 0, 1).is_empty(),
            "scanDepth=1 只扫最后一条历史，旧事不应命中"
        );
        let deep = entry(json!({
            "keys": ["旧事"], "content": "旧事", "scanDepth": 2
        }));
        assert_eq!(
            activate_scoped(std::slice::from_ref(&deep), &history, "现在", 4, 0, 1).len(),
            1
        );
    }

    #[test]
    fn default_scan_depth_applies_when_entry_has_none() {
        let old = entry(json!({"keys": ["旧事"], "content": "旧事"}));
        let history = vec!["旧事".to_owned(), "新事".to_owned()];
        assert!(activate_scoped(std::slice::from_ref(&old), &history, "现在", 1, 0, 1).is_empty());
        assert_eq!(
            activate_scoped(std::slice::from_ref(&old), &history, "现在", 2, 0, 1).len(),
            1
        );
        assert!(activate_scoped(std::slice::from_ref(&old), &history, "现在", 0, 0, 1).is_empty());
    }

    #[test]
    fn zero_scan_depth_still_sees_the_current_input() {
        let now = entry(json!({
            "keys": ["现在"], "content": "现在", "scanDepth": 0
        }));
        let history = vec!["旧事".to_owned()];
        assert_eq!(
            activate_scoped(std::slice::from_ref(&now), &history, "现在", 4, 0, 1).len(),
            1
        );
    }

    #[test]
    fn whole_word_only_applies_to_ascii_keys() {
        let words = entry(json!({
            "keys": ["cat"], "content": "猫", "match_whole_words": true
        }));
        assert_eq!(
            activate(std::slice::from_ref(&words), "a cat sleeps", 1).len(),
            1
        );
        assert_eq!(
            activate(std::slice::from_ref(&words), "concatenate", 1).len(),
            0
        );
        let chinese = entry(json!({
            "keys": ["雪"], "content": "雪", "match_whole_words": true
        }));
        assert_eq!(
            activate(std::slice::from_ref(&chinese), "白雪皑皑", 1).len(),
            1
        );
    }
}
