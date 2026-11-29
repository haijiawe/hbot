//! 有独立外部依赖的应用服务：发布、部署、知识检索、宿主设置、密钥、平台目录、宿主指标。
//!
//! 这些模块从 `app/` 顶层挪进来（R-05）：先划目录边界，再逐个收敛为可注入端口。
//! `settings` / `knowledge` / `deploy` / `releases` 已有 trait 端口：命令层只做前置检查，
//! 部署 HTTP 投递与发布制品读写都在可注入实现里。

pub mod bot_secret;
pub mod deploy;
pub mod evaluations;
pub mod knowledge;
pub mod metrics;
pub mod platforms;
pub mod releases;
pub mod secret;
pub mod settings;
