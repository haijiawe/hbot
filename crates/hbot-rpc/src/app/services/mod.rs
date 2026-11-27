//! 有独立外部依赖的应用服务：发布、部署、知识检索、宿主设置、密钥、平台目录、宿主指标。
//!
//! 这些模块从 `app/` 顶层挪进来（R-05）：先划目录边界，再逐个收敛为可注入端口。
//! `settings` / `knowledge` / `deploy` 已有 trait 端口，命令层不再直接拼路径或发 HTTP；
//! `releases` 仍以 `&AppState` 为入参（`project` / `set_surface` 要项目视图，`publish` /
//! `list` / `rollback` 要项目根与 data_dir），下一步再拆。

pub mod deploy;
pub mod knowledge;
pub mod metrics;
pub mod platforms;
pub mod releases;
pub mod secret;
pub mod settings;
