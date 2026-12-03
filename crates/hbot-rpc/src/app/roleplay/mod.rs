//! 角色扮演：`.hbot/roleplay/<bot>.json` 配置 + 角色卡加载 + 提示词编译。
//!
//! 这一层是**宿主侧**：路径解析、文件读取、错误信息都在这儿；提示词算法在
//! `hbot-roleplay`。两条消费路径：
//!
//! * [`Runtime::compile_for`]：`bot_chat`（有完整消息历史）；
//! * [`Runtime::system_for`]：`ctx.ai`（只有 system + 一段正文）。
//!
//! 是否启用由两件事决定，任一即可：
//!
//! 1. `.hbot/roleplay/<bot>.json` 里写了 `character`；
//! 2. Bot 的 `profile.persona.source` 指向项目内的角色卡文件。
//!
//! 第二种是为了复用现有 `bot_profile_set` / UI 的"角色卡来源"字段，不必先教
//! 用户写一份新配置。

use std::path::{Path, PathBuf};

use hbot_core::{BotId, HbotError, Timestamp};
use hbot_roleplay::{
    CharacterCard, Compiled, DepthRole, MacroClock, MemoryHit, MemoryRecord, MemoryStore, Position,
    PromptBlock, RegexTarget, Settings, Stats, Tokenizer, Turn, VariableStore, WorldEntry,
    apply_regex_scripts, compile_with_variables, parse_card, parse_entries, parse_entries_indexed,
    prefix_with_variables,
};
use hbot_workspace::Workspace;
use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::dto::{
    BotMemoryRecordView, BotRoleplayCardEditView, BotRoleplayCardView, BotRoleplayPreviewView,
    BotRoleplaySettingsView, BotRoleplayVariablesView, BotRoleplayView, BotRoleplayWorldBookView,
    BotRoleplayWorldEntryEditView, BotRoleplayWorldEntryView, BotRoleplayWorldSourceView,
};

use crate::app::runtime::bots_doc;

/// 角色扮演配置目录（相对项目根）。
pub const CONFIG_DIR: &str = ".hbot/roleplay";

/// 这张卡是从哪条路启用的。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Origin {
    /// `.hbot/roleplay/<bot>.json` 的 `character`。
    Sidecar,
    /// Bot profile 的 `persona.source`。
    Persona,
}

impl Origin {
    /// 稳定的字符串形式（日志 / 工具输出用）。
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Sidecar => "sidecar",
            Self::Persona => "persona",
        }
    }
}

/// 一份已加载的角色扮演运行时。
#[derive(Debug)]
pub struct Runtime {
    /// 角色卡。
    pub card: CharacterCard,
    /// 卡片文件（错误信息与日志用）。
    pub source: PathBuf,
    /// 启用来源。
    pub origin: Origin,
    settings: Settings,
    variables: VariableStore,
    variables_dirty: bool,
    memory: MemoryStore,
    memory_dirty: bool,
    now_ms: i64,
    temperature: Option<f32>,
    utc_offset_minutes: i32,
}

impl Runtime {
    /// 这个 Bot 配置的采样温度（没有就用 provider 默认）。
    #[must_use]
    pub fn temperature(&self) -> Option<f32> {
        self.temperature
    }

    /// 编译参数（只读）。
    #[must_use]
    pub fn settings(&self) -> &Settings {
        &self.settings
    }

    /// 当前变量（只读）。
    #[must_use]
    pub fn variables(&self) -> &VariableStore {
        &self.variables
    }

    /// 当前长期记忆（只读）。
    #[must_use]
    pub fn memory(&self) -> &MemoryStore {
        &self.memory
    }

    /// 这次对话有没有新增或更新长期记忆。
    #[must_use]
    pub fn memory_dirty(&self) -> bool {
        self.memory_dirty
    }

    /// 按查询召回记忆；给角色扮演工具用，返回带分数的命中项。
    #[must_use]
    pub fn recall_memory(&self, query: &str, limit: usize) -> Vec<MemoryHit> {
        self.memory.recall(query, limit.clamp(1, 10), self.now_ms)
    }

    /// 写入一条长期记忆；重复正文会更新原记录，并把运行时标脏。
    pub fn add_memory(
        &mut self,
        text: &str,
        importance: u8,
        tags: Vec<String>,
    ) -> Option<MemoryRecord> {
        let record = self.memory.add(text, importance, tags, self.now_ms);
        if record.is_some() {
            self.memory_dirty = true;
        }
        record
    }

    /// 读一个角色扮演变量；作用域只接受 `chat` / `global`。
    #[must_use]
    pub fn variable(&self, scope: &str, key: &str) -> Option<&serde_json::Value> {
        match scope {
            "chat" => self.variables.chat.get(key),
            "global" => self.variables.global.get(key),
            _ => None,
        }
    }

    /// 写一个角色扮演变量；作用域只接受 `chat` / `global`。
    pub fn set_variable(
        &mut self,
        scope: &str,
        key: &str,
        value: serde_json::Value,
    ) -> Result<(), HbotError> {
        let key = key.trim();
        if key.is_empty() {
            return Err(HbotError::invalid("变量名不能为空"));
        }
        if key.chars().count() > 64 {
            return Err(HbotError::invalid("变量名最多 64 个字符"));
        }
        let target = match scope {
            "chat" => &mut self.variables.chat,
            "global" => &mut self.variables.global,
            other => {
                return Err(HbotError::invalid(format!(
                    "变量作用域只支持 chat / global，收到 `{other}`"
                )));
            }
        };
        target.insert(key.to_owned(), value);
        self.variables_dirty = true;
        Ok(())
    }

    /// 宏时钟使用的时区偏移。
    #[must_use]
    pub fn utc_offset_minutes(&self) -> i32 {
        self.utc_offset_minutes
    }

    /// 这次编译有没有改过变量。
    #[must_use]
    pub fn variables_dirty(&self) -> bool {
        self.variables_dirty
    }

    /// 按查询召回记忆正文；查询为空或没有命中时返回空。
    fn recalled(&self, query: &str) -> Vec<String> {
        self.memory
            .recall(query, self.settings.memory_limit, self.now_ms)
            .into_iter()
            .map(|hit| hit.record.text)
            .collect()
    }

