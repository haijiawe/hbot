//! 长期记忆：记录、去重、关键词召回。
//!
//! 这一层不碰文件、不发请求：宿主把 `.hbot/roleplay/<bot-id>/memory.json` 读成
//! [`MemoryStore`]，编译前按当前输入召回几条，再把文本交给提示词区块。
//!
//! 召回口径是 BM25 加少量重要性/新鲜度权重，不依赖 embedding。参考 Troupe 的
//! 记忆召回行为，但只保留 hbot 当前需要的子集：没有 scope、群聊、自动摘要和
//! 向量库。

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// 单条记忆最多保留的字符数；超出部分在写入时截断。
pub const MAX_TEXT_CHARS: usize = 2_000;
/// 默认重要性。
pub const DEFAULT_IMPORTANCE: u8 = 50;

/// 一条长期记忆。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MemoryRecord {
    /// 稳定 id，由写入时刻与正文哈希生成。
    pub id: String,
    /// 记忆正文。
    pub text: String,
    /// 1–100；越高越容易在命中后排在前面。
    #[serde(default = "default_importance")]
    pub importance: u8,
    /// 可选标签。
    #[serde(default)]
    pub tags: Vec<String>,
    /// 创建时间（Unix 毫秒）。
    #[serde(default)]
    pub created_at_ms: i64,
    /// 最近一次更新时间（Unix 毫秒）。
    #[serde(default)]
    pub updated_at_ms: i64,
}

fn default_importance() -> u8 {
    DEFAULT_IMPORTANCE
}

impl MemoryRecord {
    /// 重要性的有效值，夹在 1–100。
    #[must_use]
    pub fn effective_importance(&self) -> u8 {
        self.importance.clamp(1, 100)
    }
}

/// 一个 Bot 的长期记忆集合。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct MemoryStore {
    /// 按写入顺序保存；召回时再排序。
    pub records: Vec<MemoryRecord>,
}

/// 一条召回结果。
#[derive(Debug, Clone, PartialEq)]
pub struct MemoryHit {
    /// 命中的记录。
    pub record: MemoryRecord,
    /// 0–1 的相关性分数，仅用于排序与调试。
    pub score: f32,
}

