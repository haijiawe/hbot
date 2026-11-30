//! 角色扮演提示词编译器。
//!
//! 这一层只做"角色卡 + 世界书 + 对话 → 提示词"，**不做 IO、不调模型、不落盘**：
//! 读取文件、解析 `.hbot/roleplay` 配置、把结果塞给 provider 的活都在 `hbot-rpc`。
//! 这样提示词算法可以脱离 bot 运行时单测，也不会把文件路径规则混进来。
//!
//! 设计参考 Troupe（`E:\GitHub\troupe`）的提示词编译行为（角色卡 v2/v3 字段、
//! 世界书主/次键、位置、概率、`{{char}}` 一类宏、示例对话）。Troupe 是独立的
//! MIT 项目，不是本仓库的依赖；这里也没有复制它的代码，只保留 hbot 需要的子集，
//! 字段含义与边界写在 `docs/20-roleplay.md`。
//!
//! 模块：
//!
//! * [`card`]：角色卡（JSON / PNG `chara`+`ccv3`）；
//! * [`world`]：世界书条目与激活；
//! * [`macros`]：`{{char}}` / `{{if::…}}` / `{{random::…}}` 等；
//! * [`memory`]：长期记忆记录与关键词召回；
//! * [`prompt`]：区块顺序、示例对话解析、token 预算与历史裁剪；
//! * [`regex`]：角色卡自带的正则改写。

pub mod card;
pub mod macros;
pub mod memory;
pub mod prompt;
pub mod regex;
pub mod world;

pub use card::{
    CardError, CharacterCard, CharacterRegexScript, DepthPrompt, parse_card,
    parse_json as parse_card_json, parse_png as parse_card_png,
};
pub use macros::{MacroClock, MacroContext, VariableStore, expand};
pub use memory::{DEFAULT_IMPORTANCE, MAX_TEXT_CHARS, MemoryHit, MemoryRecord, MemoryStore};
pub use prompt::{
    Compiled, DEFAULT_MAX_CONTEXT, DEFAULT_RESERVE_TOKENS, DepthInjection, PromptBlock, Settings,
    Stats, Tokenizer, Turn, TurnRole, compile, compile_with_variables, count_tokens,
    estimate_tokens, parse_examples, prefix, prefix_with_variables,
};
pub use regex::{RegexTarget, apply_regex_scripts};
pub use world::{
    DepthRole, Position, WorldEntry, activate, activate_scoped, parse_entries,
    parse_entries_indexed,
};
