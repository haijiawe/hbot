use std::collections::BTreeSet;

use hbot_core::device::{DeviceCapability, DeviceSessionState};
use hbot_core::{BotId, EventSink, Timestamp};
use hbot_store::NewDeviceSession;

use crate::app::store_failed;
use crate::dto::{DeviceStatus, Event};

use super::grants::LiveSession;
use super::{DeviceRegistry, DeviceSettings};

impl DeviceRegistry {
    /// 当前 bot 的设备会话快照（`device_status` 的 `data`）。
    ///
    /// **只读内存**：查询命令不写库、不改状态（`device_status` 的契约就是"查询不改状态"）。
    /// 代价是重启后内存是空的 → 状态显示 `none`，直到用户重新授予；库里的历史仍在。
    pub fn status(&self, bot_id: &BotId) -> DeviceStatus {
        let settings = self.settings();
        let now = self.clock.now();
        let sessions = self.sessions_read();
        match sessions.get(bot_id) {
            Some(session) => session.status(bot_id, now),
            None => empty_status(bot_id, &settings),
        }
    }

    /// 开一个新会话：把旧会话收尾成 `revoked`，落新行，改内存，发事件。
    ///
    /// 生效子能力 = 清单声明 ∩ 宿主设置 ∩ 本次请求（空集直接拒绝，不"就近给一个"）。
    /// 时长超上限**截到上限并 `warn`** —— 这是善意超限（用户想开久一点），与"静默放宽安全"
    /// 方向相反：它把权限收紧到契约允许的范围，不是替用户把闸门开大。真正需要拒绝的是
    /// "求交集为空"那种情况，那里必须报错。
    pub fn grant(
        &self,
        bot_id: &BotId,
        requested: &BTreeSet<DeviceCapability>,
        allowed_apps: Vec<String>,
        minutes: Option<u32>,
        session_id: String,
    ) -> Result<DeviceStatus, hbot_core::HbotError> {
        let settings = self.settings();
        let sub = self.effective_sub(&settings, requested)?;
        let minutes = self.effective_minutes(&settings, minutes);
        // 只有"注入输入"或"按窗口操作"才需要应用白名单；纯截屏/剪贴板会话给空表是正常的。
        let needs_apps = sub.iter().any(|capability| {
            matches!(
                capability,
                DeviceCapability::Input | DeviceCapability::Window
            )
        });
        let apps = self.effective_apps(&settings, allowed_apps, needs_apps)?;
        let now = self.clock.now();
        let deadline = Timestamp::from_unix_millis(
            now.unix_millis()
                .saturating_add(i64::from(minutes).saturating_mul(60_000)),
        );

        let mut sessions = self.sessions_write();
        // 先收尾旧的：库里同 bot 只允许一条 active，否则重启后"哪条是真的"就说不清了。
        self.store
            .end_live_device_sessions(
                bot_id,
                DeviceSessionState::Revoked.as_str(),
                now.unix_millis(),
            )
            .map_err(store_failed)?;

        let session = LiveSession::new(
            session_id,
            sub,
            apps,
            now,
            deadline,
            settings.max_actions_per_session,
        );
        self.store
            .insert_device_session(NewDeviceSession {
                id: session.id.clone(),
                bot_id: *bot_id,
                state: session.state.as_str().to_owned(),
                sub_json: session.sub_json(),
                allowed_apps_json: session.allowed_apps_json(),
                granted_at: Some(session.granted_at.unix_millis()),
                deadline: Some(session.deadline.unix_millis()),
                created_at: now.unix_millis(),
            })
            .map_err(store_failed)?;
        let status = session.status(bot_id, now);
        sessions.insert(*bot_id, session);
        drop(sessions);

        self.events.emit(Event::DeviceStatus {
            status: status.clone(),
        });
        Ok(status)
    }

    /// 一键撤销：库与内存都置 `revoked`，发事件。**幂等**。
    ///
    /// 没有活跃会话也成功（用户点了一个"已经没有东西可撤"的按钮，不该看到错误）。
    /// 内存里保留这一条，是为了让 `device_status` 还能回答"最近一次是 revoked"而不是 `none`。
    pub fn revoke(&self, bot_id: &BotId) -> Result<DeviceStatus, hbot_core::HbotError> {
        let settings = self.settings();
        let now = self.clock.now();
        let mut sessions = self.sessions_write();
        self.store
            .end_live_device_sessions(
                bot_id,
                DeviceSessionState::Revoked.as_str(),
                now.unix_millis(),
            )
            .map_err(store_failed)?;
        let status = match sessions.get_mut(bot_id) {
            Some(session) => {
                session.state = DeviceSessionState::Revoked;
                session.status(bot_id, now)
            }
            None => empty_status(bot_id, &settings),
        };
        drop(sessions);

        self.events.emit(Event::DeviceStatus {
            status: status.clone(),
        });
        Ok(status)
    }

    /// 扫一遍内存里的 live 会话，把过期的收尾成 `expired`（落库 + 改内存 + 发事件）。
    ///
    /// 供两处调用：1 秒 tick，以及测试（用 `ManualClock` 推时间，直接调一次，
    /// 不必真的等 30 分钟）。返回这一轮收尾了几条。
    ///
    /// **同步**且会阻塞（SQLite 是同步 API）：只该从 `spawn_blocking` 或测试里调用。
    pub fn sweep_expired(&self) -> Result<usize, hbot_core::HbotError> {
        let now = self.clock.now();
        let mut expired: Vec<DeviceStatus> = Vec::new();
        let mut failure: Option<hbot_core::HbotError> = None;
        {
            let mut sessions = self.sessions_write();
            for (bot_id, session) in sessions.iter_mut() {
                if !session.state.is_live() || now < session.deadline {
                    continue;
                }
                match self.store.end_live_device_sessions(
                    bot_id,
                    DeviceSessionState::Expired.as_str(),
                    now.unix_millis(),
                ) {
                    Ok(_) => {
                        session.state = DeviceSessionState::Expired;
                        expired.push(session.status(bot_id, now));
                    }
                    Err(error) => {
                        // 写库失败就**不改内存**：宁可晚 1 秒再试，也不要出现
                        // "内存说 expired、库里还是 active"的不一致。
                        failure = Some(store_failed(error));
                        break;
                    }
                }
            }
        }
        for status in &expired {
            self.events.emit(Event::DeviceStatus {
                status: status.clone(),
            });
        }
        match failure {
            Some(error) => Err(error),
            None => Ok(expired.len()),
        }
    }
}

fn empty_status(bot_id: &BotId, settings: &DeviceSettings) -> DeviceStatus {
    DeviceStatus {
        bot_id: *bot_id,
        session_id: None,
        state: DeviceSessionState::None.as_str().to_owned(),
        sub: Vec::new(),
        allowed_apps: settings.allowed_apps.clone(),
        granted_at: None,
        deadline: None,
        remaining_ms: None,
    }
}