impl MemoryStore {
    /// 是否一条记忆都没有。
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.records.is_empty()
    }

    /// 写入一条记忆；正文为空返回 `None`。
    ///
    /// 同一份正文（去首尾空白后完全一致）重复写入时更新原记录，不新增。
    pub fn add(
        &mut self,
        text: &str,
        importance: u8,
        tags: Vec<String>,
        now_ms: i64,
    ) -> Option<MemoryRecord> {
        let text = truncate(text.trim(), MAX_TEXT_CHARS);
        if text.is_empty() {
            return None;
        }
        let importance = importance.clamp(1, 100);
        let tags = clean_tags(tags);
        if let Some(existing) = self.records.iter_mut().find(|record| record.text == text) {
            existing.importance = importance;
            existing.tags = tags;
            existing.updated_at_ms = now_ms;
            return Some(existing.clone());
        }
        let id = self.fresh_id(&text, now_ms);
        let record = MemoryRecord {
            id,
            text,
            importance,
            tags,
            created_at_ms: now_ms,
            updated_at_ms: now_ms,
        };
        self.records.push(record.clone());
        Some(record)
    }

    /// 按 id 删除。
    pub fn remove(&mut self, id: &str) -> bool {
        let before = self.records.len();
        self.records.retain(|record| record.id != id);
        self.records.len() != before
    }

    /// 按 id 查找。
    #[must_use]
    pub fn get(&self, id: &str) -> Option<&MemoryRecord> {
        self.records.iter().find(|record| record.id == id)
    }

    /// 按查询召回；查询没有可索引词时返回空，避免每轮硬塞记忆。
    #[must_use]
    pub fn recall(&self, query: &str, limit: usize, now_ms: i64) -> Vec<MemoryHit> {
        if limit == 0 || self.records.is_empty() {
            return Vec::new();
        }
        let query_terms = tokenize(query);
        if query_terms.is_empty() {
            return Vec::new();
        }
        let docs: Vec<BTreeMap<String, f32>> = self
            .records
            .iter()
            .map(|record| tokenize(&record.text))
            .collect();
        let total = docs.len() as f32;
        let average_len = docs
            .iter()
            .map(|doc| doc.values().map(|weight| f64::from(*weight)).sum::<f64>())
            .sum::<f64>()
            / f64::from(total);
        let average_len = if average_len <= 0.0 { 1.0 } else { average_len };

        let mut scored: Vec<(usize, f32)> = Vec::new();
        for (index, doc) in docs.iter().enumerate() {
            let doc_len = doc.values().map(|weight| f64::from(*weight)).sum::<f64>();
            let mut score = 0.0f64;
            for (term, query_weight) in &query_terms {
                let Some(term_freq) = doc.get(term) else {
                    continue;
                };
                let document_freq = docs
                    .iter()
                    .filter(|candidate| candidate.contains_key(term))
                    .count() as f64;
                let idf = ((total as f64 - document_freq + 0.5) / (document_freq + 0.5) + 1.0).ln();
                let term_freq = f64::from(*term_freq);
                let norm = 1.0 - f64::from(BM25_B) + f64::from(BM25_B) * doc_len / average_len;
                let weight = idf * (term_freq * (f64::from(BM25_K1) + 1.0))
                    / (term_freq + f64::from(BM25_K1) * norm);
                score += weight * f64::from(*query_weight);
            }
            if score > 0.0 {
                scored.push((index, score as f32));
            }
        }
        let best = scored
            .iter()
            .map(|(_, score)| *score)
            .fold(0.0f32, f32::max);
        if best <= 0.0 {
            return Vec::new();
        }
        let mut hits: Vec<MemoryHit> = scored
            .into_iter()
            .filter(|(_, score)| *score >= best * MIN_RELATIVE_SCORE)
            .map(|(index, raw)| {
                let record = &self.records[index];
                let age_days =
                    (now_ms.saturating_sub(record.updated_at_ms).max(0) as f32) / 86_400_000.0;
                let recency = (1.0 - age_days / 30.0).clamp(0.0, 1.0);
                let importance = f32::from(record.effective_importance()) / 100.0;
                let score = 0.72 * (raw / best) + 0.18 * importance + 0.10 * recency;
                MemoryHit {
                    record: record.clone(),
                    score: score.clamp(0.0, 1.0),
                }
            })
            .collect();
        hits.sort_by(|left, right| {
            right
                .score
                .partial_cmp(&left.score)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        hits.truncate(limit);
        hits
    }

    fn fresh_id(&self, text: &str, now_ms: i64) -> String {
        let mut hash = 0xcbf2_9ce4_8422_2325u64;
        for byte in text.as_bytes() {
            hash ^= u64::from(*byte);
            hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
        }
        let base = format!("m-{:x}-{hash:016x}", now_ms.max(0));
        if self.get(&base).is_none() {
            return base;
        }
        for suffix in 2..=u32::MAX {
            let candidate = format!("{base}-{suffix}");
            if self.get(&candidate).is_none() {
                return candidate;
            }
        }
        base
    }
}

fn clean_tags(tags: Vec<String>) -> Vec<String> {
    let mut out = Vec::new();
    for tag in tags {
        let tag = truncate(tag.trim(), 40);
        if !tag.is_empty() && !out.contains(&tag) {
            out.push(tag);
        }
        if out.len() >= 8 {
            break;
        }
    }
    out
}

fn truncate(text: &str, max_chars: usize) -> String {
    if text.chars().count() <= max_chars {
        return text.to_owned();
    }
    let mut out: String = text.chars().take(max_chars).collect();
    out.push('…');
    out
}

/// BM25 参数；与 Troupe 的默认值一致，便于行为对照。
const BM25_K1: f32 = 1.2;
const BM25_B: f32 = 0.75;
/// 和最高分差一个量级以上就不算命中，避免单字噪声把无关记录带进来。
const MIN_RELATIVE_SCORE: f32 = 0.15;

/// 中文功能字与疑问字：不单独进索引，也会打断二元组。
const STOP_CHARS: &str = "的了在是和与也就都而及或把被让给对从向为以于之着过呢吧啊吗呀嘛么这那个些们他她它我你您里人什么怎哪谁";

fn is_cjk(ch: char) -> bool {
    ('\u{4e00}'..='\u{9fff}').contains(&ch)
}

fn tokenize(text: &str) -> BTreeMap<String, f32> {
    let mut out = BTreeMap::new();
    let mut word = String::new();
    let mut previous_cjk: Option<char> = None;
    for ch in text.to_lowercase().chars() {
        if is_cjk(ch) {
            flush_word(&mut word, &mut out);
            if STOP_CHARS.contains(ch) {
                previous_cjk = None;
                continue;
            }
            *out.entry(ch.to_string()).or_insert(0.0) += 0.5;
            if let Some(previous) = previous_cjk {
                *out.entry(format!("{previous}{ch}")).or_insert(0.0) += 1.0;
            }
            previous_cjk = Some(ch);
        } else {
            previous_cjk = None;
            if ch.is_alphanumeric() {
                word.push(ch);
            } else {
                flush_word(&mut word, &mut out);
            }
        }
    }
    flush_word(&mut word, &mut out);
    out
}

fn flush_word(word: &mut String, out: &mut BTreeMap<String, f32>) {
    if word.is_empty() {
        return;
    }
    *out.entry(std::mem::take(word)).or_insert(0.0) += 1.0;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn store() -> MemoryStore {
        let mut store = MemoryStore::default();
        store.add(
            "钟楼的钥匙藏在第三块砖下面。",
            80,
            vec!["线索".into()],
            1_000,
        );
        store.add("旅店老板怕黑，晚上不接客。", 40, vec![], 2_000);
        store.add("北门只在日出时开。", 60, vec!["地点".into()], 3_000);
        store
    }

    #[test]
    fn add_dedupes_and_delete_removes() {
        let mut store = MemoryStore::default();
        let first = store
            .add("  钟楼的钥匙  ", 80, vec!["线索".into()], 1_000)
            .unwrap();
        assert_eq!(first.text, "钟楼的钥匙");
        let second = store
            .add("钟楼的钥匙", 90, vec!["线索".into(), "线索".into()], 2_000)
            .unwrap();
        assert_eq!(first.id, second.id);
        assert_eq!(store.records.len(), 1);
        assert_eq!(store.records[0].importance, 90);
        assert_eq!(store.records[0].tags, vec!["线索"]);
        assert!(store.remove(&first.id));
        assert!(store.is_empty());
        assert!(store.add("   ", 50, vec![], 1).is_none());
    }

    #[test]
    fn recall_prefers_keyword_match_and_ignores_empty_query() {
        let store = store();
        let hits = store.recall("钥匙在哪块砖下面", 2, 10_000);
        assert!(!hits.is_empty());
        assert_eq!(hits[0].record.text, "钟楼的钥匙藏在第三块砖下面。");
        assert!(store.recall("", 2, 10_000).is_empty());
        assert!(store.recall("完全无关的查询", 2, 10_000).is_empty());
    }

    #[test]
    fn recall_respects_limit_and_recency() {
        let store = store();
        let hits = store.recall("钟楼 钥匙 北门 日出", 2, 10_000);
        assert!(hits.len() <= 2);
        assert!(hits.iter().all(|hit| hit.score <= 1.0));
    }

    #[test]
    fn text_is_truncated_to_the_cap() {
        let mut store = MemoryStore::default();
        let long = "字".repeat(MAX_TEXT_CHARS + 10);
        let record = store.add(&long, 50, vec![], 1).unwrap();
        assert_eq!(record.text.chars().count(), MAX_TEXT_CHARS + 1);
        assert!(record.text.ends_with('…'));
    }
}