    /// 只编译 system 段（`ctx.ai` 路径）。
    pub fn system_for(&mut self, scan_text: &str) -> (String, Stats) {
        let before = self.variables.clone();
        let mut settings = self.settings.clone();
        settings.memories = self.recalled(scan_text);
        let compiled = prefix_with_variables(&self.card, &settings, scan_text, &mut self.variables);
        self.note_variables(&before);
        compiled
    }

    /// 预览 system 段：在变量副本上编译，不改运行时、也不落盘。
    #[must_use]
    pub fn preview_system(&self, scan_text: &str) -> (String, Stats) {
        let mut variables = self.variables.clone();
        let mut settings = self.settings.clone();
        settings.memories = self.recalled(scan_text);
        prefix_with_variables(&self.card, &settings, scan_text, &mut variables)
    }

    /// 编译完整对话（`bot_chat` 路径）。
    pub fn compile_for(&mut self, history: &[Turn], input: &str) -> Compiled {
        let before = self.variables.clone();
        let mut settings = self.settings.clone();
        settings.memories = self.recalled(input);
        let compiled =
            compile_with_variables(&self.card, &settings, history, input, &mut self.variables);
        self.note_variables(&before);
        compiled
    }

    /// 记录这次编译有没有改变量，供调用方决定是否落盘。
    fn note_variables(&mut self, before: &VariableStore) {
        if &self.variables != before {
            self.variables_dirty = true;
        }
    }

    /// 套用角色卡自带的正则改写。
    #[must_use]
    pub fn rewrite(&self, text: &str, target: RegexTarget) -> String {
        apply_regex_scripts(&self.card, text, target)
    }
}

/// 读取某个 Bot 的角色扮演配置；没配或显式关闭时返回 `None`。
///
/// `now` 只影响 `{{time}}` / `{{date}}` 与概率种子，测试可以传固定值。
pub fn load(root: &Path, bot_id: BotId, now: Timestamp) -> Result<Option<Runtime>, HbotError> {
    let raw = read_sidecar(root, bot_id)?;
    build_runtime(root, bot_id, raw, now)
}

/// 用一份已经读出来的配置构造运行时；`load` 与保存前校验共用。
fn build_runtime(
    root: &Path,
    bot_id: BotId,
    raw: Option<RawConfig>,
    now: Timestamp,
) -> Result<Option<Runtime>, HbotError> {
    if raw.as_ref().and_then(|config| config.enabled) == Some(false) {
        return Ok(None);
    }
    let profile = bots_doc::read_doc(root)
        .ok()
        .and_then(|doc| bots_doc::profile_of(&doc, bot_id).ok().flatten());
    let persona_source = profile
        .as_ref()
        .and_then(|profile| profile.persona.as_ref())
        .and_then(|persona| persona.source.clone())
        .filter(|source| !source.trim().is_empty());
    let explicit = raw
        .as_ref()
        .and_then(|config| config.character.clone())
        .filter(|source| !source.trim().is_empty());
    let Some(source) = explicit.clone().or(persona_source) else {
        return Ok(None);
    };
    let path = match resolve_in_root(root, &source) {
        Ok(path) => path,
        // `persona.source` 也可能是外部系统的 id：指向的不是项目内文件时静默忽略，
        // 但配置里显式写了 `character` 就必须报错，不能假装没配。
        Err(_) if explicit.is_none() => return Ok(None),
        Err(error) => return Err(error),
    };
    let bytes = std::fs::read(&path).map_err(|error| {
        HbotError::invalid(format!("角色卡读取失败（{}）：{error}", path.display()))
    })?;
    let card = parse_card(&bytes).map_err(|error| {
        HbotError::invalid(format!("角色卡解析失败（{}）：{error}", path.display()))
    })?;

    let mut book = card.book.clone();
    if let Some(world) = raw.as_ref().and_then(|config| config.world.clone()) {
        let world_path = resolve_in_root(root, &world)?;
        let world_bytes = std::fs::read(&world_path).map_err(|error| {
            HbotError::invalid(format!(
                "世界书读取失败（{}）：{error}",
                world_path.display()
            ))
        })?;
        let value: serde_json::Value = serde_json::from_slice(&world_bytes).map_err(|error| {
            HbotError::invalid(format!(
                "世界书 JSON 解析失败（{}）：{error}",
                world_path.display()
            ))
        })?;
        book.extend(parse_entries(&value));
    }
    let mut card = card;
    card.book = book;

    let mut settings = Settings::default();
    let mut utc_offset_minutes = 480;
    if let Some(config) = &raw {
        if let Some(user_name) = config.user_name.as_ref().map(|name| name.trim())
            && !user_name.is_empty()
        {
            settings.user_name = user_name.to_owned();
        }
        if let Some(persona) = &config.user_persona {
            settings.persona = persona.clone();
        }
        if let Some(max_context) = config.max_context {
            settings.max_context = max_context.clamp(512, 131_072);
        }
        if let Some(scan_depth) = config.scan_depth {
            settings.scan_depth = scan_depth.min(1_000);
        }
        if let Some(limit) = config.memory_limit {
            settings.memory_limit = limit.min(20);
        }
        if let Some(recursive) = config.recursive_world_info {
            settings.recursive_world_info = recursive;
        }
        if let Some(steps) = config.max_recursion_steps {
            settings.max_recursion_steps = steps.min(10);
        }
        if let Some(min) = config.min_activations {
            settings.min_activations = min.min(100);
        }
        if let Some(max) = config.min_activations_depth_max {
            settings.min_activations_depth_max = max.min(1_000);
        }
        if let Some(note) = &config.author_note {
            settings.author_note = note.clone();
        }
        if let Some(depth) = config.author_note_depth {
            settings.author_note_depth = depth.min(10_000);
        }
        if let Some(interval) = config.author_note_interval {
            settings.author_note_interval = interval.min(1_000);
        }
        if let Some(role) = &config.author_note_role {
            settings.author_note_role = parse_depth_role(role);
        }
        if let Some(order) = &config.prompt_order
            && !order.is_empty()
        {
            settings.prompt_order = order.clone();
        }
        if let Some(story) = &config.story_string {
            settings.story_string = story.clone();
        }
        if let Some(template) = &config.context_template {
            settings.context_template = template.clone();
        }
        if let Some(tokenizer) = config.tokenizer {
            settings.tokenizer = tokenizer;
        }
        if let Some(armor) = config.armor {
            settings.armor = armor;
        }
        let offset = config.utc_offset_minutes.unwrap_or(480).clamp(-720, 840);
        utc_offset_minutes = offset;
        settings.clock = MacroClock::from_unix_millis(now.unix_millis(), offset);
    } else {
        settings.clock = MacroClock::from_unix_millis(now.unix_millis(), 480);
    }
    // 每轮换一个种子：`{{random}}` 与概率条目才会翻篇；同一轮的编译仍然稳定。
    settings.seed = u64::try_from(now.unix_millis()).unwrap_or(0);
    let variables = load_variables(root, bot_id)?;
    let memory = load_memory(root, bot_id)?;

    Ok(Some(Runtime {
        card,
        source: path,
        origin: if explicit.is_some() {
            Origin::Sidecar
        } else {
            Origin::Persona
        },
        settings,
        variables,
        variables_dirty: false,
        memory,
        memory_dirty: false,
        now_ms: now.unix_millis(),
        temperature: raw.and_then(|config| config.temperature.map(|value| value.clamp(0.0, 2.0))),
        utc_offset_minutes,
    }))
}

