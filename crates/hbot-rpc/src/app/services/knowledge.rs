//! 本地知识检索（`knowledge_search`）与知识评测（`evaluation_run`）。
//!
//! 范围故意窄：只读 `bots.json` 的每 Bot `profile.knowledge` 登记的项目内文本文件，
//! 不联网、不引入向量库、不建索引。检索按关键词打分（英文按空白切词，CJK 补字符
//! bigram），返回段落原文与路径，供 UI 或评测核对引用。
//!
//! 这不是“RAG 完成品”：没有 embedding、没有重排、没有摘要。它只保证两件事——
//! **路径不越界**、**返回的片段真的来自文件**。

use std::path::{Component, Path};

use hbot_core::{BotId, HbotError};
use serde::Deserialize;

use crate::app::runtime::bots_doc;
use crate::dto::common::{EvaluationCaseView, EvaluationCasesView};
use crate::dto::{
    BotKnowledgeRef, EvaluationCaseResult, EvaluationReport, KnowledgeHit, KnowledgeSearchResult,
    KnowledgeSourceView,
};

/// 单个知识文件的最大字节数；超过就跳过并记错，避免把大日志拖进 UI。
pub const MAX_FILE_BYTES: u64 = 1024 * 1024;

/// 一段的最大字符数；超出按窗口切。
pub const MAX_CHUNK_CHARS: usize = 800;

/// 返回片段的最大字符数。
pub const MAX_SNIPPET_CHARS: usize = 240;

/// 一条命中最多多少分（防止重复词把分数刷爆）。
pub const MAX_SCORE: u32 = 1000;

/// 一个知识源 + 读到的文本。
struct LoadedSource {
    view: KnowledgeSourceView,
    text: Option<String>,
}

/// 读懂 profile 的 knowledge 登记并读文件；不命中知识源不是错误。
fn load_sources(root: &Path, bot_id: &BotId) -> Result<Vec<LoadedSource>, HbotError> {
    let doc = bots_doc::read_doc(root)?;
    let profile = bots_doc::profile_of(&doc, *bot_id)?;
    let Some(profile) = profile else {
        return Err(HbotError::not_found("bot", bot_id.to_string()));
    };
    Ok(profile
        .knowledge
        .iter()
        .map(|source| load_one(root, source))
        .collect())
}

fn load_one(root: &Path, source: &BotKnowledgeRef) -> LoadedSource {
    let mut view = KnowledgeSourceView {
        id: source.id.clone(),
        path: source.path.clone(),
        description: if source.description.is_empty() {
            None
        } else {
            Some(source.description.clone())
        },
        exists: false,
        bytes: None,
        error: None,
    };
    let path = match resolve_inside(root, &source.path) {
        Ok(path) => path,
        Err(error) => {
            view.error = Some(error.to_string());
            return LoadedSource { view, text: None };
        }
    };
    let metadata = match std::fs::metadata(&path) {
        Ok(metadata) => metadata,
        Err(error) => {
            view.error = Some(format!("{}: {error}", source.path));
            return LoadedSource { view, text: None };
        }
    };
    if !metadata.is_file() {
        view.error = Some(format!("{} 不是文件", source.path));
        return LoadedSource { view, text: None };
    }
    view.exists = true;
    view.bytes = Some(metadata.len());
    if metadata.len() > MAX_FILE_BYTES {
        view.error = Some(format!(
            "{} 超过 {} 字节上限，已跳过",
            source.path, MAX_FILE_BYTES
        ));
        return LoadedSource { view, text: None };
    }
    match std::fs::read(&path).map(String::from_utf8) {
        Ok(Ok(text)) => LoadedSource {
            view,
            text: Some(text),
        },
        Ok(Err(_)) => {
            view.error = Some(format!("{} 不是 UTF-8 文本", source.path));
            LoadedSource { view, text: None }
        }
        Err(error) => {
            view.error = Some(format!("{}: {error}", source.path));
            LoadedSource { view, text: None }
        }
    }
}

