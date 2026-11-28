use super::*;

// ---------------------------------------------------------------- 显示器清单

impl WindowsBackend {
    /// 本机显示器清单，按 [`DisplayInfo::index`] 排序（0 = 主屏，见 [`DisplayInfo`] 的说明）。
    ///
    /// 探测失败（当前会话没有可交互桌面）时返回空 `Vec`：这个函数的契约是"清单"，不是
    /// "诊断" —— 需要错误码的路径是 `screenshot`（它会区分 `Failed` 与 `HostLimit`）。
    pub fn displays() -> Vec<DisplayInfo> {
        match enumerate_displays() {
            Ok(displays) => displays,
            Err(error) => {
                tracing::debug!(error = %error, "枚举显示器失败，清单返回空");
                Vec::new()
            }
        }
    }

    /// 本机每块屏的 DPI / 缩放 / 虚拟化诊断指标（见 [`crate::DisplayMetrics`]）。
    ///
    /// 与 [`Self::displays`] 同一套枚举与排序（同一次 `EnumDisplayMonitors`、同样的三条
    /// 排序键），所以两个列表的下标是**一一对应**的；区别是这里额外量了每块屏的物理像素
    /// （`CreateDCW` + `GetDeviceCaps(DESKTOPHORZRES)`）与 DC 的 `LOGPIXELSX`。
    ///
    /// 探测失败时返回空 `Vec`（契约同 [`Self::displays`]：这是清单/诊断，不是错误码路径）。
    /// 单块屏拿不到 DC 或 DPI 时**不整体失败**，只退化成 `rcMonitor` 尺寸 / 进程 DPI 并留
    /// debug 日志 —— 一块屏量不准不该让整份诊断没有输出。
    pub fn display_metrics() -> Vec<DisplayMetrics> {
        match enumerate_monitor_facts() {
            Ok(facts) => facts
                .iter()
                .enumerate()
                .map(|(index, fact)| metrics_of(fact, index as u32))
                .collect(),
            Err(error) => {
                tracing::debug!(error = %error, "枚举显示器失败，诊断指标返回空");
                Vec::new()
            }
        }
    }

    /// 进程级 DPI（`GetDpiForSystem()`；100% = 96、150% = 144）。
    ///
    /// 这是**进程**的属性，与每块屏的 [`DisplayInfo::dpi_x`] 不同：DPI-Unaware 进程这里恒为
    /// 96，Per-Monitor V2 进程拿到主屏的有效 DPI。
    pub fn system_dpi() -> u32 {
        process_dpi()
    }
}

/// `EnumDisplayMonitors` 回调交回来的原始事实：`MONITORINFOEXW` 与它对应的 `HMONITOR`。
///
/// **为什么连 `HMONITOR` 一起留着**：`GetDpiForMonitor` 只认 `HMONITOR`，而 `MONITORINFOEXW`
/// 里没有句柄字段；排序又是按 `rcMonitor`/设备名做的，排完就找不到"哪块屏是哪个句柄"了。
/// 所以在回调里顺手把句柄存下来，排序时一起搬 —— 之后 `DisplayInfo`（加 DPI）与
/// `DisplayMetrics`（再加物理尺寸）都从同一份事实出，不会出现"清单和指标各枚举一次、
/// 序号对不上"的分叉。
pub(super) struct MonitorFacts {
    /// 系统给的显示器信息（`rcMonitor`、`dwFlags`、`szDevice`）。
    info: MONITORINFOEXW,
    /// 这块屏的句柄（`GetDpiForMonitor` 的入参）。
    monitor: HMONITOR,
}

impl MonitorFacts {
    /// 是不是主显示器。
    fn primary(&self) -> bool {
        self.info.monitorInfo.dwFlags & MONITORINFOF_PRIMARY != 0
    }

    /// `rcMonitor`（虚拟桌面坐标系；是否被虚拟化取决于进程 DPI 档位）。
    fn rect(&self) -> RECT {
        self.info.monitorInfo.rcMonitor
    }