/// 角色扮演配置允许写的字段（工具与文件共用一份名单）。
const CONFIG_KEYS: [&str; 23] = [
    "character",
    "world",
    "user_name",
    "user_persona",
    "max_context",
    "scan_depth",
    "memory_limit",
    "recursive_world_info",
    "max_recursion_steps",
    "min_activations",
    "min_activations_depth_max",
    "author_note",
    "author_note_depth",
    "author_note_interval",
    "author_note_role",
    "prompt_order",
    "story_string",
    "context_template",
    "tokenizer",
    "utc_offset_minutes",
    "temperature",
    "enabled",
    "armor",
];

/// 给 Agent / UI 看的有效状态：卡片、设置、编译预览。
///
/// 不返回卡的全文（描述、示例可能很长）；需要时读 `card.path`。
pub fn describe(root: &Path, bot_id: BotId, now: Timestamp) -> Result<Value, HbotError> {
    let config = read_config(root, bot_id)?;
    let runtime = load(root, bot_id, now)?;
    let Some(runtime) = runtime.as_ref() else {
        return Ok(json!({
            "active": false,
            "configured": config.is_some(),
            "reason": "没有可用的角色卡：character 为空，persona.source 也不是项目内文件，或 enabled=false",
            "config": config,
        }));
    };
    let (system, stats) = runtime.preview_system("");
    let card = &runtime.card;
    let settings = runtime.settings();
    let path = runtime
        .source
        .strip_prefix(root)
        .unwrap_or(&runtime.source)
        .display()
        .to_string();
    Ok(json!({
        "active": true,
        "configured": true,
        "origin": runtime.origin.as_str(),
        "configPath": format!("{CONFIG_DIR}/{bot_id}.json"),
        "variablesPath": format!("{CONFIG_DIR}/{bot_id}.vars.json"),
        "variables": {
            "chatCount": runtime.variables().chat.len(),
            "globalCount": runtime.variables().global.len(),
        },
        "memoryPath": format!("{CONFIG_DIR}/{bot_id}/memory.json"),
        "memoryCount": runtime.memory().records.len(),
        "config": config,
        "card": {
            "path": path,
            "name": card.display_name(),
            "firstMes": &card.first_mes,
            "firstMesChars": card.first_mes.chars().count(),
            "alternateGreetings": card.alternate_greetings.len(),
            "descriptionChars": card.description.chars().count(),
            "personalityChars": card.personality.chars().count(),
            "scenarioChars": card.scenario.chars().count(),
            "worldEntries": card.book.len(),
            "hasExamples": !card.mes_example.trim().is_empty(),
            "hasSystemPrompt": !card.system_prompt.trim().is_empty(),
            "hasPostHistory": !card.post_history_instructions.trim().is_empty(),
            "hasDepthPrompt": card.depth_prompt.is_some(),
            "depthPromptChars": card
                .depth_prompt
                .as_ref()
                .map(|prompt| prompt.prompt.chars().count())
                .unwrap_or(0),
        },
        "settings": {
            "userName": &settings.user_name,
            "personaChars": settings.persona.chars().count(),
            "maxContext": settings.max_context,
            "reserveTokens": settings.reserve_tokens,
            "maxExampleTurns": settings.max_example_turns,
            "worldBudgetRatio": settings.world_budget_ratio,
            "memoryLimit": settings.memory_limit,
            "scanDepth": settings.scan_depth,
            "scanTailChars": settings.scan_tail_chars,
            "recursiveWorldInfo": settings.recursive_world_info,
            "maxRecursionSteps": settings.max_recursion_steps,
            "minActivations": settings.min_activations,
            "minActivationsDepthMax": settings.min_activations_depth_max,
            "authorNoteChars": settings.author_note.chars().count(),
            "authorNoteDepth": settings.author_note_depth,
            "authorNoteInterval": settings.author_note_interval,
            "authorNoteRole": depth_role_str(settings.author_note_role),
            "promptOrder": settings
                .prompt_order
                .iter()
                .map(|block| block.id())
                .collect::<Vec<_>>(),
            "storyStringChars": settings.story_string.chars().count(),
            "contextTemplateChars": settings.context_template.chars().count(),
            "tokenizer": settings.tokenizer.id(),
            "armor": settings.armor,
            "time": &settings.clock.time,
            "date": &settings.clock.date,
            "temperature": runtime.temperature(),
        },
        "preview": {
            "system": truncate(&system, 4_000),
            "systemTokens": stats.system_tokens,
            "worldEntries": stats.world_entries,
            "depthEntries": stats.depth_entries,
            "depthTokens": stats.depth_tokens,
            "overflow": stats.overflow,
        },
    }))
}

