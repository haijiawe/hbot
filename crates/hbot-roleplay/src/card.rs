//! 角色卡：从 JSON 或 PNG 读取角色卡字段（兼容 `chara_card_v2` / `chara_card_v3` 形状）。
//!
//! 支持三种形状：v2/v3（`{"spec":…,"data":{…}}`）、v1 平铺、以及 PyGS 一类
//! `char_name`/`char_persona` 旧字段。PNG 读 `tEXt` 与未压缩的 `iTXt` 块里的
//! `chara` / `ccv3` 关键字；`zTXt`（压缩）不解，直接跳过。
//!
//! 只收字段，不做二次创作：卡片没写的字段就是空串，编译器不会替用户补设定。

use base64::Engine;
use serde_json::Value;

use crate::world::{DepthRole, WorldEntry, parse_entries};

/// 卡片自带的深度提示（ST 的 `extensions.depth_prompt`）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DepthPrompt {
    /// 提示正文。
    pub prompt: String,
    /// 插到倒数第几条消息之前（`0` = 最后一条之后）。
    pub depth: usize,
    /// 消息角色。
    pub role: DepthRole,
}

/// 卡片自带的正则改写（ST `extensions.regex_scripts`）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CharacterRegexScript {
    /// 脚本名，只用于排错。
    pub name: String,
    /// `/pattern/flags` 或裸 pattern。
    pub find: String,
    /// 替换串；支持 `$1` / `${name}`。
    pub replace: String,
    /// 作用位置：`1` = 用户输入，`2` = AI 输出；空表示两端都跑。
    pub placement: Vec<i64>,
    /// 是否启用。
    pub enabled: bool,
}

/// 一张角色卡。
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CharacterCard {
    /// 角色名。
    pub name: String,
    /// 角色描述（外貌、身份、背景）。
    pub description: String,
    /// 性格摘要。
    pub personality: String,
    /// 场景。
    pub scenario: String,
    /// 开场白。
    pub first_mes: String,
    /// 示例对话原文（`<START>` 分隔）。
    pub mes_example: String,
    /// 卡片自带的 system prompt（主指令覆盖）。
    pub system_prompt: String,
    /// 历史之后的追加指令。
    pub post_history_instructions: String,
    /// 卡片自带的深度提示；`None` 表示卡片没写。
    pub depth_prompt: Option<DepthPrompt>,
    /// 作者备注（当前只做展示，不进提示词）。
    pub creator_notes: String,
    /// 备选开场白。
    pub alternate_greetings: Vec<String>,
    /// 标签。
    pub tags: Vec<String>,
    /// 卡内嵌世界书。
    pub book: Vec<WorldEntry>,
    /// 卡内正则改写。
    pub regex_scripts: Vec<CharacterRegexScript>,
}

/// 角色卡读取失败。
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum CardError {
    /// JSON 不合法，或顶层不是对象。
    #[error("角色卡 JSON 无法解析：{0}")]
    Json(String),
    /// PNG 结构不合法，或没有可用的 `chara`/`ccv3` 块。
    #[error("角色卡 PNG 无法解析：{0}")]
    Png(String),
    /// 关键字段全空。
    #[error("角色卡是空的：至少要有 name / description / first_mes 之一")]
    Empty,
}

impl CharacterCard {
    /// 卡片是否有可用的角色内容。
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.name.trim().is_empty()
            && self.description.trim().is_empty()
            && self.first_mes.trim().is_empty()
            && self.mes_example.trim().is_empty()
    }

    /// 展示名；卡没写名字时回落到"角色"。
    #[must_use]
    pub fn display_name(&self) -> &str {
        let name = self.name.trim();
        if name.is_empty() { "角色" } else { name }
    }
}

/// 按文件头判断：PNG 走 PNG 解析，其余按 JSON。
pub fn parse_card(bytes: &[u8]) -> Result<CharacterCard, CardError> {
    if is_png(bytes) {
        parse_png(bytes)
    } else {
        parse_json(bytes)
    }
}

/// PNG 签名（8 字节）。
pub const PNG_SIGNATURE: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];

/// 是否是 PNG（只看文件头）。
#[must_use]
pub fn is_png(bytes: &[u8]) -> bool {
    bytes.starts_with(&PNG_SIGNATURE)
}

