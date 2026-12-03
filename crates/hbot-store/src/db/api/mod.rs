//! Store 的按域 impl。db/mod.rs 只保留句柄、通道与连接生命周期。

mod bot;
mod conversation;
mod device;
mod feature;
mod files;
mod history;
mod inbound;
mod inspection;
mod jobs;
mod kv;
mod log;
mod metrics;
mod outbound;
mod project;
mod system;
mod waits;