/// 给 UI 的性格检查器：只读、截断、按当前项目加载。
///
/// 与 [`describe`] 的区别：`describe` 是 Agent 工具用的 JSON，尽量保留统计；
/// 这里返回稳定的契约类型，并额外给出变量、最近记忆和卡片/世界书的可读摘要。
/// 没有可用角色卡时仍然返回路径与空态原因，不伪造角色内容。
pub fn view(root: &Path, bot_id: BotId, now: Timestamp) -> Result<BotRoleplayView, HbotError> {
    let config = read_config(root, bot_id)?;
    let runtime = load(root, bot_id, now)?;
    let variables = load_variables(root, bot_id)?;
    let memory = load_memory(root, bot_id)?;
    let config_hash = file_hash(&sidecar_path(root, bot_id))?;
    let variables_hash = file_hash(&variables_path(root, bot_id))?;
    let memory_hash = file_hash(&memory_path(root, bot_id))?;
    let card_hash = match runtime.as_ref() {
        Some(runtime) => file_hash(&runtime.source)?,
        None => None,
    };
    let world_path = config
        .as_ref()
        .and_then(|value| value.get("world"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|path| !path.is_empty())
        .map(str::to_owned);
    let configured = config.is_some();
    let mut records: Vec<&MemoryRecord> = memory.records.iter().collect();
    records.sort_by(|left, right| {
        right.updated_at_ms.cmp(&left.updated_at_ms).then_with(|| {
            right
                .effective_importance()
                .cmp(&left.effective_importance())
        })
    });
    let memory_count = u32_of(memory.records.len());
    let memories = records
        .into_iter()
        .take(50)
        .map(memory_view)
        .collect::<Vec<_>>();
    let variables = BotRoleplayVariablesView {
        chat_count: u32_of(variables.chat.len()),
        global_count: u32_of(variables.global.len()),
        chat: variables.chat,
        global: variables.global,
    };

    let Some(runtime) = runtime.as_ref() else {
        return Ok(BotRoleplayView {
            bot_id,
            active: false,
            configured,
            reason: Some(
                "没有可用的角色卡：character 为空，persona.source 也不是项目内文件，或 enabled=false"
                    .to_owned(),
            ),
            origin: None,
            config_path: format!("{CONFIG_DIR}/{bot_id}.json"),
            variables_path: format!("{CONFIG_DIR}/{bot_id}.vars.json"),
            memory_path: format!("{CONFIG_DIR}/{bot_id}/memory.json"),
            world_path,
            config_hash,
            card_hash,
            variables_hash,
            memory_hash,
            card: None,
            card_edit: None,
            world_book: None,
            settings: None,
            variables,
            memories,
            memory_count,
            preview: None,
        });
    };

    let card = &runtime.card;
    let path = runtime
        .source
        .strip_prefix(root)
        .unwrap_or(&runtime.source)
        .display()
        .to_string();
    let (system, stats) = runtime.preview_system("");
    let settings = runtime.settings();
    let world_book = Some(world_book(
        root,
        runtime,
        config.as_ref(),
        card_hash.as_deref(),
    )?);
    Ok(BotRoleplayView {
        bot_id,
        active: true,
        configured: true,
        reason: None,
        origin: Some(runtime.origin.as_str().to_owned()),
        config_path: format!("{CONFIG_DIR}/{bot_id}.json"),
        variables_path: format!("{CONFIG_DIR}/{bot_id}.vars.json"),
        memory_path: format!("{CONFIG_DIR}/{bot_id}/memory.json"),
        world_path,
        config_hash,
        card_hash,
        variables_hash,
        memory_hash,
        card: Some(BotRoleplayCardView {
            path,
            name: card.display_name().to_owned(),
            first_mes: truncate(&card.first_mes, 1_200),
            first_mes_chars: u32_of(card.first_mes.chars().count()),
            description: truncate(&card.description, 1_200),
            description_chars: u32_of(card.description.chars().count()),
            personality: truncate(&card.personality, 1_200),
            personality_chars: u32_of(card.personality.chars().count()),
            scenario: truncate(&card.scenario, 1_200),
            scenario_chars: u32_of(card.scenario.chars().count()),
            system_prompt: truncate(&card.system_prompt, 1_200),
            system_prompt_chars: u32_of(card.system_prompt.chars().count()),
            post_history: truncate(&card.post_history_instructions, 1_200),
            post_history_chars: u32_of(card.post_history_instructions.chars().count()),
            creator_notes: truncate(&card.creator_notes, 600),
            creator_notes_chars: u32_of(card.creator_notes.chars().count()),
            alternate_greetings: u32_of(card.alternate_greetings.len()),
            tags: card.tags.clone(),
            world_entries: card
                .book
                .iter()
                .map(|entry| BotRoleplayWorldEntryView {
                    keys: entry.keys.clone(),
                    secondary_keys: entry.secondary_keys.clone(),
                    comment: entry.comment.clone(),
                    content: truncate(&entry.content, 500),
                    content_chars: u32_of(entry.content.chars().count()),
                    enabled: entry.enabled,
                    constant: entry.constant,
                    position: position_label(entry.position),
                    depth: u32_of(entry.depth),
                    insertion_order: entry.insertion_order,
                })
                .collect(),
            regex_scripts: u32_of(card.regex_scripts.len()),
            has_examples: !card.mes_example.trim().is_empty(),
            has_depth_prompt: card.depth_prompt.is_some(),
        }),
        card_edit: Some(BotRoleplayCardEditView {
            name: card.name.clone(),
            first_mes: card.first_mes.clone(),
            description: card.description.clone(),
            personality: card.personality.clone(),
            scenario: card.scenario.clone(),
            mes_example: card.mes_example.clone(),
            system_prompt: card.system_prompt.clone(),
            post_history: card.post_history_instructions.clone(),
            creator_notes: card.creator_notes.clone(),
            tags: card.tags.clone(),
            alternate_greetings: card.alternate_greetings.clone(),
        }),
        world_book,
        settings: Some(BotRoleplaySettingsView {
            enabled: true,
            armor: settings.armor,
            user_name: settings.user_name.clone(),
            persona_chars: u32_of(settings.persona.chars().count()),
            persona: settings.persona.clone(),
            max_context: u32_of(settings.max_context),
            reserve_tokens: u32_of(settings.reserve_tokens),
            world_budget_ratio: settings.world_budget_ratio,
            memory_limit: u32_of(settings.memory_limit),
            scan_depth: u32_of(settings.scan_depth),
            recursive_world_info: settings.recursive_world_info,
            max_recursion_steps: u32_of(settings.max_recursion_steps),
            min_activations: u32_of(settings.min_activations),
            min_activations_depth_max: u32_of(settings.min_activations_depth_max),
            author_note_chars: u32_of(settings.author_note.chars().count()),
            author_note: settings.author_note.clone(),
            author_note_depth: u32_of(settings.author_note_depth),
            author_note_interval: u32_of(settings.author_note_interval),
            author_note_role: depth_role_str(settings.author_note_role).to_owned(),
            prompt_order: settings
                .prompt_order
                .iter()
                .map(|block| block.id().to_owned())
                .collect(),
            story_string_chars: u32_of(settings.story_string.chars().count()),
            story_string: settings.story_string.clone(),
            context_template_chars: u32_of(settings.context_template.chars().count()),
            context_template: settings.context_template.clone(),
            tokenizer: settings.tokenizer.id().to_owned(),
            utc_offset_minutes: runtime.utc_offset_minutes(),
            time: settings.clock.time.clone(),
            date: settings.clock.date.clone(),
            temperature: runtime.temperature(),
        }),
        variables,
        memories,
        memory_count,
        preview: Some(BotRoleplayPreviewView {
            system: truncate(&system, 6_000),
            system_tokens: u32_of(stats.system_tokens),
            world_entries: u32_of(stats.world_entries),
            depth_entries: u32_of(stats.depth_entries),
            depth_tokens: u32_of(stats.depth_tokens),
            overflow: stats.overflow,
        }),
    })
}

fn memory_view(record: &MemoryRecord) -> BotMemoryRecordView {
    BotMemoryRecordView {
        id: record.id.clone(),
        text: record.text.clone(),
        importance: record.effective_importance(),
        tags: record.tags.clone(),
        created_at_ms: record.created_at_ms,
        updated_at_ms: record.updated_at_ms,
    }
}

fn u32_of(value: usize) -> u32 {
    u32::try_from(value).unwrap_or(u32::MAX)
}

fn position_label(position: Position) -> String {
    match position {
        Position::BeforeChar => "before_char".to_owned(),
        Position::AfterChar => "after_char".to_owned(),
        Position::AtDepth(depth) => format!("at_depth:{depth}"),
        Position::ExampleTop => "example_top".to_owned(),
        Position::ExampleBottom => "example_bottom".to_owned(),
    }
}

fn world_book(
    root: &Path,
    runtime: &Runtime,
    config: Option<&Value>,
    card_hash: Option<&str>,
) -> Result<BotRoleplayWorldBookView, HbotError> {
    let mut sources = Vec::new();
    let bytes = std::fs::read(&runtime.source).map_err(|error| {
        HbotError::invalid(format!(
            "角色卡读取失败（{}）：{error}",
            runtime.source.display()
        ))
    })?;
    // PNG 卡的条目藏在 tEXt/iTXt 里，驾驶舱不重写 PNG；外挂世界书仍可编辑。
    if !hbot_roleplay::card::is_png(&bytes) {
        let raw: Value = serde_json::from_slice(&bytes).map_err(|error| {
            HbotError::invalid(format!(
                "角色卡 JSON 无法解析（{}）：{error}",
                runtime.source.display()
            ))
        })?;
        let entries = card_book_value(&raw)
            .map(parse_entries_indexed)
            .unwrap_or_default();
        sources.push(BotRoleplayWorldSourceView {
            kind: "card".to_owned(),
            path: relative_label(root, &runtime.source),
            hash: card_hash.unwrap_or_default().to_owned(),
            editable: true,
            entries: entries
                .into_iter()
                .map(|(index, entry)| world_entry_edit(index, &entry))
                .collect(),
        });
    }

    if let Some(world) = config
        .and_then(|value| value.get("world"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|path| !path.is_empty())
    {
        let path = resolve_in_root(root, world)?;
        let bytes = std::fs::read(&path).map_err(|error| {
            HbotError::invalid(format!("世界书读取失败（{}）：{error}", path.display()))
        })?;
        let raw: Value = serde_json::from_slice(&bytes).map_err(|error| {
            HbotError::invalid(format!(
                "世界书 JSON 解析失败（{}）：{error}",
                path.display()
            ))
        })?;
        sources.push(BotRoleplayWorldSourceView {
            kind: "external".to_owned(),
            path: relative_label(root, &path),
            hash: file_hash(&path)?.unwrap_or_default(),
            editable: true,
            entries: parse_entries_indexed(&raw)
                .into_iter()
                .map(|(index, entry)| world_entry_edit(index, &entry))
                .collect(),
        });
    }

    Ok(BotRoleplayWorldBookView { sources })
}

fn world_entry_edit(index: usize, entry: &WorldEntry) -> BotRoleplayWorldEntryEditView {
    BotRoleplayWorldEntryEditView {
        index: Some(u32_of(index)),
        keys: entry.keys.clone(),
        secondary_keys: entry.secondary_keys.clone(),
        comment: entry.comment.clone(),
        content: entry.content.clone(),
        enabled: entry.enabled,
        constant: entry.constant,
        selective_logic: entry.selective_logic,
        insertion_order: entry.insertion_order,
        position: match entry.position {
            Position::BeforeChar => "before_char",
            Position::AfterChar => "after_char",
            Position::AtDepth(_) => "at_depth",
            Position::ExampleTop => "example_top",
            Position::ExampleBottom => "example_bottom",
        }
        .to_owned(),
        depth: u32_of(entry.depth),
        scan_depth: entry.scan_depth.map(u32_of),
        sticky: u32_of(entry.sticky),
        cooldown: u32_of(entry.cooldown),
        delay: u32_of(entry.delay),
        role: depth_role_str(entry.role).to_owned(),
        probability: entry.probability,
        case_sensitive: entry.case_sensitive,
        match_whole_words: entry.match_whole_words,
        use_regex: entry.use_regex,
        group: entry.group.clone(),
        group_weight: entry.group_weight,
    }
}

fn card_book_value(raw: &Value) -> Option<&Value> {
    let data = raw
        .get("data")
        .filter(|value| value.is_object())
        .unwrap_or(raw);
    data.get("character_book")
        .or_else(|| raw.get("character_book"))
}

fn relative_label(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/")
}

/// 合并写一份角色扮演配置；先校验再落盘，校验失败不会留下半份配置。
///
/// `patch` 的键必须是 [`CONFIG_KEYS`]；`null` / 空字符串表示删除该字段。
pub fn save_config(
    workspace: &Workspace,
    root: &Path,
    bot_id: BotId,
    patch: &Value,
    now: Timestamp,
) -> Result<Value, HbotError> {
    save_config_checked(workspace, root, bot_id, patch, None, now)
}

/// 带目标文件哈希的配置写入；UI 保存用它拒绝覆盖外部改动。
pub fn save_config_checked(
    workspace: &Workspace,
    root: &Path,
    bot_id: BotId,
    patch: &Value,
    base_hash: Option<&str>,
    now: Timestamp,
) -> Result<Value, HbotError> {
    ensure_same_project(workspace, root)?;
    let patch = patch
        .as_object()
        .ok_or_else(|| HbotError::invalid("角色扮演配置必须是一个 JSON 对象"))?;
    if patch.is_empty() {
        return Err(HbotError::invalid("至少要给一个角色扮演字段"));
    }
    for key in patch.keys() {
        if !CONFIG_KEYS.contains(&key.as_str()) {
            return Err(HbotError::invalid(format!(
                "未知的角色扮演字段 `{key}`；允许：{}",
                CONFIG_KEYS.join(", ")
            )));
        }
    }

    let mut object = match read_config(root, bot_id)? {
        Some(Value::Object(object)) => object,
        Some(_) => return Err(HbotError::invalid("角色扮演配置顶层必须是 JSON 对象")),
        None => Map::new(),
    };
    for (key, value) in patch {
        let remove = value.is_null()
            || key == "prompt_order" && value.as_array().is_some_and(Vec::is_empty)
            || matches!(
                key.as_str(),
                "character"
                    | "world"
                    | "user_name"
                    | "user_persona"
                    | "author_note"
                    | "story_string"
                    | "context_template"
            ) && value.as_str().is_some_and(|text| text.trim().is_empty());
        if remove {
            object.remove(key);
        } else {
            object.insert(key.clone(), value.clone());
        }
    }
    let merged = Value::Object(object);
    let raw: RawConfig = serde_json::from_value(merged.clone())
        .map_err(|error| HbotError::invalid(format!("角色扮演字段类型不正确：{error}")))?;
    // 先按新配置完整加载一次（读卡、读世界书、解析），失败就不写。
    build_runtime(root, bot_id, Some(raw), now)?;

    let text = serde_json::to_string_pretty(&merged)
        .map_err(|error| HbotError::internal(format!("序列化角色扮演配置失败：{error}")))?;
    let relative = Path::new(CONFIG_DIR).join(format!("{bot_id}.json"));
    workspace.write_internal_file(&relative, &format!("{text}\n"), base_hash)?;
    describe(root, bot_id, now)
}

fn parse_depth_role(value: &str) -> DepthRole {
    match value.trim().to_ascii_lowercase().as_str() {
        "user" | "1" => DepthRole::User,
        "assistant" | "2" => DepthRole::Assistant,
        _ => DepthRole::System,
    }
}

fn depth_role_str(role: DepthRole) -> &'static str {
    match role {
        DepthRole::System => "system",
        DepthRole::User => "user",
        DepthRole::Assistant => "assistant",
    }
}

fn truncate(text: &str, max_chars: usize) -> String {
    if text.chars().count() <= max_chars {
        return text.to_owned();
    }
    let mut out: String = text.chars().take(max_chars).collect();
    out.push_str("\n…（已截断）");
    out
}

/// 读角色扮演运行时；配置错误只告警，不阻断模型调用。
///
/// `bot_chat` 走 [`load`] 自行报错；`ctx.ai` 走这里，坏卡回落到普通人设。
pub fn runtime_for(root: &Path, bot_id: BotId, now: Timestamp) -> Option<Runtime> {
    match load(root, bot_id, now) {
        Ok(runtime) => runtime,
        Err(error) => {
            tracing::warn!(
                bot = %bot_id,
                error = %hbot_core::redact::redact_text(&error.to_string()),
                "角色扮演配置不可用，回退到普通人设"
            );
            None
        }
    }
}

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
struct RawConfig {
    /// 角色卡路径（相对项目根；`.json` / `.png`）。
    #[serde(default)]
    character: Option<String>,
    /// 追加世界书路径（数组或 `{"entries":[…]}`）。
    #[serde(default)]
    world: Option<String>,
    /// 用户名（`{{user}}`）。
    #[serde(default)]
    user_name: Option<String>,
    /// 用户 persona。
    #[serde(default)]
    user_persona: Option<String>,
    /// 上下文预算。
    #[serde(default)]
    max_context: Option<usize>,
    /// 世界书默认扫描最近多少条消息；0 = 只看本轮输入。
    #[serde(default)]
    scan_depth: Option<usize>,
    /// 每轮最多召回几条长期记忆。
    #[serde(default)]
    memory_limit: Option<usize>,
    /// 递归世界书。
    #[serde(default)]
    recursive_world_info: Option<bool>,
    /// 递归最多几步。
    #[serde(default)]
    max_recursion_steps: Option<usize>,
    /// 激活不足时加深扫描的目标数。
    #[serde(default)]
    min_activations: Option<usize>,
    /// 加深扫描的绝对上限。
    #[serde(default)]
    min_activations_depth_max: Option<usize>,
    /// 作者注。
    #[serde(default)]
    author_note: Option<String>,
    /// 作者注深度。
    #[serde(default)]
    author_note_depth: Option<usize>,
    /// 作者注间隔。
    #[serde(default)]
    author_note_interval: Option<usize>,
    /// 作者注角色：system / user / assistant，或 0/1/2。
    #[serde(default)]
    author_note_role: Option<String>,
    /// system 区块顺序；空数组等同不写。
    #[serde(default)]
    prompt_order: Option<Vec<PromptBlock>>,
    /// 预设 story string；空串删除。
    #[serde(default)]
    story_string: Option<String>,
    /// 消息包装模板；空串删除。
    #[serde(default)]
    context_template: Option<String>,
    /// token 计数方式：estimate / cl100k_base / o200k_base。
    #[serde(default)]
    tokenizer: Option<Tokenizer>,
    /// `{{time}}` / `{{date}}` 的时区偏移，默认 +480。
    #[serde(default)]
    utc_offset_minutes: Option<i32>,
    /// 采样温度。
    #[serde(default)]
    temperature: Option<f32>,
    /// 显式关闭（默认开启）。
    #[serde(default)]
    enabled: Option<bool>,
    /// 角色卡护甲；缺省按 `true`。
    #[serde(default)]
    armor: Option<bool>,
}

fn sidecar_path(root: &Path, bot_id: BotId) -> PathBuf {
    root.join(CONFIG_DIR).join(format!("{bot_id}.json"))
}

/// 读文件内容哈希；文件不存在返回 `None`，其它读取错误照常上抛。
pub(super) fn file_hash(path: &Path) -> Result<Option<String>, HbotError> {
    match std::fs::read(path) {
        Ok(bytes) => Ok(Some(blake3::hash(&bytes).to_hex().to_string())),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(HbotError::invalid(format!(
            "读取文件失败（{}）：{error}",
            path.display()
        ))),
    }
}

/// 读原始配置 JSON（工具回显与合并写入用）。
pub fn read_config(root: &Path, bot_id: BotId) -> Result<Option<Value>, HbotError> {
    let path = sidecar_path(root, bot_id);
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => {
            return Err(HbotError::invalid(format!(
                "角色扮演配置读取失败（{}）：{error}",
                path.display()
            )));
        }
    };
    serde_json::from_str(&text).map(Some).map_err(|error| {
        HbotError::invalid(format!(
            "角色扮演配置 JSON 不合法（{}）：{error}",
            path.display()
        ))
    })
}