/// 读取角色卡的原始 JSON（JSON 卡直接解析，PNG 卡解 `chara`/`ccv3` 块）。
///
/// 与 [`parse_card`] 的区别：不把 `character_book` 收窄成 [`WorldEntry`]，保留
/// 卡片作者写的未知字段。导出内嵌世界书时应走这里，否则重新序列化会丢字段。
pub fn read_card_value(bytes: &[u8]) -> Result<Value, CardError> {
    if is_png(bytes) {
        parse_png_value(bytes)
    } else {
        parse_json_value(bytes)
    }
}

/// 解析 JSON 卡并保留完整对象。
pub fn parse_json_value(bytes: &[u8]) -> Result<Value, CardError> {
    let root: Value =
        serde_json::from_slice(bytes).map_err(|error| CardError::Json(error.to_string()))?;
    if !root.is_object() {
        return Err(CardError::Json("顶层不是一个对象".to_owned()));
    }
    Ok(root)
}

/// 解析 JSON 卡。
pub fn parse_json(bytes: &[u8]) -> Result<CharacterCard, CardError> {
    let root = parse_json_value(bytes)?;
    // v2/v3 把字段放在 `data` 里；v1 平铺。`data` 存在但不是对象时按平铺处理。
    let data = root
        .get("data")
        .filter(|value| value.is_object())
        .unwrap_or(&root);
    let depth_prompt = data
        .get("extensions")
        .and_then(|extensions| extensions.get("depth_prompt"))
        .or_else(|| data.get("depth_prompt"))
        .and_then(depth_prompt_of);

    let card = CharacterCard {
        name: first_text(data, &["name", "char_name"]),
        description: first_text(data, &["description", "char_persona"]),
        personality: first_text(data, &["personality"]),
        scenario: first_text(data, &["scenario", "world_scenario"]),
        first_mes: first_text(data, &["first_mes", "char_greeting", "first_message"]),
        mes_example: first_text(data, &["mes_example", "example_dialogue"]),
        system_prompt: first_text(data, &["system_prompt", "system"]),
        post_history_instructions: first_text(data, &["post_history_instructions"]),
        depth_prompt,
        creator_notes: first_text(data, &["creator_notes", "creatorcomment"]),
        alternate_greetings: text_list(data.get("alternate_greetings")),
        tags: text_list(data.get("tags")),
        book: data
            .get("character_book")
            .or_else(|| root.get("character_book"))
            .map(parse_entries)
            .unwrap_or_default(),
        regex_scripts: parse_regex_scripts(data),
    };
    if card.is_empty() {
        return Err(CardError::Empty);
    }
    Ok(card)
}

/// 解析 PNG 卡：优先 `ccv3`，再 `chara`。
pub fn parse_png(bytes: &[u8]) -> Result<CharacterCard, CardError> {
    let candidates = png_card_candidates(bytes)?;
    let mut last_error = None;
    for (_, payload) in candidates {
        match decode_card_payload(&payload) {
            Ok(card) => return Ok(card),
            Err(error) => last_error = Some(error),
        }
    }
    Err(last_error.unwrap_or_else(|| CardError::Png("卡片数据无法解析".to_owned())))
}

/// 读取 PNG 卡里的原始 JSON；`ccv3` / `chara` 的选择规则与 [`parse_png`] 相同。
pub fn parse_png_value(bytes: &[u8]) -> Result<Value, CardError> {
    let candidates = png_card_candidates(bytes)?;
    let mut last_error = None;
    for (_, payload) in candidates {
        match decode_payload_value(&payload) {
            Ok(value) => return Ok(value),
            Err(error) => last_error = Some(error),
        }
    }
    Err(last_error.unwrap_or_else(|| CardError::Png("卡片数据无法解析".to_owned())))
}