    /// 设备名（`\\.\DISPLAY1`）。
    fn device(&self) -> String {
        device_name(&self.info.szDevice)
    }

    /// `rcMonitor` 的宽（负宽度按 0 处理：畸形拓扑不 panic）。
    fn width(&self) -> u32 {
        let rect = self.rect();
        rect.right.saturating_sub(rect.left).max(0) as u32
    }

    /// `rcMonitor` 的高。
    fn height(&self) -> u32 {
        let rect = self.rect();
        rect.bottom.saturating_sub(rect.top).max(0) as u32
    }
}

/// `EnumDisplayMonitors` 的回调：把每块屏的 `MONITORINFOEXW` + `HMONITOR` 收集起来。
///
/// 回调返回 `1`（TRUE）表示**继续枚举**；这里永远继续（过滤交给调用方，排序更与枚举顺序无关）。
///
/// SAFETY: 契约要求 `hwnd` 由系统给出、`lparam` 是调用方传的那个 `&mut Vec<MonitorFacts>`。
unsafe extern "system" fn monitor_enum_proc(
    monitor: HMONITOR,
    _dc: HDC,
    _rect: *mut RECT,
    lparam: LPARAM,
) -> BOOL {
    // SAFETY: `EnumDisplayMonitors` 是同步调用，`lparam` 指向调用栈上的 `Vec`，回调期间有效。
    let collected = unsafe { &mut *(lparam as *mut Vec<MonitorFacts>) };
    // SAFETY: `MONITORINFOEXW` 是 POD，全零合法；`cbSize` 必须写对，否则系统拒绝。
    let mut info: MONITORINFOEXW = unsafe { std::mem::zeroed() };
    info.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
    // SAFETY: `MONITORINFOEXW` 的第一个字段就是 `MONITORINFO`，`GetMonitorInfoW` 只写那一部分，
    // 所以把整个结构体的地址按 `*mut MONITORINFO` 传进去是合法的（`repr(C)` 保证布局）。
    let ok = unsafe {
        GetMonitorInfoW(
            monitor,
            &mut info as *mut MONITORINFOEXW as *mut MONITORINFO,
        )
    };
    if ok != 0 {
        collected.push(MonitorFacts { info, monitor });
    }
    1
}

/// 枚举显示器并给出**稳定的序号**，返回排好序的原始事实（[`MonitorFacts`]）。
///
/// 排序规则（三条，全部只看系统给的静态属性，不掺枚举顺序）：
///
/// 1. **主显示器排第一** —— `monitor: None` 的既有语义是"主屏"，让 `Some(0)` 与 `None`
///    指向同一块屏，向后兼容；
/// 2. 其余按 `rcMonitor` 左上角的 `(left, top)` 排 —— 也就是虚拟桌面上"从左到右、从上到下"，
///    这与用户在显示设置里看到的排布一致（副屏在主屏左边时是负坐标，自然排在最前）；
/// 3. 坐标完全相同（**克隆模式**：两块物理屏镜像同一个逻辑屏，`rcMonitor` 一模一样）时按
///    `szDevice` 字典序 —— 没有这一条，两块屏的相对次序就只能听枚举回调的（系统不保证）。
pub(super) fn enumerate_monitor_facts() -> Result<Vec<MonitorFacts>, DeviceError> {
    let mut collected: Vec<MonitorFacts> = Vec::new();
    // SAFETY: `EnumDisplayMonitors` 同步调用回调；`&mut collected` 在调用期间有效且
    // 回调不保存这个指针。`NULL` hdc + `NULL` 裁剪矩形 = 枚举全部显示器。
    let ok = unsafe {
        EnumDisplayMonitors(
            ptr::null_mut(),
            ptr::null(),
            Some(monitor_enum_proc),
            &mut collected as *mut Vec<MonitorFacts> as LPARAM,
        )
    };
    if ok == 0 {
        return Err(DeviceError::Failed {
            message: "EnumDisplayMonitors 失败：当前会话没有可用的显示（RDP 已断开 / 无交互桌面）"
                .to_string(),
        });
    }
    if collected.is_empty() {
        return Err(DeviceError::Failed {
            message: "EnumDisplayMonitors 成功但一块显示器都没枚举到".to_string(),
        });
    }

    collected.sort_by(|left, right| {
        // 1) 主屏优先（`false < true`，所以用 `b` 与 `a` 的 primary 比，让 true 排前面）。
        right
            .primary()
            .cmp(&left.primary())
            // 2) 虚拟桌面左上角，先左后上。
            .then_with(|| left.rect().left.cmp(&right.rect().left))
            .then_with(|| left.rect().top.cmp(&right.rect().top))
            // 3) 克隆模式下坐标相同，用设备名兜底，保证稳定。
            .then_with(|| left.device().cmp(&right.device()))
    });
    Ok(collected)
}