fn read_sidecar(root: &Path, bot_id: BotId) -> Result<Option<RawConfig>, HbotError> {
    let path = sidecar_path(root, bot_id);
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => {
            return Err(HbotError::invalid(format!(
                "角色扮演配置读取失败（{}）：{error}",
                path.display()
            )));
        }
    };
    let mut deserializer = serde_json::Deserializer::from_str(&text);
    let file_label = path.display().to_string();
    let config: RawConfig = serde_ignored::deserialize(&mut deserializer, |ignored| {
        let field = match ignored {
            serde_ignored::Path::Map { key, .. } => key,
            serde_ignored::Path::Seq { index, .. } => format!("[{index}]"),
            _ => "<root>".to_owned(),
        };
        tracing::warn!(
            target: "hbot_rpc::roleplay",
            "角色扮演配置里有未知字段（{}）：{}",
            file_label,
            field
        );
    })
    .map_err(|error| {
        HbotError::invalid(format!(
            "角色扮演配置 JSON 不合法（{}）：{error}",
            path.display()
        ))
    })?;
    Ok(Some(config))
}

/// 变量文件：与配置同目录，按 Bot 存。
fn variables_path(root: &Path, bot_id: BotId) -> PathBuf {
    root.join(CONFIG_DIR).join(format!("{bot_id}.vars.json"))
}