/// 按 PNG 块顺序收集 `tEXt` / `iTXt` 候选，`ccv3` 排在 `chara` 前面。
fn png_card_candidates(bytes: &[u8]) -> Result<Vec<(String, String)>, CardError> {
    if !is_png(bytes) {
        return Err(CardError::Png("文件头不是 PNG".to_owned()));
    }
    let mut candidates: Vec<(String, String)> = Vec::new();
    let mut offset = PNG_SIGNATURE.len();
    while offset + 8 <= bytes.len() {
        let length = u32::from_be_bytes([
            bytes[offset],
            bytes[offset + 1],
            bytes[offset + 2],
            bytes[offset + 3],
        ]) as usize;
        let kind = &bytes[offset + 4..offset + 8];
        let start = offset + 8;
        let Some(end) = start
            .checked_add(length)
            .filter(|end| end + 4 <= bytes.len())
        else {
            return Err(CardError::Png(format!(
                "块 `{}` 超出文件长度",
                String::from_utf8_lossy(kind)
            )));
        };
        let payload = &bytes[start..end];
        match kind {
            b"tEXt" => {
                if let Some((keyword, value)) = split_text_chunk(payload) {
                    candidates.push((keyword, value));
                }
            }
            b"iTXt" => {
                if let Some((keyword, value)) = split_itxt_chunk(payload) {
                    candidates.push((keyword, value));
                }
            }
            _ => {}
        }
        if kind == b"IEND" {
            break;
        }
        offset = end + 4;
    }
    if candidates.is_empty() {
        return Err(CardError::Png(
            "没有找到 tEXt/iTXt 里的 `chara` 或 `ccv3` 块".to_owned(),
        ));
    }
    // `ccv3` 优先；同一种关键字取第一个能解析的。
    candidates.sort_by_key(|(keyword, _)| if keyword == "ccv3" { 0 } else { 1 });
    Ok(candidates)
}

/// `tEXt`：`keyword\0text`（Latin-1；JSON 实际是 UTF-8 的 base64）。
fn split_text_chunk(payload: &[u8]) -> Option<(String, String)> {
    let split = payload.iter().position(|byte| *byte == 0)?;
    let keyword = String::from_utf8_lossy(&payload[..split]).to_string();
    let value = String::from_utf8_lossy(&payload[split + 1..]).to_string();
    Some((keyword, value))
}

/// `iTXt`：`keyword\0compression_flag(1) compression_method(1) language\0translated\0text`。
fn split_itxt_chunk(payload: &[u8]) -> Option<(String, String)> {
    let keyword_end = payload.iter().position(|byte| *byte == 0)?;
    let keyword = String::from_utf8_lossy(&payload[..keyword_end]).to_string();
    let rest = payload.get(keyword_end + 1..)?;
    let flag = *rest.first()?;
    if flag != 0 {
        // 压缩的 iTXt 需要 zlib；这里不引入解压依赖，直接跳过。
        return None;
    }
    let after_flag = rest.get(2..)?;
    let language_end = after_flag.iter().position(|byte| *byte == 0)?;
    let after_language = after_flag.get(language_end + 1..)?;
    let translated_end = after_language.iter().position(|byte| *byte == 0)?;
    let text = String::from_utf8_lossy(after_language.get(translated_end + 1..)?).to_string();
    Some((keyword, text))
}

/// 解 base64；个别卡直接把 JSON 塞进块里，也认。
fn decode_payload_bytes(payload: &str) -> Result<Vec<u8>, CardError> {
    let compact: String = payload.chars().filter(|c| !c.is_whitespace()).collect();
    let engine = base64::engine::general_purpose::STANDARD;
    if let Ok(bytes) = engine.decode(&compact) {
        return Ok(bytes);
    }
    if let Ok(bytes) = base64::engine::general_purpose::STANDARD_NO_PAD.decode(&compact) {
        return Ok(bytes);
    }
    Ok(payload.as_bytes().to_vec())
}

fn decode_card_payload(payload: &str) -> Result<CharacterCard, CardError> {
    parse_json(&decode_payload_bytes(payload)?)
}

fn decode_payload_value(payload: &str) -> Result<Value, CardError> {
    parse_json_value(&decode_payload_bytes(payload)?)
}

fn first_text(value: &Value, keys: &[&str]) -> String {
    keys.iter()
        .find_map(|key| value.get(*key).and_then(Value::as_str))
        .unwrap_or_default()
        .trim()
        .to_owned()
}