/// 枚举显示器并映射成 [`DisplayInfo`]（序号在排序后回填）。
pub(super) fn enumerate_displays() -> Result<Vec<DisplayInfo>, DeviceError> {
    let facts = enumerate_monitor_facts()?;
    Ok(facts
        .iter()
        .enumerate()
        .map(|(index, fact)| display_of(fact, index as u32))
        .collect())
}

/// 一块屏 → [`DisplayInfo`]（含这块屏的 DPI 与缩放比）。
pub(super) fn display_of(fact: &MonitorFacts, index: u32) -> DisplayInfo {
    let rect = fact.rect();
    let (dpi_x, dpi_y) = monitor_dpi(fact.monitor);
    DisplayInfo {
        index,
        primary: fact.primary(),
        device: fact.device(),
        x: rect.left,
        y: rect.top,
        width: fact.width(),
        height: fact.height(),
        dpi_x,
        dpi_y,
        scale_percent: scale_percent_of(dpi_x),
    }
}

/// 一块屏 → [`DisplayMetrics`]（在 [`display_of`] 之上再量物理像素与 DC 的 `LOGPIXELSX`）。
pub(super) fn metrics_of(fact: &MonitorFacts, index: u32) -> DisplayMetrics {
    let device = fact.device();
    let (dpi_x, dpi_y) = monitor_dpi(fact.monitor);
    let width = fact.width();
    let height = fact.height();
    let (physical_width, physical_height, dc_log_pixels_x) =
        physical_size_of(&device, width, height);
    DisplayMetrics {
        index,
        device,
        primary: fact.primary(),
        x: fact.rect().left,
        y: fact.rect().top,
        width,
        height,
        dpi_x,
        dpi_y,
        scale_percent: scale_percent_of(dpi_x),
        physical_width,
        physical_height,
        dc_log_pixels_x,
        system_dpi: process_dpi(),
    }
}

