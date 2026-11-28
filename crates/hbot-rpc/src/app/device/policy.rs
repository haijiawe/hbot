use std::collections::BTreeSet;

use hbot_core::device::{DeviceCapability, DeviceError};

use super::{DeviceRegistry, DeviceSettings, capabilities};

impl DeviceRegistry {
    /// 读当前项目的 `hbot.json`，取 `permissions.device.sub`。
    ///
    /// 读不到（没开项目 / 没清单 / 清单坏了 / 没写 `permissions.device`）一律当**没声明**：
    /// 闸门的方向只能是"证明声明过才放行"，不能因为文件读不出来就放行。
    ///
    /// 读取本身在 [`capabilities::declared_at`]：能力声明层（`CapabilityGate`）与本登记表
    /// 问的是同一个问题，必须同一份实现（两份会打架，见
    /// `docs/09-device-capability.md` §4.1 与 §4.4 的判定表）。
    pub(crate) fn declared_capabilities(&self) -> BTreeSet<DeviceCapability> {
        let root = self.project_root_read().clone();
        let Some(root) = root else {
            return BTreeSet::new();
        };
        capabilities::declared_at(&root)
    }

    /// 生效子能力 = 清单声明 ∩ 宿主设置 ∩ 本次请求；空集 → `-32002`。
    pub(super) fn effective_sub(
        &self,
        settings: &DeviceSettings,
        requested: &BTreeSet<DeviceCapability>,
    ) -> Result<BTreeSet<DeviceCapability>, hbot_core::HbotError> {
        if !settings.enabled {
            return Err(invalid(DeviceError::NotEnabled {
                toggle: "device.enabled".to_owned(),
            }));
        }
        let declared = self.declared_capabilities();
        let effective: BTreeSet<DeviceCapability> = requested
            .intersection(&declared)
            .filter(|capability| settings.capabilities.contains(capability))
            .copied()
            .collect();
        if !effective.is_empty() {
            return Ok(effective);
        }
        // 三个集合里至少一个为空/不相交。把三边都写出来，用户才知道该改哪儿。
        let detail = match requested.iter().next().copied() {
            None => "请求里没有子能力".to_owned(),
            Some(capability) if declared.is_empty() => {
                DeviceError::NotDeclared { capability }.to_string()
            }
            Some(_) => format!(
                "请求 [{}] ∩ 清单声明 [{}] ∩ 宿主设置 [{}] 为空集，请检查 hbot.json 的 \
                 permissions.device.sub 与 device.json 的 device.capabilities",
                names(requested.iter().copied()),
                names(declared.iter().copied()),
                names(settings.capabilities.iter().copied()),
            ),
        };
        Err(hbot_core::HbotError::invalid(format!(
            "没有可生效的设备子能力：{detail}"
        )))
    }

    /// 生效应用白名单 = 请求 ∩ 宿主上限；**宿主上限为空集时视为"没有设上限"**。
    ///
    /// 为什么这里与 [`Self::effective_sub`] 的空集语义相反：
    ///
    /// - `device.capabilities` 是"这台机器开不开这类能力"，空集是**安全的默认**（全拒），
    ///   因为能力一旦开了一类就是整类可用。
    /// - `device.allowedApps` 是**上限**而不是开关：真正的白名单是用户在授权对话框里
    ///   这一次点出来的那一份（`device_grant` 的 `allowedApps`，必填且非空）。
    ///   若把"宿主没写上限"也解释成全拒，则用户必须在两个文件里各抄一遍同一份应用名
    ///   才能用一次输入——那不是安全，是让人放弃配置，最后把整份名单写宽。
    ///
    /// 所以：宿主写了上限就当硬上限（求交集，交集为空直接 `-32002`）；没写就只受会话约束。
    /// 闸门侧（[`Self::authorize`]）用的是同一个 [`host_ceiling_allows`]，两处不会打架。
    pub(super) fn effective_apps(
        &self,
        settings: &DeviceSettings,
        requested: Vec<String>,
        needs_apps: bool,
    ) -> Result<Vec<String>, hbot_core::HbotError> {
        let requested = normalize_apps(requested);
        if !needs_apps {
            // 只截屏 / 只用剪贴板：没有"操作哪个应用"这回事，空表是正常状态而不是缺口。
            // 若这里也要求非空，则一个只截图的 bot 必须凭空编一个进程名才能开会话。
            return Ok(requested);
        }
        let declared = self.declared_apps();
        let ceiling = normalize_apps(settings.allowed_apps.clone());
        // 三边求交：清单**提议**（这个 bot 想控制哪些应用）、宿主设置**允许的**上限、
        // 本次请求（用户此刻点头的那几个）。任一边是空的，结论就是"没有可生效的应用"。
        let effective: Vec<String> = requested
            .iter()
            .filter(|app| declared.contains(app))
            .filter(|app| ceiling.is_empty() || ceiling.contains(app))
            .cloned()
            .collect();
        if !effective.is_empty() {
            return Ok(effective);
        }
        Err(hbot_core::HbotError::invalid(format!(
            "没有可生效的应用白名单：请求 [{}] ∩ 清单声明 permissions.device.apps [{}] ∩ \
             宿主设置 device.allowedApps [{}] 为空集",
            requested.join(", "),
            declared.join(", "),
            if ceiling.is_empty() {
                "（未设上限）".to_owned()
            } else {
                ceiling.join(", ")
            },
        )))
    }

