use std::collections::BTreeMap;

use hbot_core::BotId;
use serde::{Deserialize, Serialize};

/// 当前 Bot 的角色扮演只读视图（`bot_roleplay` 的 `data`）。
///
/// 只给 UI 展示，不是编辑协议：所有字段都来自当前项目 `.hbot/roleplay` 与角色卡，
/// 没有角色卡时 `active=false`，不用默认角色填空。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct BotRoleplayView {
    /// Bot ID。
    pub bot_id: BotId,
    /// 是否有一张可用的角色卡。
    pub active: bool,
    /// 是否有 `.hbot/roleplay/<botId>.json`（即使 `enabled=false` 也算已配置）。
    pub configured: bool,
    /// 没有启用时的原因；启用时为 `None`。
    #[serde(default)]
    pub reason: Option<String>,
    /// `sidecar` 或 `persona`；没有启用时为 `None`。
    #[serde(default)]
    pub origin: Option<String>,
    /// 配置路径（项目内相对路径）。
    pub config_path: String,
    /// 变量路径。
    pub variables_path: String,
    /// 记忆路径。
    pub memory_path: String,
    /// 外挂世界书路径；没有配置时为 `None`。
    #[serde(default)]
    pub world_path: Option<String>,
    /// 配置文件内容哈希；文件不存在时为 `None`。
    #[serde(default)]
    pub config_hash: Option<String>,
    /// 当前角色卡内容哈希；没有可用角色卡时为 `None`。
    #[serde(default)]
    pub card_hash: Option<String>,
    /// 变量文件内容哈希；文件不存在时为 `None`。
    #[serde(default)]
    pub variables_hash: Option<String>,
    /// 记忆文件内容哈希；文件不存在时为 `None`。
    #[serde(default)]
    pub memory_hash: Option<String>,
    /// 角色卡摘要；没有可用角色卡时为 `None`。
    #[serde(default)]
    pub card: Option<BotRoleplayCardView>,
    /// 可编辑的角色卡全文；只在 `active` 时返回，避免用截断预览覆盖原卡。
    #[serde(default)]
    pub card_edit: Option<BotRoleplayCardEditView>,
    /// 世界书编辑读模型；没有可用角色卡或无法读取来源时为 `None`。
    #[serde(default)]
    pub world_book: Option<BotRoleplayWorldBookView>,
    /// 生效的编译设置；没有可用角色卡时为 `None`。
    #[serde(default)]
    pub settings: Option<BotRoleplaySettingsView>,
    /// 当前变量；没有变量文件时是空 map。
    pub variables: BotRoleplayVariablesView,
    /// 最近更新的记忆，最多 50 条；完整数量看 `memory_count`。
    pub memories: Vec<BotMemoryRecordView>,
    /// 记忆总条数。
    pub memory_count: u32,
    /// 空扫描的 system 预览；没有可用角色卡时为 `None`。
    #[serde(default)]
    pub preview: Option<BotRoleplayPreviewView>,
}

/// 角色卡摘要；正文只给截断预览，完整内容仍以卡片文件为准。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct BotRoleplayCardView {
    /// 角色卡路径（项目内相对路径）。
    pub path: String,
    /// 展示名。
    pub name: String,
    /// 开场白（截断）。
    pub first_mes: String,
    /// 开场白原文长度。
    pub first_mes_chars: u32,
    /// 角色描述（截断）。
    pub description: String,
    /// 角色描述原文长度。
    pub description_chars: u32,
    /// 性格（截断）。
    pub personality: String,
    /// 性格原文长度。
    pub personality_chars: u32,
    /// 场景（截断）。
    pub scenario: String,
    /// 场景原文长度。
    pub scenario_chars: u32,
    /// 卡片自带的 system prompt（截断）。
    pub system_prompt: String,
    /// system prompt 原文长度。
    pub system_prompt_chars: u32,
    /// 后置指令（截断）。
    pub post_history: String,
    /// 后置指令原文长度。
    pub post_history_chars: u32,
    /// 作者备注（截断，不进提示词）。
    pub creator_notes: String,
    /// 作者备注原文长度。
    pub creator_notes_chars: u32,
    /// 备选开场白数量。
    pub alternate_greetings: u32,
    /// 标签。
    pub tags: Vec<String>,
    /// 角色卡内嵌世界书条目；不含外挂世界书的条数。
    pub world_entries: Vec<BotRoleplayWorldEntryView>,
    /// 角色卡自带正则脚本数量。
    pub regex_scripts: u32,
    /// 是否带示例对话。
    pub has_examples: bool,
    /// 是否带深度提示。
    pub has_depth_prompt: bool,
}