/// 拒绝对路径、`..`、根前缀与空路径；只接受纯相对路径组件。
pub fn resolve_inside(root: &Path, relative: &str) -> Result<std::path::PathBuf, HbotError> {
    let trimmed = relative.trim();
    if trimmed.is_empty() {
        return Err(HbotError::invalid("知识源路径为空"));
    }
    let path = Path::new(trimmed);
    if path.is_absolute() {
        return Err(HbotError::invalid(format!(
            "知识源路径必须是项目内相对路径：{trimmed}"
        )));
    }
    for component in path.components() {
        match component {
            Component::Normal(_) => {}
            _ => {
                return Err(HbotError::invalid(format!(
                    "知识源路径不许包含 `..` / 根前缀：{trimmed}"
                )));
            }
        }
    }
    Ok(root.join(path))
}

/// 知识检索与评测的端口。
///
/// 项目根由调用方每次传入（同一个进程可以切项目），所以端口不持有根目录；
/// 生产实现直接读文件，测试实现可以返回固定命中，验证命令层只做分派与序列化。
pub trait KnowledgeService: Send + Sync {
    /// 检索并返回 wire 形状；`limit` 由调用方校验（1..=20）。
    fn search(
        &self,
        root: &Path,
        bot_id: &BotId,
        query: &str,
        limit: u32,
    ) -> Result<KnowledgeSearchResult, HbotError>;

    /// 跑评测用例；`path` 为空时用 Bot 档案里的缺省用例文件。
    fn evaluate(
        &self,
        root: &Path,
        bot_id: &BotId,
        path: Option<&str>,
    ) -> Result<EvaluationReport, HbotError>;
}

/// 落盘实现：直接读项目内文本文件。
pub struct FileKnowledgeService;

impl KnowledgeService for FileKnowledgeService {
    fn search(
        &self,
        root: &Path,
        bot_id: &BotId,
        query: &str,
        limit: u32,
    ) -> Result<KnowledgeSearchResult, HbotError> {
        search(root, bot_id, query, limit)
    }

    fn evaluate(
        &self,
        root: &Path,
        bot_id: &BotId,
        path: Option<&str>,
    ) -> Result<EvaluationReport, HbotError> {
        evaluate(root, bot_id, path)
    }
}

/// 检索并返回 wire 形状；`limit` 由调用方校验（1..=20）。
pub fn search(
    root: &Path,
    bot_id: &BotId,
    query: &str,
    limit: u32,
) -> Result<KnowledgeSearchResult, HbotError> {
    let query = query.trim();
    if query.is_empty() {
        return Err(HbotError::invalid("知识检索的查询不能为空"));
    }
    let sources = load_sources(root, bot_id)?;
    let terms = terms(query);
    let mut hits = Vec::new();
    let mut scanned = 0u32;
    for source in &sources {
        let Some(text) = &source.text else {
            continue;
        };
        for chunk in chunks(text) {
            scanned = scanned.saturating_add(1);
            let score = score(&chunk, &terms);
            if score == 0 {
                continue;
            }
            hits.push(KnowledgeHit {
                source_id: source.view.id.clone(),
                path: source.view.path.clone(),
                snippet: snippet(&chunk, query, &terms),
                score,
            });
        }
    }
    hits.sort_by(|left, right| {
        right
            .score
            .cmp(&left.score)
            .then(left.path.cmp(&right.path))
    });
    hits.truncate(limit as usize);
    Ok(KnowledgeSearchResult {
        bot_id: *bot_id,
        query: query.to_owned(),
        sources: sources.into_iter().map(|source| source.view).collect(),
        hits,
        scanned_chunks: scanned,
    })
}

/// 评测用例文件里的一条。
#[derive(Debug, Clone, Deserialize)]
struct Case {
    #[serde(default)]
    name: String,
    query: String,
    #[serde(default)]
    expect: Vec<String>,
}

/// `.hbot/eval/cases.json` 的默认位置。
pub const DEFAULT_CASES_FILE: &str = ".hbot/eval/cases.json";

