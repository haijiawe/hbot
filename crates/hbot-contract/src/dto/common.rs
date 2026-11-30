//! 命令与事件共用的载荷类型、结果类型，以及 `Response` / `ApiError`。
//!
//! 字段全部 camelCase，枚举值全部 snake_case，与 [`super::Command`] / [`super::Event`]
//! 的线上风格一致。类型按域放在 `common/` 子模块；本文件只做 re-export，外部
//! `dto::common::*` 路径不变。

mod agent;
mod bot;
mod event;
mod metrics;
mod project;
mod roleplay;
mod runtime;
mod settings;
mod studio;
mod transport;

pub use agent::*;
pub use bot::*;
pub use event::*;
pub use metrics::*;
pub use project::*;
pub use roleplay::*;
pub use runtime::*;
pub use settings::*;
pub use studio::*;
pub use transport::*;
