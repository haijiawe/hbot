//! 角色卡自带的正则改写（ST `extensions.regex_scripts`）。
//!
//! 行为对齐 Troupe：`placement` 里 `1` = 用户输入，`2` = AI 输出，空数组表示两端
//! 都执行；`/pattern/flags` 支持 `i` / `m` / `s`，也接受裸 pattern；坏正则和
//! 禁用脚本都跳过，不影响整轮生成。替换串沿用 Rust `regex` 的 `$1` / `${name}`。

use regex::Regex;

use crate::card::{CharacterCard, CharacterRegexScript};

/// 正则规则作用的位置。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RegexTarget {
    /// 用户输入。
    UserInput,
    /// 模型回复。
    Assistant,
    /// 两端都跑（测试和通用入口用）。
    Both,
}

impl RegexTarget {
    fn placement(self) -> Option<i64> {
        match self {
            Self::UserInput => Some(1),
            Self::Assistant => Some(2),
            Self::Both => None,
        }
    }
}

/// 按位置套用角色卡里的全部正则脚本。
///
/// 单条坏规则直接跳过；`placement` 为空或匹配当前位置的脚本才执行。
#[must_use]
pub fn apply_regex_scripts(card: &CharacterCard, text: &str, target: RegexTarget) -> String {
    let mut out = text.to_owned();
    for script in &card.regex_scripts {
        if !script_applies(script, target) {
            continue;
        }
        let Some(pattern) = compile(&script.find) else {
            continue;
        };
        out = pattern
            .replace_all(&out, script.replace.as_str())
            .into_owned();
    }
    out
}

fn script_applies(script: &CharacterRegexScript, target: RegexTarget) -> bool {
    if !script.enabled {
        return false;
    }
    match target.placement() {
        Some(placement) if !script.placement.is_empty() => script.placement.contains(&placement),
        _ => true,
    }
}

/// 把 `/body/flags` 或裸 pattern 编译成 `regex::Regex`。
fn compile(find: &str) -> Option<Regex> {
    compile_with(find, false)
}

/// 世界书正则键用：`force_i` 用于条目的 `case_sensitive=false`。
pub(crate) fn compile_key(find: &str, case_sensitive: bool) -> Option<Regex> {
    compile_with(find, !case_sensitive)
}

fn compile_with(find: &str, force_i: bool) -> Option<Regex> {
    let find = find.trim();
    if find.is_empty() {
        return None;
    }
    let (body, flags) = if find.starts_with('/') {
        let end = find.rfind('/')?;
        if end == 0 {
            return None;
        }
        (&find[1..end], &find[end + 1..])
    } else {
        (find, "")
    };
    if body.is_empty() {
        return None;
    }
    let mut prefix = String::new();
    if force_i || flags.contains('i') {
        prefix.push_str("(?i)");
    }
    if flags.contains('m') {
        prefix.push_str("(?m)");
    }
    if flags.contains('s') {
        prefix.push_str("(?s)");
    }
    Regex::new(&format!("{prefix}{body}")).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::card::CharacterRegexScript;

    fn script(find: &str, replace: &str, placement: Vec<i64>) -> CharacterRegexScript {
        CharacterRegexScript {
            name: "test".to_owned(),
            find: find.to_owned(),
            replace: replace.to_owned(),
            placement,
            enabled: true,
        }
    }

    fn card_with(scripts: Vec<CharacterRegexScript>) -> CharacterCard {
        CharacterCard {
            name: "阿尔".to_owned(),
            regex_scripts: scripts,
            ..CharacterCard::default()
        }
    }

    #[test]
    fn applies_only_to_the_requested_side() {
        let card = card_with(vec![
            script("/甲/g", "乙", vec![1]),
            script("/丙/g", "丁", vec![2]),
        ]);
        assert_eq!(
            apply_regex_scripts(&card, "甲丙", RegexTarget::UserInput),
            "乙丙"
        );
        assert_eq!(
            apply_regex_scripts(&card, "甲丙", RegexTarget::Assistant),
            "甲丁"
        );
        assert_eq!(
            apply_regex_scripts(&card, "甲丙", RegexTarget::Both),
            "乙丁"
        );
    }

    #[test]
    fn empty_placement_hits_both_sides() {
        let card = card_with(vec![script("甲", "乙", Vec::new())]);
        assert_eq!(
            apply_regex_scripts(&card, "甲", RegexTarget::UserInput),
            "乙"
        );
        assert_eq!(
            apply_regex_scripts(&card, "甲", RegexTarget::Assistant),
            "乙"
        );
    }

    #[test]
    fn supports_flags_and_capture_groups() {
        let card = card_with(vec![script(r"/\b(\w+)\b/g", "$1!", Vec::new())]);
        assert_eq!(
            apply_regex_scripts(&card, "hello world", RegexTarget::Both),
            "hello! world!"
        );
        let card = card_with(vec![script("/(?i)ABC/", "x", Vec::new())]);
        assert_eq!(apply_regex_scripts(&card, "aBc", RegexTarget::Both), "x");
    }

    #[test]
    fn disabled_and_bad_scripts_are_skipped() {
        let mut disabled = script("甲", "乙", Vec::new());
        disabled.enabled = false;
        let card = card_with(vec![disabled, script("(", "x", Vec::new())]);
        assert_eq!(
            apply_regex_scripts(&card, "甲", RegexTarget::Both),
            "甲",
            "禁用脚本和坏正则都不能改正文"
        );
        let card = card_with(vec![script("/没有结尾", "x", Vec::new())]);
        assert_eq!(
            apply_regex_scripts(&card, "甲", RegexTarget::Both),
            "甲",
            "缺闭合斜杠的脚本不能 panic"
        );
    }
}
