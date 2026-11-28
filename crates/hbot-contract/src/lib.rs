//! hbot-contract：UI 协议的唯一契约层。
//!
//! `Command` / `Event` / `Response` 等 DTO，以及面向 UI 的 TypeScript 生成器都在这里。
//! 本 crate 只依赖 `hbot-core`（领域类型、ID）与序列化/生成库；不依赖 store、code、bot、
//! rpc 等实现 crate，避免契约被应用层反向污染。
//!
//! 对外路径保持稳定：`hbot-rpc` 会 re-export [`dto`] 与 [`ts`]，
//! 所以既有 `hbot_rpc::dto::*` / `hbot_rpc::ts::*` 调用不需要改。
#![warn(missing_docs)]

pub mod dto;
pub mod ts;