/// 读变量；文件不存在就是空，坏 JSON 报错，不静默丢状态。
fn load_variables(root: &Path, bot_id: BotId) -> Result<VariableStore, HbotError> {
    let path = variables_path(root, bot_id);
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Ok(VariableStore::default());
        }
        Err(error) => {
            return Err(HbotError::invalid(format!(
                "角色扮演变量读取失败（{}）：{error}",
                path.display()
            )));
        }
    };
    serde_json::from_str(&text).map_err(|error| {
        HbotError::invalid(format!(
            "角色扮演变量 JSON 不合法（{}）：{error}",
            path.display()
        ))
    })
}

/// 角色扮演的读与写必须落在同一个项目根。
///
/// `root` 来自已经打开的 `Workspace`；`workspace` 可能在调用之间被切到另一个
/// 项目。这里做最后一道检查，宁可报冲突，也不要把 A 项目的变量/记忆写进 B 项目。
fn ensure_same_project(workspace: &Workspace, root: &Path) -> Result<(), HbotError> {
    let resolved = root.canonicalize().map_err(|error| {
        HbotError::invalid(format!("项目根不可用，不能写角色扮演状态：{error}"))
    })?;
    if workspace.root() != resolved {
        return Err(HbotError::conflict(
            "项目已切换：角色扮演写入目标与读取根不一致，已拒绝写入；请重试",
        ));
    }
    Ok(())
}

