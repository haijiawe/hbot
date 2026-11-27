//! 有独立外部依赖的应用服务：发布、部署、知识检索、宿主设置。
//!
//! 这些模块从 `app/` 顶层挪进来（R-05 第一步）：先划目录边界，暂不做 trait 端口；
//! 等调用点稳定后再评估把 `AppState` 换成可注入的服务接口。

pub mod deploy;
pub mod knowledge;
pub mod releases;
pub mod settings;