/// 量一块屏的物理像素宽高与 DC 的 `LOGPIXELSX`：`(宽, 高, log_pixels_x)`。
///
/// 数据源是 `CreateDCW(szDevice)` + `GetDeviceCaps`：
///
/// - `DESKTOPHORZRES`/`DESKTOPVERTRES`（118/117）是**设备**的像素数，也就是物理分辨率；
/// - `LOGPIXELSX`（88）是这块 DC 的逻辑 DPI —— DPI-Aware 进程拿到的是真值（150% = 144），
///   DPI-Unaware 进程被系统钉成 96。**这一项是虚拟化的直接证据**，比推算可靠。
///
/// 拿不到 DC / `GetDeviceCaps` 返回非正数时退化成 `rcMonitor` 的宽高（并留 debug 日志）：
/// 诊断 API 的契约是"永远给得出数字"，不是"拿不到就报错"。
pub(super) fn physical_size_of(
    device: &str,
    fallback_width: u32,
    fallback_height: u32,
) -> (u32, u32, u32) {
    let Ok(source) = SourceDc::device(device) else {
        // `SourceDc::device` 自己会给出 `CreateDCW 失败` 的错误文案；这里只记退化的后果。
        tracing::debug!(device, "拿不到显示器 DC，物理尺寸退化为 rcMonitor");
        return (fallback_width, fallback_height, 0);
    };
    // SAFETY: `source` 刚刚建成且尚未释放，`raw()` 给出的 DC 在 `release()` 之前一直有效；
    // `GetDeviceCaps` 只读这个 DC 的能力表，不改状态。
    let (horz, vert, log_pixels) = unsafe {
        (
            GetDeviceCaps(source.raw(), DESKTOPHORZRES as i32),
            GetDeviceCaps(source.raw(), DESKTOPVERTRES as i32),
            GetDeviceCaps(source.raw(), LOGPIXELSX as i32),
        )
    };
    // SAFETY: DC 由本函数创建、尚未释放，这里用完就还 —— 满足 `release` 的"只调用一次"契约。
    unsafe { source.release() };
    let positive = |value: i32, fallback: u32| {
        if value > 0 { value as u32 } else { fallback }
    };
    (
        positive(horz, fallback_width),
        positive(vert, fallback_height),
        positive(log_pixels, 0),
    )
}

/// 一块屏的有效 DPI `(横轴, 纵轴)`。
///
/// 首选 `GetDpiForMonitor(MDT_EFFECTIVE_DPI)`（Win8.1+，混合缩放时两块屏可以不同）；
/// 调用失败时退化到进程 DPI（`GetDpiForSystem`），再不行按 96 算 —— 退化的原因记在
/// `tracing::debug`，不静默编数字。
pub(super) fn monitor_dpi(monitor: HMONITOR) -> (u32, u32) {
    let mut dpi_x = 0u32;
    let mut dpi_y = 0u32;
    // SAFETY: `monitor` 来自 `EnumDisplayMonitors`（调用期间有效）；两个输出参数指向栈上
    // 的 `u32`，`GetDpiForMonitor` 只在成功时写它们。
    let hr = unsafe { GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y) };
    if hr >= 0 && dpi_x > 0 && dpi_y > 0 {
        return (dpi_x, dpi_y);
    }
    let fallback = process_dpi();
    tracing::debug!(
        hr,
        fallback,
        "GetDpiForMonitor 失败，每屏 DPI 退化为进程 DPI"
    );
    (fallback, fallback)
}

/// 进程级 DPI（`GetDpiForSystem()`）。
///
/// 老系统（Win10 1607 之前）没有这个 API，`windows-sys` 的静态导入会直接让进程加载失败 ——
/// 这不是本函数能兜的，本 crate 的目标就是 Windows 10/11（见 crate 文档的平台矩阵）。
/// 运行期返回 0（理论上不会）时按 96 算。
pub(super) fn process_dpi() -> u32 {
    // SAFETY: 无参数、无副作用，只读系统设置。
    let dpi = unsafe { GetDpiForSystem() };
    if dpi > 0 { dpi } else { 96 }
}

/// DPI → 缩放百分比（相对 96 的四舍五入）。
///
/// 96→100、120→125、144→150、168→175、192→200。用四舍五入而不是截断：Windows 的"自定义
/// 缩放"允许 10% 步进，截断会把 115% 报成 114%，看着像算错了。
pub(super) fn scale_percent_of(dpi: u32) -> u32 {
    if dpi == 0 {
        return 0;
    }
    ((u64::from(dpi) * 100 + 48) / 96) as u32
}

/// 把 `MONITORINFOEXW::szDevice`（UTF-16，未终止时也要能读）转成 `String`。
pub(super) fn device_name(raw: &[u16]) -> String {
    let end = raw.iter().position(|&unit| unit == 0).unwrap_or(raw.len());
    String::from_utf16_lossy(&raw[..end])
}