fn depth_prompt_of(value: &Value) -> Option<DepthPrompt> {
    let object = value.as_object()?;
    let prompt = ["prompt", "text", "content"]
        .iter()
        .find_map(|key| object.get(*key).and_then(Value::as_str))
        .unwrap_or_default()
        .trim()
        .to_owned();
    if prompt.is_empty() {
        return None;
    }
    let depth = integer(object.get("depth")).unwrap_or(4).clamp(0, 10_000) as usize;
    let role = match object.get("role") {
        Some(Value::String(text)) => match text.to_ascii_lowercase().as_str() {
            "user" => DepthRole::User,
            "assistant" => DepthRole::Assistant,
            _ => DepthRole::System,
        },
        value => match integer(value) {
            Some(1) => DepthRole::User,
            Some(2) => DepthRole::Assistant,
            _ => DepthRole::System,
        },
    };
    Some(DepthPrompt {
        prompt,
        depth,
        role,
    })
}

fn integer(value: Option<&Value>) -> Option<i64> {
    let value = value?;
    value
        .as_i64()
        .or_else(|| value.as_f64().map(|number| number as i64))
        .or_else(|| value.as_str().and_then(|text| text.trim().parse().ok()))
}

fn parse_regex_scripts(data: &Value) -> Vec<CharacterRegexScript> {
    data.get("extensions")
        .and_then(|extensions| extensions.get("regex_scripts"))
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(|item| {
                    let find = first_text(item, &["findRegex", "find"]);
                    if find.is_empty() {
                        return None;
                    }
                    let placement = item
                        .get("placement")
                        .and_then(Value::as_array)
                        .map(|values| values.iter().filter_map(placement_value).collect())
                        .unwrap_or_default();
                    let enabled =
                        item.get("enabled")
                            .and_then(Value::as_bool)
                            .unwrap_or_else(|| {
                                !item
                                    .get("disabled")
                                    .and_then(Value::as_bool)
                                    .unwrap_or(false)
                            });
                    Some(CharacterRegexScript {
                        name: first_text(item, &["scriptName", "name"]),
                        find,
                        replace: first_text(item, &["replaceString", "replace"]),
                        placement,
                        enabled,
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

fn placement_value(value: &Value) -> Option<i64> {
    integer(Some(value)).filter(|number| (1..=2).contains(number))
}

fn text_list(value: Option<&Value>) -> Vec<String> {
    value
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(Value::as_str)
                .map(str::trim)
                .filter(|item| !item.is_empty())
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use base64::Engine;

    use super::*;

    fn v2_card() -> Value {
        serde_json::json!({
            "spec": "chara_card_v2",
            "spec_version": "2.0",
            "data": {
                "name": " 阿尔 ",
                "description": "港口的守夜人",
                "personality": "寡言",
                "scenario": "雨夜",
                "first_mes": "……又是你。",
                "mes_example": "<START>\n{{user}}: 你好\n{{char}}: 嗯。",
                "system_prompt": "保持简短",
                "post_history_instructions": "不要替用户说话",
                "alternate_greetings": ["第二句开场"],
                "tags": ["奇幻"],
                "extensions": {
                    "depth_prompt": {"prompt": "作者注：保持短句。", "depth": 2, "role": "assistant"}
                },
                "character_book": {"entries": [{"keys": ["港口"], "content": "港口叫灰湾"}]}
            }
        })
    }

    #[test]
    fn parses_v2_card_with_book() {
        let bytes = serde_json::to_vec(&v2_card()).unwrap();
        let card = parse_json(&bytes).unwrap();
        assert_eq!(card.name, "阿尔");
        assert_eq!(card.description, "港口的守夜人");
        assert_eq!(card.alternate_greetings, vec!["第二句开场"]);
        assert_eq!(card.book.len(), 1);
        assert_eq!(card.book[0].content, "港口叫灰湾");
        let depth = card.depth_prompt.expect("深度提示应该解析出来");
        assert_eq!(depth.prompt, "作者注：保持短句。");
        assert_eq!(depth.depth, 2);
        assert_eq!(depth.role, DepthRole::Assistant);
    }

    #[test]
    fn parses_card_regex_scripts() {
        let card: Value = serde_json::json!({
            "name": "阿尔",
            "extensions": {
                "regex_scripts": [{
                    "scriptName": "去括号",
                    "findRegex": "/（[^）]*）/g",
                    "replaceString": "",
                    "placement": [2],
                    "disabled": false
                }]
            }
        });
        let parsed = parse_json(&serde_json::to_vec(&card).unwrap()).unwrap();
        assert_eq!(parsed.regex_scripts.len(), 1);
        let script = &parsed.regex_scripts[0];
        assert_eq!(script.name, "去括号");
        assert_eq!(script.find, "/（[^）]*）/g");
        assert!(script.replace.is_empty());
        assert_eq!(script.placement, vec![2]);
        assert!(script.enabled);
    }

    #[test]
    fn parses_flat_v1_card() {
        let bytes = r#"{"char_name":"旧卡","char_persona":"旧描述","char_greeting":"你好"}"#;
        let card = parse_json(bytes.as_bytes()).unwrap();
        assert_eq!(card.name, "旧卡");
        assert_eq!(card.description, "旧描述");
        assert_eq!(card.first_mes, "你好");
    }

    #[test]
    fn rejects_empty_card() {
        let error = parse_json(br#"{"spec":"chara_card_v2","data":{}}"#).unwrap_err();
        assert!(matches!(error, CardError::Empty));
    }

    #[test]
    fn reads_png_text_chunk() {
        let json = serde_json::to_vec(&v2_card()).unwrap();
        let encoded = base64::engine::general_purpose::STANDARD.encode(json);
        let png = png_with_chunk(b"tEXt", &text_payload("chara", &encoded));
        let card = parse_png(&png).unwrap();
        assert_eq!(card.name, "阿尔");
    }

    #[test]
    fn reads_png_raw_value_without_dropping_book_fields() {
        let mut raw = v2_card();
        raw["data"]["character_book"]["extensions"] = serde_json::json!({"custom": {"keep": true}});
        let encoded =
            base64::engine::general_purpose::STANDARD.encode(serde_json::to_vec(&raw).unwrap());
        let png = png_with_chunk(b"tEXt", &text_payload("chara", &encoded));
        let value = read_card_value(&png).unwrap();
        assert_eq!(
            value["data"]["character_book"]["extensions"]["custom"]["keep"],
            serde_json::json!(true)
        );
    }

    #[test]
    fn prefers_ccv3_over_chara() {
        let old = base64::engine::general_purpose::STANDARD
            .encode(serde_json::to_vec(&serde_json::json!({"name":"旧"})).unwrap());
        let new = base64::engine::general_purpose::STANDARD
            .encode(serde_json::to_vec(&v2_card()).unwrap());
        let png = png_with_chunks(&[
            (b"tEXt", text_payload("chara", &old)),
            (b"tEXt", text_payload("ccv3", &new)),
        ]);
        let card = parse_png(&png).unwrap();
        assert_eq!(card.name, "阿尔");
    }

    #[test]
    fn reports_missing_png_payload() {
        let png = png_with_chunk(b"IEND", &[]);
        let error = parse_png(&png).unwrap_err();
        assert!(matches!(error, CardError::Png(_)));
    }

    fn text_payload(keyword: &str, value: &str) -> Vec<u8> {
        let mut payload = keyword.as_bytes().to_vec();
        payload.push(0);
        payload.extend(value.as_bytes());
        payload
    }

    /// 拼一个只有块头、不做 CRC 校验的 PNG；解析器不校验 CRC。
    fn png_with_chunk(kind: &[u8; 4], payload: &[u8]) -> Vec<u8> {
        png_with_chunks(&[(kind, payload.to_vec())])
    }

    fn png_with_chunks(chunks: &[(&[u8; 4], Vec<u8>)]) -> Vec<u8> {
        let mut out = PNG_SIGNATURE.to_vec();
        for (kind, payload) in chunks {
            out.extend(u32::try_from(payload.len()).unwrap().to_be_bytes());
            out.extend(*kind);
            out.extend(payload);
            out.extend([0, 0, 0, 0]);
        }
        out.extend(0_u32.to_be_bytes());
        out.extend(b"IEND");
        out.extend([0, 0, 0, 0]);
        out
    }
}