/// 可编辑的角色卡全文；UI 只把用户改过的字段回写，未改字段不动。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct BotRoleplayCardEditView {
    /// 角色名原文。
    pub name: String,
    /// 开场白原文。
    pub first_mes: String,
    /// 角色描述原文。
    pub description: String,
    /// 性格原文。
    pub personality: String,
    /// 场景原文。
    pub scenario: String,
    /// 示例对话原文。
    pub mes_example: String,
    /// 卡片 system prompt 原文。
    pub system_prompt: String,
    /// 后置指令原文。
    pub post_history: String,
    /// 作者备注原文。
    pub creator_notes: String,
    /// 标签。
    pub tags: Vec<String>,
    /// 备选开场白。
    pub alternate_greetings: Vec<String>,
}

/// 一条世界书条目的只读摘要。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct BotRoleplayWorldEntryView {
    /// 主键。
    pub keys: Vec<String>,
    /// 次级键。
    pub secondary_keys: Vec<String>,
    /// 备注 / 名称。
    pub comment: String,
    /// 正文（截断）。
    pub content: String,
    /// 正文原文长度。
    pub content_chars: u32,
    /// 是否启用。
    pub enabled: bool,
    /// 是否常驻。
    pub constant: bool,
    /// `before_char` / `after_char` / `at_depth:<n>` / `example_top` / `example_bottom`。
    pub position: String,
    /// 深度注入深度。
    pub depth: u32,
    /// 插入顺序。
    pub insertion_order: i64,
}

/// 世界书编辑读模型：按来源分开，保存时只写回当前来源。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct BotRoleplayWorldBookView {
    /// 角色卡内嵌、外挂世界书等来源；顺序固定为 card、external。
    pub sources: Vec<BotRoleplayWorldSourceView>,
}

/// 一层世界书来源。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct BotRoleplayWorldSourceView {
    /// `card` 或 `external`。
    pub kind: String,
    /// 来源文件的项目内相对路径。
    pub path: String,
    /// 来源文件当前哈希。
    pub hash: String,
    /// 是否允许在驾驶舱编辑；PNG 角色卡内嵌世界书为 false。
    pub editable: bool,
    /// 该来源的完整可编辑条目。
    pub entries: Vec<BotRoleplayWorldEntryEditView>,
}

/// 一条世界书条目的完整编辑视图。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct BotRoleplayWorldEntryEditView {
    /// 来源数组里的原始下标；新增条目为 `null`。
    #[serde(default)]
    pub index: Option<u32>,
    /// 主键。
    pub keys: Vec<String>,
    /// 次级键。
    pub secondary_keys: Vec<String>,
    /// 备注 / 名称。
    pub comment: String,
    /// 正文。
    pub content: String,
    /// 是否启用。
    pub enabled: bool,
    /// 常驻。
    pub constant: bool,
    /// 0 = AND_ANY、1 = AND_ALL、2 = NOT_ANY、3 = NOT_ALL。
    pub selective_logic: i64,
    /// 插入顺序；越大越靠前。
    pub insertion_order: i64,
    /// `before_char` / `after_char` / `at_depth` / `example_top` / `example_bottom`。
    pub position: String,
    /// 深度注入深度。
    pub depth: u32,
    /// 条目自己的扫描深度；`None` 使用全局默认。
    #[serde(default)]
    pub scan_depth: Option<u32>,
    /// 激活后常驻轮数。
    pub sticky: u32,
    /// 冷却轮数。
    pub cooldown: u32,
    /// 延迟轮数。
    pub delay: u32,
    /// 深度注入角色：system / user / assistant。
    pub role: String,
    /// 触发概率 0–100。
    pub probability: u8,
    /// 主键区分大小写。
    pub case_sensitive: bool,
    /// 主键整词匹配。
    pub match_whole_words: bool,
    /// 主键按正则解释。
    pub use_regex: bool,
    /// inclusion group。
    pub group: String,
    /// 同组权重 0–100。
    pub group_weight: f32,
}