/// 原子写回变量文件；空 store 会写 `{}`，不删文件。
pub fn save_variables(
    workspace: &Workspace,
    root: &Path,
    bot_id: BotId,
    variables: &VariableStore,
) -> Result<(), HbotError> {
    ensure_same_project(workspace, root)?;
    let text = serde_json::to_string_pretty(variables)
        .map_err(|error| HbotError::internal(format!("序列化角色扮演变量失败：{error}")))?;
    let relative = Path::new(CONFIG_DIR).join(format!("{bot_id}.vars.json"));
    workspace.write_internal_file(&relative, &format!("{text}\n"), None)?;
    Ok(())
}

/// 长期记忆文件：跟着 Bot 自己的目录走，不放在共享文件层。
fn memory_path(root: &Path, bot_id: BotId) -> PathBuf {
    root.join(CONFIG_DIR)
        .join(bot_id.to_string())
        .join("memory.json")
}

/// 读长期记忆；只读新路径。旧版 `.memory.json` 不再读取，也不会自动删除。
fn load_memory(root: &Path, bot_id: BotId) -> Result<MemoryStore, HbotError> {
    let path = memory_path(root, bot_id);
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Ok(MemoryStore::default());
        }
        Err(error) => {
            return Err(HbotError::invalid(format!(
                "角色扮演记忆读取失败（{}）：{error}",
                path.display()
            )));
        }
    };
    serde_json::from_str(&text).map_err(|error| {
        HbotError::invalid(format!(
            "角色扮演记忆 JSON 不合法（{}）：{error}",
            path.display()
        ))
    })
}