/// 评测用例上限。
pub const MAX_CASES: usize = 100;

/// 读默认用例文件；不存在时返回空列表，方便编辑器从零新建。
pub fn read_cases(root: &Path) -> Result<EvaluationCasesView, HbotError> {
    let relative = DEFAULT_CASES_FILE;
    let file = resolve_inside(root, relative)?;
    let bytes = match std::fs::read(&file) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Ok(EvaluationCasesView {
                path: relative.to_owned(),
                cases: Vec::new(),
                hash: String::new(),
            });
        }
        Err(error) => {
            return Err(HbotError::invalid(format!(
                "读取评测用例 `{relative}` 失败：{error}"
            )));
        }
    };
    let cases: Vec<Case> = serde_json::from_slice(&bytes)
        .map_err(|error| HbotError::invalid(format!("`{relative}` 不是合法用例 JSON：{error}")))?;
    if cases.len() > MAX_CASES {
        return Err(HbotError::invalid(format!(
            "评测用例最多 {MAX_CASES} 条，收到 {}",
            cases.len()
        )));
    }
    Ok(EvaluationCasesView {
        path: relative.to_owned(),
        cases: cases
            .into_iter()
            .map(|case| EvaluationCaseView {
                name: case.name,
                query: case.query,
                expect: case.expect,
            })
            .collect(),
        hash: blake3::hash(&bytes).to_hex().to_string(),
    })
}

/// 校验并序列化用例；不碰磁盘，写入由命令层走项目内部原子写。
pub fn cases_json(cases: &[EvaluationCaseView]) -> Result<String, HbotError> {
    if cases.is_empty() {
        return Err(HbotError::invalid("评测用例不能为空：至少保留一条"));
    }
    if cases.len() > MAX_CASES {
        return Err(HbotError::invalid(format!(
            "评测用例最多 {MAX_CASES} 条，收到 {}",
            cases.len()
        )));
    }
    for (index, case) in cases.iter().enumerate() {
        if case.query.trim().is_empty() {
            return Err(HbotError::invalid(format!(
                "第 {} 条用例的查询不能为空",
                index + 1
            )));
        }
    }
    serde_json::to_string_pretty(cases)
        .map(|mut text| {
            text.push('\n');
            text
        })
        .map_err(|error| HbotError::internal(format!("序列化评测用例失败：{error}")))
}

/// 跑一组用例；每条都走同一个 [`search`]，不按序号造 pass/fail。
pub fn evaluate(
    root: &Path,
    bot_id: &BotId,
    path: Option<&str>,
) -> Result<EvaluationReport, HbotError> {
    let relative = path.unwrap_or(DEFAULT_CASES_FILE);
    let file = resolve_inside(root, relative)?;
    let bytes = std::fs::read(&file)
        .map_err(|error| HbotError::invalid(format!("读取评测用例 `{relative}` 失败：{error}")))?;
    let cases: Vec<Case> = serde_json::from_slice(&bytes)
        .map_err(|error| HbotError::invalid(format!("`{relative}` 不是合法用例 JSON：{error}")))?;
    if cases.is_empty() {
        return Err(HbotError::invalid("评测用例为空：至少给一条"));
    }
    if cases.len() > MAX_CASES {
        return Err(HbotError::invalid(format!(
            "评测用例最多 {MAX_CASES} 条，收到 {}",
            cases.len()
        )));
    }
    let mut results = Vec::with_capacity(cases.len());
    let mut passed = 0u32;
    for case in cases {
        let query = case.query.trim().to_owned();
        if query.is_empty() {
            results.push(EvaluationCaseResult {
                name: if case.name.is_empty() {
                    "（空查询）".to_owned()
                } else {
                    case.name
                },
                query,
                passed: false,
                reason: Some("查询为空".to_owned()),
                hits: Vec::new(),
            });
            continue;
        }
        if case.expect.iter().all(|item| item.trim().is_empty()) {
            results.push(EvaluationCaseResult {
                name: if case.name.is_empty() {
                    query.clone()
                } else {
                    case.name
                },
                query,
                passed: false,
                reason: Some("用例没有 expect 片段，无法判定".to_owned()),
                hits: Vec::new(),
            });
            continue;
        }
        let found = search(root, bot_id, &query, 20)?;
        let matched = found.hits.iter().any(|hit| {
            case.expect
                .iter()
                .filter(|item| !item.trim().is_empty())
                .any(|item| hit.snippet.to_lowercase().contains(&item.to_lowercase()))
        });
        if matched {
            passed = passed.saturating_add(1);
        }
        let mut top = found.hits;
        top.truncate(3);
        results.push(EvaluationCaseResult {
            name: if case.name.is_empty() {
                query.clone()
            } else {
                case.name
            },
            query,
            passed: matched,
            reason: if matched {
                None
            } else {
                Some(format!(
                    "没有命中包含 {:?} 的段落（共 {} 条命中）",
                    case.expect,
                    top.len()
                ))
            },
            hits: top,
        });
    }
    let total = results.len() as u32;
    let failed = total.saturating_sub(passed);
    Ok(EvaluationReport {
        bot_id: *bot_id,
        total,
        passed,
        failed,
        cases: results,
    })
}

