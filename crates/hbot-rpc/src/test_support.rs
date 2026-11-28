//! 集成测试的受控入口：只在本 crate 的 `test-support` feature 下存在。
//!
//! 生产代码看不到 `crate::app` 的装配细节；测试需要的
//! `runtime` / `agent::config` / `debug` / `bots::running_bot` 等内部类型
//! 从这里按模块显式放行。新增测试依赖时先在这里登记，不要重新把 `app` 打开。

pub use crate::app::agent;
pub use crate::app::bots::running_bot;
pub use crate::app::debug;
pub use crate::app::handlers::debug::MAX_LOG_CHARS;
pub use crate::app::ids::{ManualClock, UuidIds};
pub use crate::app::runtime;
pub use crate::app::store_failed;

pub use crate::app::test_support::{
    TempDir, async_temp_state_with_project, temp_state, temp_state_with_project,
};