/// 原子写回长期记忆；空 store 会写 `{"records":[]}`，不删文件。
pub fn save_memory(
    workspace: &Workspace,
    root: &Path,
    bot_id: BotId,
    memory: &MemoryStore,
) -> Result<(), HbotError> {
    ensure_same_project(workspace, root)?;
    let text = serde_json::to_string_pretty(memory)
        .map_err(|error| HbotError::internal(format!("序列化角色扮演记忆失败：{error}")))?;
    let relative = Path::new(CONFIG_DIR)
        .join(bot_id.to_string())
        .join("memory.json");
    workspace.write_internal_file(&relative, &format!("{text}\n"), None)?;
    Ok(())
}

/// 列出 / 召回长期记忆给 Agent 看。
pub fn list_memory(
    root: &Path,
    bot_id: BotId,
    query: Option<&str>,
    limit: usize,
    now: Timestamp,
) -> Result<Value, HbotError> {
    let store = load_memory(root, bot_id)?;
    let limit = limit.clamp(1, 50);
    let query = query.map(str::trim).filter(|text| !text.is_empty());
    let hits = query.map(|query| store.recall(query, limit, now.unix_millis()));
    let entries: Vec<Value> = if let Some(hits) = hits {
        hits.iter()
            .map(|hit| memory_json(&hit.record, Some(hit.score)))
            .collect()
    } else {
        let mut records: Vec<&MemoryRecord> = store.records.iter().collect();
        records.sort_by(|left, right| {
            right.updated_at_ms.cmp(&left.updated_at_ms).then_with(|| {
                right
                    .effective_importance()
                    .cmp(&left.effective_importance())
            })
        });
        records
            .into_iter()
            .take(limit)
            .map(|record| memory_json(record, None))
            .collect()
    };
    Ok(json!({
        "path": format!("{CONFIG_DIR}/{bot_id}/memory.json"),
        "count": store.records.len(),
        "query": query,
        "records": entries,
    }))
}

/// 写入 / 删除一条长期记忆。
pub fn write_memory(
    workspace: &Workspace,
    root: &Path,
    bot_id: BotId,
    patch: &Value,
    now: Timestamp,
) -> Result<Value, HbotError> {
    let object = patch
        .as_object()
        .ok_or_else(|| HbotError::invalid("记忆写入参数必须是 JSON 对象"))?;
    let action = object
        .get("action")
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or_default();
    let mut store = load_memory(root, bot_id)?;
    let relative = format!("{CONFIG_DIR}/{bot_id}/memory.json");
    match action {
        "add" => {
            let text = object
                .get("text")
                .and_then(Value::as_str)
                .ok_or_else(|| HbotError::invalid("新增记忆必须给 text"))?;
            let importance = object
                .get("importance")
                .and_then(Value::as_u64)
                .map_or(50, |value| u8::try_from(value).unwrap_or(100).clamp(1, 100));
            let tags = object
                .get("tags")
                .and_then(Value::as_array)
                .map(|tags| {
                    tags.iter()
                        .filter_map(Value::as_str)
                        .map(str::to_owned)
                        .collect()
                })
                .unwrap_or_default();
            let record = store
                .add(text, importance, tags, now.unix_millis())
                .ok_or_else(|| HbotError::invalid("记忆正文不能为空"))?;
            save_memory(workspace, root, bot_id, &store)?;
            Ok(json!({
                "path": relative,
                "action": "add",
                "record": memory_json(&record, None),
                "count": store.records.len(),
            }))
        }
        "delete" => {
            let id = object
                .get("id")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|id| !id.is_empty())
                .ok_or_else(|| HbotError::invalid("删除记忆必须给 id"))?;
            if !store.remove(id) {
                return Err(HbotError::invalid(format!("找不到记忆 `{id}`")));
            }
            save_memory(workspace, root, bot_id, &store)?;
            Ok(json!({
                "path": relative,
                "action": "delete",
                "deleted": id,
                "count": store.records.len(),
            }))
        }
        _ => Err(HbotError::invalid(
            "记忆 action 只支持 add / delete".to_owned(),
        )),
    }
}

fn memory_json(record: &MemoryRecord, score: Option<f32>) -> Value {
    let mut value = json!({
        "id": record.id,
        "text": record.text,
        "importance": record.effective_importance(),
        "tags": record.tags,
        "createdAtMs": record.created_at_ms,
        "updatedAtMs": record.updated_at_ms,
    });
    if let Some(score) = score {
        value["score"] = json!(score);
    }
    value
}

/// 只接受项目根内的相对路径；绝对路径、`..` 逃逸和符号链接逃逸都拒绝。
fn resolve_in_root(root: &Path, relative: &str) -> Result<PathBuf, HbotError> {
    let relative = relative.trim();
    if relative.is_empty() {
        return Err(HbotError::invalid("角色卡路径不能为空"));
    }
    let candidate = Path::new(relative);
    if candidate.is_absolute() {
        return Err(HbotError::denied(format!(
            "角色卡路径必须是项目内相对路径，收到绝对路径 `{relative}`"
        )));
    }
    let root = root
        .canonicalize()
        .map_err(|error| HbotError::internal(format!("项目根不可用：{error}")))?;
    let path = root
        .join(candidate)
        .canonicalize()
        .map_err(|error| HbotError::invalid(format!("项目内找不到 `{relative}`：{error}")))?;
    if !path.starts_with(&root) {
        return Err(HbotError::denied(format!(
            "角色卡路径逃出了项目根：`{relative}`"
        )));
    }
    Ok(path)
}

pub(crate) mod edit;
#[cfg(test)]
mod tests;