/// 查询词：空白分词；CJK 词再补字符 bigram，避免整句中文永远匹配不到。
fn terms(query: &str) -> Vec<String> {
    let mut out = Vec::new();
    for token in query.split_whitespace() {
        let lower = token.to_lowercase();
        if lower.is_empty() {
            continue;
        }
        out.push(lower.clone());
        let chars: Vec<char> = lower.chars().collect();
        if chars.len() >= 2 && chars.iter().any(|ch| is_cjk(*ch)) {
            for window in chars.windows(2) {
                let gram: String = window.iter().collect();
                if gram.chars().all(is_cjk) {
                    out.push(gram);
                }
            }
        }
    }
    out
}

fn is_cjk(ch: char) -> bool {
    matches!(ch, '\u{3400}'..='\u{9FFF}' | '\u{F900}'..='\u{FAFF}')
}

fn chunks(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for paragraph in text.split("\n\n") {
        let trimmed = paragraph.trim();
        if trimmed.is_empty() {
            continue;
        }
        if trimmed.chars().count() <= MAX_CHUNK_CHARS {
            out.push(trimmed.to_owned());
            continue;
        }
        let mut buffer = String::new();
        for line in trimmed.lines() {
            if buffer.chars().count() + line.chars().count() + 1 > MAX_CHUNK_CHARS
                && !buffer.is_empty()
            {
                out.push(std::mem::take(&mut buffer));
            }
            buffer.push_str(line);
            buffer.push('\n');
        }
        if !buffer.trim().is_empty() {
            out.push(buffer.trim().to_owned());
        }
    }
    out
}

fn score(chunk: &str, terms: &[String]) -> u32 {
    let lower = chunk.to_lowercase();
    let mut total = 0u32;
    for term in terms {
        let count = lower.matches(term.as_str()).count() as u32;
        total = total.saturating_add(count);
    }
    total.min(MAX_SCORE)
}

