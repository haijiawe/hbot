use std::sync::{Arc, Weak};

use hbot_core::device::{
    DeviceActor, DeviceCapability, DeviceError, DeviceGate, DeviceSessionState, DeviceTarget,
};
use hbot_core::{BotId, EventSink};

use crate::dto::{DeviceStatus, Event};

use super::DeviceRegistry;
use super::grants::{append_audit, target_process};
use super::policy::host_ceiling_allows;

impl DeviceRegistry {
    /// 造一个闸门（`Weak` 指回自己）。
    ///
    /// 消费方（下一单元的 `sandbox_handler` 注入）只需要 `Arc<dyn DeviceGate>`；
    /// 登记表已经没了的时候放行是绝对不行的，所以退回 [`DeviceError::Failed`]（拒绝）。
    pub fn gate(self: &Arc<Self>) -> Arc<dyn DeviceGate> {
        Arc::new(RegistryGate {
            registry: Arc::downgrade(self),
        })
    }

    /// 闸门的唯一判据（顺序即 §4 的三道闸 + 会话 + 目标）。
    ///
    /// 顺序是有意的：先"宿主总开关"（最便宜、最全局），再"清单声明"（读文件），
    /// 再"宿主点名开的子能力"，最后才是"这一会话"。这样任何一个"未启用"都回它自己的
    /// toggle 名，用户照着提示改一处就能修好，而不是笼统的 `not granted`。
    pub(crate) fn authorize(
        &self,
        bot_id: &BotId,
        capability: DeviceCapability,
        target: &DeviceTarget,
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

        let now = self.clock.now();
        let decision = {
            let mut sessions = self.sessions_write();
            let Some(session) = sessions.get_mut(bot_id) else {
                return Err(DeviceError::NotGranted { capability });
            };
            if !session.state.is_live() || !session.sub.contains(&capability) {
                return Err(DeviceError::NotGranted { capability });
            }
            if now >= session.deadline {
                // tick 还没扫到：就地收尾。写库失败也照样拒绝
                // （宁可拒，不能因为库写不进去就放行）。
                if let Err(error) = self.store.end_live_device_sessions(
                    bot_id,
                    DeviceSessionState::Expired.as_str(),
                    now.unix_millis(),
                ) {
                    tracing::warn!(
                        bot = %bot_id,
                        %error,
                        "设备会话到期收尾写库失败（仍然按已到期拒绝）"
                    );
                }
                session.state = DeviceSessionState::Expired;
                GateDecision::Expired(session.status(bot_id, now))
            } else {
                match target {
                    // `input`/`window` 必须带窗口目标：没有进程名的输入注入等于"往当前焦点里打"，
                    // 那是全局控制，不是"操作某个应用"。宁可拒。
                    DeviceTarget::None
                        if !matches!(
                            capability,
                            DeviceCapability::Screen | DeviceCapability::Clipboard
                        ) =>
                    {
                        return Err(DeviceError::AppNotAllowed {
                            process: "<none>".to_owned(),
                        });
                    }
                    DeviceTarget::None => {}
                    DeviceTarget::Window { process }
                        if !session.allows_process(process)
                            || !host_ceiling_allows(&settings.allowed_apps, process) =>
                    {
                        return Err(DeviceError::AppNotAllowed {
                            process: process.clone(),
                        });
                    }
                    DeviceTarget::Window { .. } => {}
                }
                session.take_action()?;
                GateDecision::Allowed(target_process(target).map(str::to_owned))
            }
        };

        match decision {
            GateDecision::Expired(status) => {
                self.events.emit(Event::DeviceStatus { status });
                Err(DeviceError::Expired)
            }
            GateDecision::Allowed(process) => {
                // 审计在锁外写：一条审计写不进去不该把注入路径串行化。
                append_audit(
                    &self.store,
                    bot_id,
                    DeviceActor::BotCode,
                    capability.as_str(),
                    process.as_deref(),
                    "ok",
                    now,
                );
                Ok(())
            }
        }
    }
}

/// 闸门在某次 `authorize` 里得出的结论（锁内算，锁外执行副作用）。
enum GateDecision {
    /// 已就地收尾成 `expired`，要把这个状态广播出去。
    Expired(DeviceStatus),
    /// 放行；带目标进程名（审计用）。
    Allowed(Option<String>),
}

/// 注入给沙箱的闸门实现：只持 [`Weak`]，绝不延长登记表的寿命。
struct RegistryGate {
    registry: Weak<DeviceRegistry>,
}

impl DeviceGate for RegistryGate {
    fn authorize(
        &self,
        bot_id: &BotId,
        capability: DeviceCapability,
        target: &DeviceTarget,
    ) -> Result<(), DeviceError> {
        let Some(registry) = self.registry.upgrade() else {
            // 宿主已经开始关停了：任何设备动作都不该再动。
            return Err(DeviceError::Failed {
                message: "设备登记表已随宿主关闭而释放".to_owned(),
            });
        };
        registry.authorize(bot_id, capability, target)
    }
}