    /// 清单里的应用白名单（`permissions.device.apps`），已归一化。
    ///
    /// 与 `declared_capabilities` 同源同口径：读不到清单就是空表（= 什么都没提议）。
    /// 这份名单还会通过 `Sandbox::set_device_apps` 交给设备后端做第二道检查，
    /// 因为后端的 `input` 也有一个 `allowed_apps` 参数（见 `hbot_core::DeviceBackend`）。
    pub fn declared_apps(&self) -> Vec<String> {
        let root = self.project_root_read().clone();
        let Some(root) = root else {
            return Vec::new();
        };
        match hbot_code::manifest::load(&root) {
            Ok(manifest) => manifest
                .permissions
                .device
                .map(|device| normalize_apps(device.apps))
                .unwrap_or_default(),
            Err(error) => {
                tracing::debug!(
                    root = %root.display(),
                    %error,
                    "读不到项目清单，设备应用白名单按未声明处理"
                );
                Vec::new()
            }
        }
    }

    /// 生效时长：缺省取设置的 `defaultMinutes`，超上限截到 `maxMinutes` 并 `warn`。
    pub(super) fn effective_minutes(&self, settings: &DeviceSettings, minutes: Option<u32>) -> u32 {
        let requested = minutes.unwrap_or(settings.default_minutes);
        if requested == 0 {
            tracing::warn!("device_grant 的 minutes=0 会让会话立刻到期，按 1 分钟开");
            return 1;
        }
        if requested > settings.max_minutes {
            // 善意超限：用户想开久一点。这里**收紧**到上限（不是放宽、也不是拒绝），
            // 与"静默放宽安全"是相反方向；真正该拒绝的是空交集（见 Self::effective_sub）。
            tracing::warn!(
                requested,
                limit = settings.max_minutes,
                "device_grant 的 minutes 超过宿主上限，按上限生效"
            );
            return settings.max_minutes;
        }
        requested
    }
}

/// 宿主级应用上限的判断：**空表 = 没有设上限**（见 [`DeviceRegistry::effective_apps`]）。
///
/// 与 [`LiveSession::allows_process`] 的区别：那个空表 = 全拒（会话白名单是用户点出来的，
/// 没点就是没授）；这里空表 = 不设限（宿主没写上限不该把整条链路掐死）。
pub(super) fn host_ceiling_allows(ceiling: &[String], process: &str) -> bool {
    if ceiling.is_empty() {
        return true;
    }
    let process = process.trim().to_ascii_lowercase();
    ceiling
        .iter()
        .any(|app| app.trim().to_ascii_lowercase() == process)
}

/// 白名单归一化：去空白、转小写、去重，保持首次出现的顺序。
///
/// `DeviceStatus::allowed_apps` 的契约是"映像名，小写"，而闸门比较是大小写不敏感的：
/// 这里统一成小写，等于让"库里存的东西"和"文档写的形状"一致，省掉后来人的一次困惑。
pub(super) fn normalize_apps(apps: Vec<String>) -> Vec<String> {
    let mut out: Vec<String> = Vec::with_capacity(apps.len());
    for app in apps {
        let app = app.trim().to_ascii_lowercase();
        if app.is_empty() || out.contains(&app) {
            continue;
        }
        out.push(app);
    }
    out
}

/// `-32002`：参数/前置条件不满足（未启用、清单没声明、交集为空）。
fn invalid(error: DeviceError) -> hbot_core::HbotError {
    hbot_core::HbotError::invalid(error.to_string())
}

/// 把一组子能力拼成 `screen, input` 这样的可读列表（错误文案用）。
pub(super) fn names(capabilities: impl Iterator<Item = DeviceCapability>) -> String {
    capabilities
        .map(|capability| capability.as_str())
        .collect::<Vec<_>>()
        .join(", ")
}