fn snippet(chunk: &str, query: &str, terms: &[String]) -> String {
    let lower = chunk.to_lowercase();
    let anchor = lower
        .find(&query.to_lowercase())
        .or_else(|| terms.iter().filter_map(|term| lower.find(term)).min());
    let chars: Vec<char> = chunk.chars().collect();
    let start = match anchor {
        Some(byte) => chunk[..byte].chars().count().saturating_sub(40),
        None => 0,
    };
    let end = (start + MAX_SNIPPET_CHARS).min(chars.len());
    let mut out = String::new();
    if start > 0 {
        out.push('…');
    }
    out.extend(chars[start..end].iter());
    if end < chars.len() {
        out.push('…');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bot() -> BotId {
        BotId::from_uuid(uuid::Uuid::from_u128(0x1111))
    }

    fn temp() -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("hbot-knowledge-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).expect("temp dir");
        dir
    }

    fn write_doc(root: &Path, knowledge: &str) {
        std::fs::write(
            root.join("bots.json"),
            format!(
                r#"{{"bots":[{{"id":"{}","name":"客服","platform":"local","profile":{{"knowledge":{knowledge}}}}}]}}"#,
                bot()
            ),
        )
        .expect("bots.json");
    }

    #[test]
    fn search_reads_a_declared_file_and_returns_the_paragraph() {
        let root = temp();
        std::fs::create_dir_all(root.join("docs")).expect("docs");
        std::fs::write(
            root.join("docs/faq.md"),
            "退款多久到账？\n\n通常 1-3 个工作日。\n",
        )
        .expect("faq");
        write_doc(
            &root,
            r#"[{"id":"faq","path":"docs/faq.md","description":"退款"}]"#,
        );
        let result = search(&root, &bot(), "退款 多久", 5).expect("search");
        assert_eq!(result.sources.len(), 1);
        assert!(result.sources[0].exists);
        assert!(!result.hits.is_empty(), "必须命中退款段落");
        assert!(result.hits[0].snippet.contains("退款"));
        assert_eq!(result.hits[0].path, "docs/faq.md");
    }

    #[test]
    fn an_escaping_path_is_reported_but_never_read() {
        let root = temp();
        std::fs::create_dir_all(root.join("docs")).expect("docs");
        write_doc(&root, r#"[{"id":"bad","path":"../secret.txt"}]"#);
        let result = search(&root, &bot(), "secret", 5).expect("search");
        assert!(!result.sources[0].exists);
        assert!(result.sources[0].error.is_some());
        assert!(result.hits.is_empty());
    }

    #[test]
    fn cases_editor_reads_missing_as_empty_and_round_trips() {
        let root = temp();
        let empty = read_cases(&root).expect("missing cases is not an error");
        assert!(empty.cases.is_empty());
        assert!(empty.hash.is_empty());

        let cases = vec![EvaluationCaseView {
            name: "退款".to_owned(),
            query: "退款多久到账".to_owned(),
            expect: vec!["工作日".to_owned()],
        }];
        let text = cases_json(&cases).expect("validate");
        std::fs::create_dir_all(root.join(".hbot/eval")).expect("eval");
        std::fs::write(root.join(DEFAULT_CASES_FILE), text).expect("write cases");

        let read = read_cases(&root).expect("read back");
        assert_eq!(read.path, DEFAULT_CASES_FILE);
        assert_eq!(read.cases, cases);
        assert_eq!(read.hash.len(), 64, "返回 blake3 十六进制哈希");
    }

    #[test]
    fn cases_editor_refuses_empty_files_and_blank_queries() {
        assert!(cases_json(&[]).is_err());
        let blank = vec![EvaluationCaseView {
            name: String::new(),
            query: "   ".to_owned(),
            expect: Vec::new(),
        }];
        assert!(cases_json(&blank).is_err());
    }

    #[test]
    fn evaluation_passes_only_when_a_hit_contains_an_expect_fragment() {
        let root = temp();
        std::fs::create_dir_all(root.join("docs")).expect("docs");
        std::fs::write(root.join("docs/faq.md"), "退款 1-3 个工作日到账。").expect("faq");
        write_doc(&root, r#"[{"id":"faq","path":"docs/faq.md"}]"#);
        std::fs::create_dir_all(root.join(".hbot/eval")).expect("eval");
        std::fs::write(
            root.join(DEFAULT_CASES_FILE),
            r#"[
                {"name":"命中","query":"退款","expect":["工作日"]},
                {"name":"不命中","query":"退款","expect":["七天内"]},
                {"name":"没有判据","query":"退款"}
            ]"#,
        )
        .expect("cases");
        let report = evaluate(&root, &bot(), None).expect("eval");
        assert_eq!(report.total, 3);
        assert_eq!(report.passed, 1);
        assert_eq!(report.failed, 2);
        assert!(report.cases[0].passed);
        assert!(!report.cases[1].passed);
        assert!(report.cases[2].reason.is_some());
    }
}