/// 当前生效的角色扮演编译设置。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct BotRoleplaySettingsView {
    /// 是否启用（`enabled`，默认开启）。
    pub enabled: bool,
    /// 是否启用角色卡护甲。
    pub armor: bool,
    /// 用户名。
    pub user_name: String,
    /// 用户 persona 长度。
    pub persona_chars: u32,
    /// 用户 persona 全文；空串表示不注入。
    pub persona: String,
    /// 上下文预算。
    pub max_context: u32,
    /// 预留 token。
    pub reserve_tokens: u32,
    /// 世界书预算比例。
    pub world_budget_ratio: f32,
    /// 每轮注入记忆条数。
    pub memory_limit: u32,
    /// 默认扫描深度。
    pub scan_depth: u32,
    /// 递归世界书。
    pub recursive_world_info: bool,
    /// 递归步数上限。
    pub max_recursion_steps: u32,
    /// 最少激活数。
    pub min_activations: u32,
    /// 补激活深度上限。
    pub min_activations_depth_max: u32,
    /// 作者注长度。
    pub author_note_chars: u32,
    /// 作者注全文；空串表示不注入。
    pub author_note: String,
    /// 作者注深度。
    pub author_note_depth: u32,
    /// 作者注间隔。
    pub author_note_interval: u32,
    /// 作者注角色。
    pub author_note_role: String,
    /// system 区块顺序。
    pub prompt_order: Vec<String>,
    /// story string 长度。
    pub story_string_chars: u32,
    /// story string 全文。
    pub story_string: String,
    /// context template 长度。
    pub context_template_chars: u32,
    /// 消息包装模板全文。
    pub context_template: String,
    /// tokenizer。
    pub tokenizer: String,
    /// 宏时钟时区偏移（分钟）。
    pub utc_offset_minutes: i32,
    /// 宏时钟的时。
    pub time: String,
    /// 宏时钟的日期。
    pub date: String,
    /// 采样温度；`None` = 跟随模型默认。
    #[serde(default)]
    pub temperature: Option<f32>,
}

/// 当前角色扮演变量；没有变量文件时两个 map 都为空。
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct BotRoleplayVariablesView {
    /// 局部变量。
    #[ts(type = "Record<string, unknown>")]
    pub chat: BTreeMap<String, serde_json::Value>,
    /// 全局变量（当前仍按 Bot 存）。
    #[ts(type = "Record<string, unknown>")]
    pub global: BTreeMap<String, serde_json::Value>,
    /// 局部变量数量。
    pub chat_count: u32,
    /// 全局变量数量。
    pub global_count: u32,
}

/// 一条长期记忆的只读快照。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct BotMemoryRecordView {
    /// 稳定 id。
    pub id: String,
    /// 记忆正文。
    pub text: String,
    /// 重要性 1–100。
    pub importance: u8,
    /// 标签。
    pub tags: Vec<String>,
    /// 创建时间（Unix 毫秒）。
    pub created_at_ms: i64,
    /// 最近更新时间（Unix 毫秒）。
    pub updated_at_ms: i64,
}

