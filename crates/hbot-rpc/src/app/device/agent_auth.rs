use hbot_core::device::{DeviceActor, DeviceCapability, DeviceError};

use super::DeviceRegistry;
use super::grants::append_audit;
use super::policy::host_ceiling_allows;

impl DeviceRegistry {
    /// Agent 工具的授权判据：**"这一刻有没有一条仍然生效、且包含这个子能力的会话"**。
    ///
    /// 为什么需要第四层：`ToolGateway` 的 `Capability` 步只判"项目清单声明了没有"，
    /// 那是**代码有没有资格要**；会话是**用户此刻批没批**。少了这一层，撤销设备会话
    /// 停得住 bot 代码、停不住 IDE 里的 Agent（`read_screen` 会一直能读屏），
    /// 那"限时会话 + 一键撤销"就只对一半消费者有效。
    ///
    /// 与 [`Self::authorize`] 的差别只有一处：Agent 会话没有 `BotId`，所以"哪一条会话"
    /// 的答案是"当前项目里**任意**一条"。这不构成放宽 —— 撤销、到期、改窄 `device.json`
    /// 都会立刻让这个答案变成拒绝，而每个工具调用都会重问一遍（不缓存、不快照）。
    pub(crate) fn authorize_tool(&self, capability: DeviceCapability) -> Result<(), DeviceError> {
        self.authorize_tool_impl(capability, None)
    }

    /// 带目标进程的 Agent 工具授权。
    ///
    /// 只有 `input` 允许走这条路径；目标必须同时命中 live 会话的 `allowed_apps`
    /// 与宿主设置的上限。这样 Agent 能操作某个已授权应用，但仍不能"往当前焦点里打"。
    pub(crate) fn authorize_tool_target(
        &self,
        capability: DeviceCapability,
        process: &str,
    ) -> Result<(), DeviceError> {
        let process = process.trim();
        if process.is_empty() || process.contains('/') || process.contains('\\') {
            return Err(DeviceError::AppNotAllowed {
                process: "<invalid>".to_owned(),
            });
        }
        self.authorize_tool_impl(capability, Some(process))
    }

    fn authorize_tool_impl(
        &self,
        capability: DeviceCapability,
        target: Option<&str>,
    ) -> Result<(), DeviceError> {
        let settings = self.settings();
        if !settings.enabled {
            return Err(DeviceError::NotEnabled {
                toggle: "device.enabled".to_owned(),
            });
        }
        if !self.declared_capabilities().contains(&capability) {
            return Err(DeviceError::NotDeclared { capability });
        }
        if !settings.capabilities.contains(&capability) {
            return Err(DeviceError::NotEnabled {
                toggle: "device.capabilities".to_owned(),
            });
        }
        // 没有目标的能力才允许 Agent 直接要；`input` 必须带目标进程，
        // 否则就是"往当前焦点里打"，不是"操作某个应用"。
        match target {
            None if matches!(
                capability,
                DeviceCapability::Screen | DeviceCapability::Ocr | DeviceCapability::Clipboard
            ) => {}
            None => {
                return Err(DeviceError::AppNotAllowed {
                    process: "<none>".to_owned(),
                });
            }
            Some(process) if capability == DeviceCapability::Input => {
                if !host_ceiling_allows(&settings.allowed_apps, process) {
                    return Err(DeviceError::AppNotAllowed {
                        process: process.to_owned(),
                    });
                }
            }
            Some(process) => {
                return Err(DeviceError::AppNotAllowed {
                    process: process.to_owned(),
                });
            }
        }

        let now = self.clock.now();
        // 取**一条**可用会话并记住它是谁的：审计表的 `bot_id` 不可空
        // （`device_audit` 外键指 `bots.id`），而"这条 Agent 调用是按谁的授权放行的"
        // 恰好是有用的记录 —— 比编一个空值更诚实。按 `BotId` 排序取第一条，
        // 让同一次调用的审计在多次运行间稳定。
        let (granted_by, saw_capability_session) = {
            let sessions = self.sessions_read();
            let mut candidates = Vec::new();
            let mut saw_capability_session = false;
            for (bot_id, session) in sessions.iter() {
                if !session.state.is_live()
                    || !session.sub.contains(&capability)
                    || now >= session.deadline
                {
                    continue;
                }
                saw_capability_session = true;
                if target.is_some_and(|process| !session.allows_process(process)) {
                    continue;
                }
                candidates.push(*bot_id);
            }
            candidates.sort();
            (candidates.first().copied(), saw_capability_session)
        };
        let Some(bot_id) = granted_by else {
            // 有会话、但目标不在它的白名单里：报"应用不允许"，别让用户去重开授权。
            if let Some(process) = target.filter(|_| saw_capability_session) {
                return Err(DeviceError::AppNotAllowed {
                    process: process.to_owned(),
                });
            }
            return Err(DeviceError::NotGranted { capability });
        };

        // 限速排在授权之后：被拒的调用不该占配额，也不该把"没授权"报成
        // `HBOT_DEVICE_RATE_LIMITED`（前者要用户去授权，后者等一秒就好——指引相反）。
        // 被限速的这一次同样不写审计：审计表记的是"放行了什么"。
        self.rate.admit(capability, std::time::Instant::now())?;

        // **也要吃会话的动作配额**：`maxActionsPerSession` 是用户在授权对话框里买下的量，
        // Agent 与 bot 代码共用同一次会话就该共用同一个计数。少了这一句，一个 `while`
        // 循环里的 Agent 能一直读到会话到期，而 bot 代码早就被 `take_action` 拦住了。
        {
            let mut sessions = self.sessions_write();
            if let Some(session) = sessions.get_mut(&bot_id) {
                session.take_action()?;
            }
        }

        // 审计记 actor=`agent_tool`；有目标时记进程名，没有目标时为空。
        append_audit(
            &self.store,
            &bot_id,
            DeviceActor::AgentTool,
            capability.as_str(),
            target,
            "ok",
            now,
        );
        Ok(())
    }
}