/// system 预览与预算统计。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct BotRoleplayPreviewView {
    /// 空扫描编译出的 system 文本（截断）。
    pub system: String,
    /// system token 数。
    pub system_tokens: u32,
    /// 参与编译的世界书条数。
    pub world_entries: u32,
    /// 深度条目数。
    pub depth_entries: u32,
    /// 深度条目 token 数。
    pub depth_tokens: u32,
    /// 卡片本身是否超出预算。
    pub overflow: bool,
}

/// 角色扮演编辑区；写入目标文件不同，但都必须落在当前项目根。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "snake_case")]
pub enum BotRoleplaySection {
    /// 角色卡正文。
    Card,
    /// 角色扮演配置（编译设置、人称、作者注等）。
    Config,
    /// 变量文件。
    Variables,
    /// 长期记忆。
    Memory,
    /// 世界书条目（角色卡内嵌或外挂文件）。
    World,
}

impl BotRoleplaySection {
    /// 稳定字符串，用于备份清单与 UI 文案。
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Card => "card",
            Self::Config => "config",
            Self::Variables => "variables",
            Self::Memory => "memory",
            Self::World => "world",
        }
    }
}

/// 角色扮演导入导出的对象类型。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "snake_case")]
pub enum BotRoleplayTransferKind {
    /// 角色卡（JSON 或 PNG；PNG 原样复制）。
    Card,
    /// 世界书（JSON；外挂世界书或 JSON 卡内嵌 `character_book`）。
    World,
}

/// 一次角色卡 / 世界书导入导出的结果。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct BotRoleplayTransferResult {
    /// 操作后的角色扮演视图。
    pub view: BotRoleplayView,
    /// 目标文件的项目内相对路径。
    pub path: String,
    /// 导入时配置文件写前快照；导出时为 `None`。
    #[serde(default)]
    pub backup_path: Option<String>,
    /// 写入的字节数。
    pub bytes: u64,
    /// 写入内容的哈希。
    pub hash: String,
}

/// 创建第一张角色卡时用户填写的字段。
///
/// 这是**新建**协议，不用于覆盖已有角色卡；后端会拒绝配置里已有 `character`
/// 或读得到可用角色卡的 Bot。空字符串表示该字段不写，不做示例角色填充。
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct BotRoleplayCardDraft {
    /// 角色名；不能为空。
    #[serde(default)]
    pub name: String,
    /// 角色描述。
    #[serde(default)]
    pub description: String,
    /// 性格。
    #[serde(default)]
    pub personality: String,
    /// 场景。
    #[serde(default)]
    pub scenario: String,
    /// 开场白。
    #[serde(default)]
    pub first_mes: String,
    /// 示例对话。
    #[serde(default)]
    pub mes_example: String,
    /// 卡片自带的 system prompt。
    #[serde(default)]
    pub system_prompt: String,
    /// 后置指令。
    #[serde(default)]
    pub post_history: String,
    /// 作者备注；不进入提示词。
    #[serde(default)]
    pub creator_notes: String,
    /// 标签。
    #[serde(default)]
    pub tags: Vec<String>,
}

/// 一次保存的结果：保存后的真实读模型 + 可选备份目录。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct BotRoleplaySaveResult {
    /// 保存后重新读取的视图。
    pub view: BotRoleplayView,
    /// 写入前快照的项目内相对目录；没有旧文件时为 `None`。
    #[serde(default)]
    pub backup_path: Option<String>,
}

/// 一份可恢复的角色扮演备份。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct BotRoleplayBackupView {
    /// 目录名（恢复时传回）。
    pub id: String,
    /// 创建时间（Unix 毫秒，来自宿主时钟）。
    pub created_at_ms: i64,
    /// 触发备份的编辑区。
    pub section: String,
    /// 快照内保留的项目内相对路径。
    pub files: Vec<String>,
}

/// 当前 Bot 的备份清单。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct BotRoleplayBackupList {
    /// 备份根目录（项目内相对路径）。
    pub backup_root: String,
    /// 新到旧；最多 20 份。
    pub backups: Vec<BotRoleplayBackupView>,
}
