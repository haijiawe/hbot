//! Windows 实现：**PrintWindow/BitBlt 截图、SendInput 注入、EnumWindows 枚举、剪贴板读写**。
//!
//! 设计选型与真实代价写在 crate 文档（[`crate`]）里，这里只记"为什么这么写"以及坑。
//!
//! # 为什么截图用 `PrintWindow` 而不是 DXGI Desktop Duplication
//!
//! `docs/09` §6.1 列了三个候选（BitBlt+PrintWindow / Windows.Graphics.Capture / DXGI
//! Desktop Duplication），明确说"先做实测成本最低的那个"。`PrintWindow` 无新依赖、
//! 代码量小、能只抓**单个窗口**；代价是**独占全屏 DirectX / DRM 内容可能全黑**（已知限制，
//! 不是 bug）。DXGI 要自己管 D3D11 设备、输出复制、每次分辨率变化重建，代码量是这个的数倍，
//! 而窄版的出口标准只是"链路能通"。
//!
//! 抓窗口失败（`GetForegroundWindow` 为空、`GetWindowRect` 失败、`PrintWindow` 返回 0）
//! 时退化成**主显示器整屏 `BitBlt`** —— 保证"至少有一张图"，同时 `tracing::debug` 记下原因。
//!
//! # 为什么所有句柄都用 RAII 包着
//!
//! GDI 对象泄漏到一定数量（每进程默认 10000 个）会让**整个进程**的 `CreateDIBSection`
//! 开始失败，而且表现成"截图突然坏了"，极难归因。所以 HDC/HBITMAP 一律进 [`Surface`]，
//! 失败路径也走 `Drop`。
//!
//! # 输入路径的三道闸（顺序不可调换）
//!
//! 1. **空白名单 = 全拒**，且必须在**任何 Win32 调用之前**返回（单测钉住了这条：
//!    `empty_allow_list_is_rejected_before_any_win32_call`）；
//! 2. **锁屏/安全桌面**：`OpenInputDesktop` 拿到的桌面名不是 `Default` 就拒绝；
//! 3. **前台进程白名单**：拿不到进程名也拒绝（取不到就说明可能是提权进程）。
//!
//! 三道都过之后才碰 `SendInput`。`SendInput` 只送进一部分事件也当失败（不重试：UIPI 拦住的
//! 重试一万次也一样，反而让"按了一半"的状态更难收拾）。
//!
//! # DPI：实测数字、声明前后各是什么，以及本 crate 做不到什么
//!
//! 这一节回答那个反复被问的问题："声明 Per-Monitor V2 之后，`GetMonitorInfoW` 的
//! `rcMonitor` 是物理像素还是逻辑像素？`CreateDCW` 抓到的位图尺寸等于 `rcMonitor` 吗？"
//!
//! **先给结论，再给数字。**
//!
//! * 进程是 **DPI-Unaware**（没有 manifest、也没调运行时 API）时，系统对**本进程**虚拟化：
//!   `rcMonitor` 是逻辑像素（`物理 / 缩放比`），`CreateDCW(szDevice)` 建出来的 DC 也被钉成
//!   `LOGPIXELSX = 96`，`BitBlt` 抓出来的位图与 `rcMonitor` **一样大**（也一起被虚拟化）。
//!   所以"截图宽高 = rcMonitor 宽高"这条**恒成立**，但两个都不是物理像素 —— 在 150% 缩放下
//!   1920 宽的屏会报 1280、抓出 1280；把这张 1280 宽的图按 1280 归一化去点 1920 宽的物理屏，
//!   点就落在 `x * 1920/1280 = 1.5x` 的位置。**上一批 `device-win2` 的跨屏点击偏差就是这个。**
//! * 进程是 **Per-Monitor V2** 时，`rcMonitor` 是**物理像素**，`GetDeviceCaps(DESKTOPHORZRES)`
//!   与它相等，`CreateDCW` 抓到的位图也等于它 —— 三者对齐，归一化坐标与像素坐标是同一个东西。
//!
//! 本机实测（Windows 11 26300，笔记本单屏 1920×1080）**100% 缩放**：
//!
//! | 量 | 声明前（DPI-Unaware） | 声明后（Per-Monitor V2） |
//! |---|---|---|
//! | GetDpiForSystem() | 96 | 96 |
//! | GetDpiForMonitor(MDT_EFFECTIVE_DPI) | 96 | 96 |
//! | rcMonitor | 1920×1080 | 1920×1080 |
//! | GetDeviceCaps(DESKTOPHORZRES/VERTRES) | 1920×1080 | 1920×1080 |
//! | GetDeviceCaps(LOGPIXELSX) | 96 | 96 |
//! | 截图位图 | 1920×1080 | 1920×1080 |
//!
//! **这张表不能证明虚拟化存在 —— 它证明的是本机 100% 缩放，所以没有虚拟化可做。** 上表
//! 四个尺寸在两种档位下全等，正是「100% 缩放下两种档位等价」的实证。
//!
//! 同一台机器**同一会话里缩放到 150%** 之后（2026-11-21 实测，远程会话把逻辑分辨率
//! 降到 1280×720），同一支测试打出来的表是：
//!
//! | 量 | 声明前（DPI-Unaware） | 声明后（Per-Monitor V2） |
//! |---|---|---|
//! | GetDpiForSystem() | 96 | 144 |
//! | GetDpiForMonitor(MDT_EFFECTIVE_DPI) | 96 | 144 |
//! | rcMonitor | 1280×720 | 1920×1080 |
//! | GetDeviceCaps(DESKTOPHORZRES/VERTRES) | 1920×1080 | 1920×1080 |
//! | GetDeviceCaps(LOGPIXELSX) | 96 | 144 |
//! | 截图位图 | 1280×720 | 1920×1080 |
//!
//! 这张表是虚拟化的直接证据：rcMonitor、DC 的 LOGPIXELSX、截图位图三者一起被钉成逻辑
//! 像素，物理尺寸（DESKTOPHORZRES）不受影响；声明成 PMv2 之后三者一起变成物理像素。
//! 它同时说明**「声明前后每屏 DPI 不变」是假的平台不变量**：不变只在 100% 缩放时成立。
//! 恒成立的是换算关系 逻辑尺寸 / 逻辑缩放 == 物理尺寸 / 真实缩放（见
//! tests/windows_dpi.rs 的断言），以及「PMv2 下 rcMonitor == 物理像素」。
//!
//! 复现命令（真机、无需 GUI）：`cargo test -p hbot-device --test windows_dpi -- --nocapture`
//! —— 它会把"声明前/声明后"两组数字打成表，并断言每块屏的 `scale_percent > 0`、
//! `dpi_x`/`dpi_y` 在 96..=480、`display_metrics()` 与 `displays()` 一一对应；声明后
//! 再断言 DPI 只升不降、rcMonitor 满足 DPI 虚拟化的换算关系、且 PMv2 下 rcMonitor
//! 等于物理像素。
//!
//! ## 本 crate 做不到什么（别在这里想办法）
//!
//! 1. **装 manifest**：Per-Monitor V2 的首选声明方式是 PE manifest，那是**可执行文件**的
//!    资源，库改不了调用方的 exe；`hbot-device` 被 `hbot-rpc`/`hbot-cli`/`hbot-desktop`
//!    三方共用，给其中一个装都会污染另外两个。运行时 API 那半套也必须在**宿主的最早期**
//!    调用（窗口/WebView 创建之前），所以它属于壳 —— `crates/hbot-desktop/src/dpi.rs`。
//! 2. **替宿主声明**：库里调用 `SetProcessDpiAwarenessContext` 会让"谁改了我的进程"变成
//!    无法追查的隐式副作用（而且顺序取决于库的加载时机）。本 crate 只**读**当前档位的后果
//!    （[`crate::display_metrics`] 的 `size_delta()`），不改变它。
//! 3. **混合 DPI 下的跨屏拼图**：`screenshot(Some(i))` 每次只抓一块屏，跨屏拼图要调用方自己
//!    按 `DisplayInfo` 的 `(x, y, width, height)` 摆放；当两块屏缩放比不同时，**逻辑坐标与
//!    物理坐标没有统一的换算比**，任何"拼一张大图"的方案都得先选定基准坐标空间。本 crate
//!    不替调用方选（选错了比不拼更糟）。
//! 4. **WebView 内部**：Tauri 的 WebView2 有自己的 DPI 处理，本 crate 与壳的声明只影响
//!    Win32 这一侧（`rcMonitor`/截图/`SendInput` 的坐标）。WebView 里 CSS 像素与屏幕像素的
//!    换算由 WebView2 负责，不受这里影响。

use std::ffi::c_void;
use std::ptr;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use hbot_core::device::{
    ClipboardOp, ClipboardValue, DeviceBackend, DeviceCapabilityReport, DeviceError, DeviceTarget,
    InputAction, MouseButton, OcrRequest, OcrText, Screenshot, ScreenshotRequest, WindowCapture,
    WindowCaptureRequest, WindowInfo,
};
// WinRT（`Windows.Media.Ocr`）。**是 `windows` crate，不是 `windows-sys`**：后者只有裸 ABI
// 声明，没有 `OcrEngine` / `SoftwareBitmap` 这些投影出来的类型。
use windows::Graphics::Imaging::{BitmapAlphaMode, BitmapPixelFormat, SoftwareBitmap};
use windows::Media::Ocr::OcrEngine;
use windows::Storage::Streams::DataWriter;
use windows_sys::Win32::Foundation::{BOOL, CloseHandle, GlobalFree, HANDLE, HWND, LPARAM, RECT};
use windows_sys::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BitBlt, CreateCompatibleDC, CreateDCW, CreateDIBSection,
    DESKTOPHORZRES, DESKTOPVERTRES, DIB_RGB_COLORS, DeleteDC, DeleteObject, EnumDisplayMonitors,
    GetDC, GetDeviceCaps, GetMonitorInfoW, GetWindowDC, HBITMAP, HDC, HGDIOBJ, HMONITOR,
    LOGPIXELSX, MONITORINFO, MONITORINFOEXW, ReleaseDC, SRCCOPY, SelectObject,
};
use windows_sys::Win32::Storage::Xps::PrintWindow;
// WinRT 的异步对象要求线程先初始化公寓（`RoInitialize` 就是 COM 公寓初始化的薄封装）。
use windows_sys::Win32::System::Com::{
    CO_MTA_USAGE_COOKIE, COINIT_MULTITHREADED, CoIncrementMTAUsage, CoInitializeEx,
};
use windows_sys::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardData, OpenClipboard, SetClipboardData,
};
use windows_sys::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock};
use windows_sys::Win32::System::Ole::CF_UNICODETEXT;
use windows_sys::Win32::System::StationsAndDesktops::{
    CloseDesktop, DESKTOP_READOBJECTS, GetUserObjectInformationW, OpenInputDesktop, UOI_NAME,
};
use windows_sys::Win32::System::Threading::{
    GetCurrentProcessId, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use windows_sys::Win32::UI::HiDpi::{GetDpiForMonitor, GetDpiForSystem, MDT_EFFECTIVE_DPI};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    INPUT, INPUT_KEYBOARD, INPUT_MOUSE, KEYBD_EVENT_FLAGS, KEYBDINPUT, KEYEVENTF_KEYUP,
    KEYEVENTF_UNICODE, MOUSEEVENTF_ABSOLUTE, MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP,
    MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP, MOUSEEVENTF_MOVE, MOUSEEVENTF_RIGHTDOWN,
    MOUSEEVENTF_RIGHTUP, MOUSEEVENTF_WHEEL, MOUSEINPUT, SendInput, VIRTUAL_KEY, VK_CONTROL,
    VK_DOWN, VK_ESCAPE, VK_F1, VK_LEFT, VK_LWIN, VK_MENU, VK_RETURN, VK_RIGHT, VK_SHIFT, VK_SPACE,
    VK_TAB, VK_UP, VkKeyScanW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GWL_EXSTYLE, GetForegroundWindow, GetSystemMetrics, GetWindowLongPtrW,
    GetWindowRect, GetWindowTextLengthW, GetWindowTextW, GetWindowThreadProcessId, IsIconic,
    IsWindow, IsWindowVisible, MONITORINFOF_PRIMARY, PW_RENDERFULLCONTENT, SM_CXSCREEN,
    SM_CXVIRTUALSCREEN, SM_CYSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN,
    WS_EX_TOOLWINDOW,
};

use crate::{
    Combo, ComboKey, ComboModifier, DisplayInfo, DisplayMetrics, app_is_allowed, enforce_limit,
    parse_combo, png, process_name,
};

mod capture;
mod clipboard;
mod display;
mod input;
mod ocr;
mod window;

#[cfg(test)]
mod tests;

use capture::*;
use display::enumerate_displays;
use input::*;
use ocr::*;
use window::*;

/// 窗口枚举上限（`docs/09` §6.3：列表是给人/模型看的，几百个窗口没有意义）。
const MAX_WINDOWS: usize = 200;

/// 截图边长上限。超过它基本可以断定是显示器拓扑异常，而不是真有一块 6 万像素的屏。
const MAX_SCREENSHOT_DIMENSION: i32 = 16384;

/// 截图总像素上限（约 1 亿像素）。防止一个畸形 `GetWindowRect` 让我们尝试分配 20 GB。
const MAX_SCREENSHOT_PIXELS: u64 = 100_000_000;

/// 一次 `SendInput` 送多少个 UTF-16 码元（每个码元两个事件）。32 是个保守值：
/// 太大会让单个 `SendInput` 超过系统输入队列的处理速度，失败得毫无线索。
const TEXT_CHUNK_UNITS: usize = 32;

/// 读剪贴板时的码元上限（4 Mi 个 UTF-16 码元 ≈ 8 MB）。防止没有终止符的脏数据
/// 让我们扫到进程边界外。
const MAX_CLIPBOARD_UNITS: usize = 4 * 1024 * 1024;

/// `OpenClipboard` 的重试次数与间隔。
///
/// 剪贴板是**全系统共享**的单一资源，别的进程正拿着它（Explorer、Office、输入法都很常见）
/// 时 `OpenClipboard` 直接失败。这不是"设备不可用"，等 100ms 通常就好了，所以重试
/// 而不是立刻报错。
const CLIPBOARD_OPEN_ATTEMPTS: usize = 5;
const CLIPBOARD_OPEN_RETRY_DELAY: Duration = Duration::from_millis(20);

/// OCR 识别的等待上限。
///
/// `OcrEngine::RecognizeAsync` 是 WinRT 异步操作，本后端在**调用线程**上同步等它（trait 的契约
/// 是同步的，调用方负责 `spawn_blocking` 与超时）。1080p 整屏的识别实测在 100ms 量级，
/// 20 秒是"引擎卡死"和"机器很慢"之间的分界：超过它就别再假装还能出结果了。
const OCR_TIMEOUT: Duration = Duration::from_secs(20);

/// 轮询 `AsyncStatus` 的间隔。50ms 会让小图多睡几十毫秒，1ms 又白烧 CPU。
const OCR_POLL_INTERVAL: Duration = Duration::from_millis(5);

/// `Windows.Foundation.AsyncStatus::Started`。
///
/// `AsyncStatus` 在 `windows` 0.62 里的定义是 `pub struct AsyncStatus(pub i32)`（异步类型搬到了
/// 独立的 `windows-future` crate，那个 crate **没有**被 `windows` re-export，所以本文件不引用
/// 它的类型，只用 `.Status()` 拿到的值比较字段）。`Started=0 / Completed=1 / Canceled=2 / Error=3`。
const ASYNC_STATUS_STARTED: i32 = 0;

/// `CoInitializeEx` 在这个线程上已经初始化过（引用计数 +1，返回值是 S_FALSE 而不是 S_OK）。
const S_FALSE_HRESULT: i32 = 1;

/// `RPC_E_CHANGED_MODE`：当前线程已经在**另一个**公寓里（宿主是 STA 时很常见）。
///
/// 这不是"不能用 WinRT"—— 公寓已经存在，激活与轮询都不需要本线程待在自己的 MTA 里。
/// 代价是我们不能替宿主还任何引用（反正我们也从不 [`CoInitializeEx`] 的配对里还，
/// 见 [`APARTMENT`] 那段注释）。
const RPC_E_CHANGED_MODE: i32 = -2_147_417_850; // 0x80010106

/// OCR 引擎惰性探测结果：`Ok(())` = 本机能建出 `OcrEngine`（装了 OCR 语言包、会话没被限制），
/// `Err` 里是**人话原因**（含 `HRESULT`）。
///
/// 用 [`OnceLock`] 而不是每次现建：建引擎要扫一遍用户配置的语言列表，而 `capabilities()` 是
/// 面板/模型都会反复调的方法。缓存的是"能不能建"，不是引擎对象本身 —— 引擎对象不跨调用复用
/// （它不是 `Send`，而且识别一次性的比揣着一个对象更不容易踩公寓/线程问题）。
static OCR_ENGINE_PROBE: OnceLock<Result<(), String>> = OnceLock::new();

/// 测试用的"我们碰了几次 Win32"计数器。
///
/// 存在的唯一理由是需求里的那条断言：**`allowed_apps` 为空时一个 Win32 调用都不许有**。
/// 光看返回值不足以证明"提前返回了"（也可能是先查了桌面、查了前台进程、最后才拒绝），
/// 所以用一个计数器把它变成可观测的。
///
/// 这**不是**产品代码里的全局可变状态：`#[cfg(not(test))]` 分支里 [`bump`] 是空函数，
/// 计数器在正式构建里根本不存在。
///
/// **它是进程级的**：同一个测试二进制里任何一条真走 Win32 的用例（`input()` 路径上的
/// `ensure_default_input_desktop` / `foreground_process_name` / `send_inputs`，以及
/// `virtual_key_of` 里那次 `VkKeyScanW`）都会让它涨。所以断言只能比**增量**
/// （调用前后的差），不能比绝对值：2026-11-20 的 CI 上 `count() == 0` 就是这样红的
/// （并行跑到一半被别的用例抬到 6）。
mod win32_probe {
    #[cfg(test)]
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[cfg(test)]
    static WIN32_CALLS: AtomicUsize = AtomicUsize::new(0);

    /// 记一次"要走 Win32 的路径"。
    #[cfg(test)]
    pub(super) fn bump() {
        WIN32_CALLS.fetch_add(1, Ordering::Relaxed);
    }

    /// 正式构建：什么也不做（没有全局状态）。
    #[cfg(not(test))]
    pub(super) fn bump() {}

    #[cfg(test)]
    pub(super) fn count() -> usize {
        WIN32_CALLS.load(Ordering::Relaxed)
    }
}

use win32_probe::bump;

/// Windows 设备后端。
///
/// 零字段 —— 没有要维护的状态，所以：
///
/// - `Send + Sync` 是**自动**满足的（零字段结构体天然满足），**没有** `unsafe impl`；
/// - 没有全局可变状态，也没有懒加载的单例；
/// - 每次调用都重新探测（能力、前台窗口、桌面），因此"用户刚插上显示器""刚锁屏"
///   这类变化下一次调用就能看到，不需要重启。
///
/// 每次调用都重新探测是有意的：`docs/09` §4.3 要求后端每次都反映当前真实状态，
/// 缓存快照会让"一键撤销"只对下一次构造生效。
#[derive(Clone, Copy, Debug, Default)]
pub struct WindowsBackend;

impl WindowsBackend {
    /// 造一个后端。永不失败 —— 探测发生在 [`DeviceBackend::capabilities`]。
    pub fn new() -> Self {
        Self
    }

    /// 截图并编码成 PNG，然后按 `max_bytes` 检查（**不截断**）。
    ///
    /// `monitor` 的语义（见 [`DisplayInfo`] 与 crate 文档）：
    ///
    /// - `None` 是**旧路径**：先试 `PrintWindow` 抓前台窗口，失败退主屏 `BitBlt`。这是历史上
    ///   "快速看一眼当前在干什么"的语义，保持不动；
    /// - `Some(i)` 是**第 i 块显示器的整屏**（`Some(0)` = 主屏）：显式点名一块屏时不做
    ///   "前台窗口优先"，否则"截副屏"会变成"截主屏上那个窗口"，与参数承诺不符；
    /// - 不存在的序号返回 `HostLimit` 并列出可用数量，**绝不静默退回主屏** —— 静默给错显示器
    ///   会让模型对着错误的画面决策。
    fn capture(&self, request: &ScreenshotRequest) -> Result<Screenshot, DeviceError> {
        let displays = enumerate_displays()?;
        let monitor = request.monitor.unwrap_or(0);
        let Some(target) = displays.get(monitor as usize) else {
            return Err(DeviceError::HostLimit {
                detail: format!(
                    "显示器序号 {monitor} 不存在：本机只有 {} 块显示器（可用序号 0..={}，0 是主屏）",
                    displays.len(),
                    displays.len().saturating_sub(1)
                ),
            });
        };
        // `None`（没点名）= 旧路径"先试前台窗口，失败退主屏"；显式点名任一块屏（含 0）时
        // 抓那块屏的整屏 —— 参数已经说清是哪块屏，再掺"前台窗口优先"就与承诺不符。
        let frame = match request.monitor {
            None => capture_frame()?,
            Some(_) => blit_display(target)?.read_frame()?,
        };
        let encoded = png::encode_rgb(frame.width, frame.height, &frame.rgb)?;
        tracing::debug!(
            width = frame.width,
            height = frame.height,
            bytes = encoded.len(),
            monitor,
            device = %target.device,
            "截图完成"
        );
        let png = enforce_limit(encoded, request.max_bytes)?;
        Ok(Screenshot {
            width: frame.width,
            height: frame.height,
            png,
            monitor,
        })
    }

    /// 按窗口截图：句柄 → 位图 → PNG → 按 `max_bytes` 检查（**不截断**）。
    ///
    /// 复用 [`capture_window_for_ocr`]：那条路径已经处理了"`PrintWindow` 返回成功但位图
    /// 全零"这个实测坑，并有窗口 DC 的 `BitBlt` 退路。截图与 OCR 要的是同一份像素，
    /// 分成两份实现只会让其中一个先腐烂。
    ///
    /// 两条前置拒绝（都在抓图之前，且都报 `HostLimit` —— 调用方重试同样的句柄
    /// 也不会成功，补救动作是换句柄或先把窗口开出来）：
    ///
    /// 1. 句柄不存在（窗口已关闭）：报 `HostLimit` 并提示重新枚举；
    /// 2. 窗口最小化（`IsIconic`）：`GetWindowRect` 给的是 `-32000` 那一带的坐标，位图要么
    ///    全零要么是别的窗口的内容 —— 抓出来的东西与"这个窗口长什么样"无关。
    ///
    /// 抓到的位图**尺寸为 0**（窗口被折叠、客户区为空）同样拒绝：给一张 0×0 的 PNG
    /// 会让调用方以为成功。
    fn capture_window_frame(
        &self,
        request: &WindowCaptureRequest,
    ) -> Result<WindowCapture, DeviceError> {
        let hwnd: HWND = request.window as HWND;
        // SAFETY: 整数转句柄不做任何解引用；`IsWindow` / `IsIconic` 对任意句柄都安全
        // （包括伪造的、已销毁的），它们只读系统表并返回 0。
        if hwnd.is_null() || unsafe { IsWindow(hwnd) } == 0 {
            return Err(DeviceError::HostLimit {
                detail: format!(
                    "窗口句柄 {} 不存在或已经关闭：先调 ctx.device.windows() 拿当前句柄",
                    request.window
                ),
            });
        }
        // SAFETY: 同上，`IsIconic` 对任意句柄安全。
        if unsafe { IsIconic(hwnd) } != 0 {
            return Err(DeviceError::HostLimit {
                detail: format!(
                    "窗口 {} 已最小化：最小化窗口的矩形是 -32000 那一带的占位值，抓不到它的内容",
                    request.window
                ),
            });
        }

        let frame = capture_window_for_ocr(hwnd)?.read_frame()?;
        if frame.width == 0 || frame.height == 0 {
            return Err(DeviceError::Failed {
                message: format!(
                    "窗口 {} 的可视区域是 0×0（被折叠或没有客户区），没有可截的像素",
                    request.window
                ),
            });
        }
        let encoded = png::encode_rgb(frame.width, frame.height, &frame.rgb)?;
        tracing::debug!(
            width = frame.width,
            height = frame.height,
            bytes = encoded.len(),
            window = request.window,
            "按窗口截图完成"
        );
        let png = enforce_limit(encoded, request.max_bytes)?;
        Ok(WindowCapture {
            width: frame.width,
            height: frame.height,
            png,
            window: request.window,
        })
    }

    /// 抓目标区域 → WinRT OCR → 按 `max_chars` 截断。
    ///
    /// 两种目标：
    ///
    /// - [`DeviceTarget::None`]：主屏整屏（`BitBlt` 主屏 DC）；
    /// - [`DeviceTarget::Window{process}`]：那个进程的**一个可读窗口**（查找规则见
    ///   [`find_window_for_process`]），用 `PrintWindow` 抓它，失败退 `GetWindowDC` + `BitBlt`。
    ///
    /// **为什么读不到窗口返回 `AppNotAllowed{process}` 而不是 `HostLimit`**：`HostLimit` 的契约是
    /// "当前宿主没有这个能力"（Wayland、无头、无交互桌面），而这里能力是有的，只是**这个进程
    /// 此刻没有可读的窗口**（没启动 / 只有最小化或无标题窗口）—— 说成 `HostLimit` 会让调用方
    /// 永久放弃按窗口 OCR。`AppNotAllowed` 至少带上了**具体是哪个进程**，模型能据此换目标或提示
    /// 用户把窗口开出来。代价是它的展示文案（`DeviceError` 的 `Display`）写的是"不在白名单里"，
    /// 用在"没有窗口"这个场景上措辞不准 —— 这是已知文案债，改文案要改 `hbot-core`（另一个
    /// crate，不在本次范围内），先记在这里。
    ///
    /// 空字符串是**合法结果**（窗口里真没字），但"引擎没建出来"和"识别过程中出错"都是错误，
    /// 不会降级成空串 —— 把失败说成"没识别到字"会让调用方以为画面里真的没有字。
    fn recognize_text(&self, request: &OcrRequest) -> Result<OcrText, DeviceError> {
        let (width, height, bgra) = match &request.target {
            // 主屏整屏，不复用 `capture_frame()`：后者的首选是"前台窗口"（`PrintWindow`），
            // 那是**截图**语义。OCR 要的是屏幕上真显示的东西，用 `BitBlt` 主屏那份。
            DeviceTarget::None => blit_primary_screen()?.read_bgra()?,
            DeviceTarget::Window { process } => {
                let Some(hwnd) = find_window_for_process(process) else {
                    tracing::debug!(process, "这个进程没有可读的窗口");
                    return Err(DeviceError::AppNotAllowed {
                        process: process.clone(),
                    });
                };
                capture_window_for_ocr(hwnd)?.read_bgra()?
            }
        };
        let recognized = recognize_bgra(width, height, &bgra)?;
        tracing::debug!(
            width,
            height,
            chars = recognized.chars().count(),
            "OCR 完成"
        );
        Ok(truncate_ocr_text(recognized, request.max_chars))
    }

    /// 移动并点击（`MOUSEEVENTF_MOVE|ABSOLUTE` + down + up，**一次** `SendInput`）。
    ///
    /// 三个事件必须一次送进去：分三次调用的话，别的程序插进来的鼠标移动会让"按下"和
    /// "抬起"落在不同位置，用户看到的是拖拽。
    fn click(&self, x: i32, y: i32, button: MouseButton) -> Result<(), DeviceError> {
        let (origin_x, origin_y, width, height) = virtual_screen_bounds()?;
        let (normalized_x, normalized_y) =
            absolute_mouse_coords(x, y, origin_x, origin_y, width, height);
        let (down, up) = mouse_button_flags(button);
        let mut inputs: [INPUT; 3] = zeroed_inputs();
        // 写联合体成员本身是安全操作（读才需要 unsafe）；这里的不变量是"成员的 名字
        // 必须与 `r#type` 对应"，所以两者紧挨着写，别拆开。
        inputs[0].r#type = INPUT_MOUSE;
        inputs[0].Anonymous.mi = MOUSEINPUT {
            dx: normalized_x,
            dy: normalized_y,
            mouseData: 0,
            dwFlags: MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE,
            time: 0,
            dwExtraInfo: 0,
        };
        inputs[1].r#type = INPUT_MOUSE;
        inputs[1].Anonymous.mi = MOUSEINPUT {
            dx: normalized_x,
            dy: normalized_y,
            mouseData: 0,
            dwFlags: down,
            time: 0,
            dwExtraInfo: 0,
        };
        inputs[2].r#type = INPUT_MOUSE;
        inputs[2].Anonymous.mi = MOUSEINPUT {
            dx: normalized_x,
            dy: normalized_y,
            mouseData: 0,
            dwFlags: up,
            time: 0,
            dwExtraInfo: 0,
        };
        send_inputs(&inputs, "click")
    }

    /// 只移动，不按键。
    fn move_mouse(&self, x: i32, y: i32) -> Result<(), DeviceError> {
        let (origin_x, origin_y, width, height) = virtual_screen_bounds()?;
        let (normalized_x, normalized_y) =
            absolute_mouse_coords(x, y, origin_x, origin_y, width, height);
        let mut input: INPUT = zeroed_inputs::<1>()[0];
        input.r#type = INPUT_MOUSE;
        input.Anonymous.mi = MOUSEINPUT {
            dx: normalized_x,
            dy: normalized_y,
            mouseData: 0,
            dwFlags: MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE,
            time: 0,
            dwExtraInfo: 0,
        };
        send_inputs(&[input], "move")
    }

    /// 在当前位置按下或抬起一个鼠标键。
    fn mouse_button(&self, button: MouseButton, down: bool) -> Result<(), DeviceError> {
        let (down_flag, up_flag) = mouse_button_flags(button);
        let mut input: INPUT = zeroed_inputs::<1>()[0];
        input.r#type = INPUT_MOUSE;
        input.Anonymous.mi = MOUSEINPUT {
            dx: 0,
            dy: 0,
            mouseData: 0,
            dwFlags: if down { down_flag } else { up_flag },
            time: 0,
            dwExtraInfo: 0,
        };
        send_inputs(&[input], if down { "mouse_down" } else { "mouse_up" })
    }

    /// 滚轮；`notches` 为正向上、为负向下。Windows 的 `WHEEL_DELTA` 是 120。
    fn scroll(&self, notches: i32) -> Result<(), DeviceError> {
        let delta = notches.saturating_mul(120);
        let mut input: INPUT = zeroed_inputs::<1>()[0];
        input.r#type = INPUT_MOUSE;
        input.Anonymous.mi = MOUSEINPUT {
            dx: 0,
            dy: 0,
            mouseData: delta as u32,
            dwFlags: MOUSEEVENTF_WHEEL,
            time: 0,
            dwExtraInfo: 0,
        };
        send_inputs(&[input], "scroll")
    }

    /// 按下或抬起单键；修饰键（ctrl/shift/alt/win）按虚拟键直接发送。
    fn key_button(&self, key: &str, down: bool) -> Result<(), DeviceError> {
        let flags = if down { 0 } else { KEYEVENTF_KEYUP };
        if let Some(virtual_key) = key_name_virtual_key(key) {
            return send_inputs(
                &[keyboard_input(virtual_key, 0, flags)],
                if down { "key_down" } else { "key_up" },
            );
        }
        let combo = parse_combo(std::slice::from_ref(&key.to_owned()))?;
        if !combo.modifiers.is_empty() {
            return Err(DeviceError::Failed {
                message: "KeyDown/KeyUp 只接受单个键，组合键请用 Combo".to_owned(),
            });
        }
        let (virtual_key, needs_shift) = virtual_key_of(combo.key)?;
        if needs_shift {
            return Err(DeviceError::Failed {
                message: "这个字符需要 Shift，KeyDown/KeyUp 不支持；请用 Combo 或 Text".to_owned(),
            });
        }
        send_inputs(
            &[keyboard_input(virtual_key, 0, flags)],
            if down { "key_down" } else { "key_up" },
        )
    }

    /// 逐字符注入文本（`KEYEVENTF_UNICODE`），**不碰剪贴板**。
    ///
    /// 用 `KEYEVENTF_UNICODE` 而不是"找虚拟键"：后者要按键盘布局映射，中文/emoji/符号
    /// 各种布局下都对不上；UNICODE 路线是"直接告诉系统要打这个码元"，与布局无关。
    /// 代理对（emoji）按 UTF-16 码元逐半送出，Windows 会把它们合成一个字符。
    fn type_text(&self, text: &str) -> Result<(), DeviceError> {
        let units: Vec<u16> = text.encode_utf16().collect();
        if units.is_empty() {
            return Ok(());
        }
        for chunk in units.chunks(TEXT_CHUNK_UNITS) {
            let mut inputs: Vec<INPUT> = Vec::with_capacity(chunk.len() * 2);
            for &unit in chunk {
                inputs.push(keyboard_input(0, unit, KEYEVENTF_UNICODE));
                inputs.push(keyboard_input(0, unit, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP));
            }
            send_inputs(&inputs, "text")?;
        }
        Ok(())
    }

    /// 按下组合键：修饰键落下 → 目标键落下抬起 → 修饰键逆序抬起。
    fn press_combo(&self, combo: &Combo) -> Result<(), DeviceError> {
        let (virtual_key, needs_shift) = virtual_key_of(combo.key)?;
        let mut modifiers = combo.modifiers.clone();
        // 形如 `!` 的字符在多数布局上要 Shift 才打得出；用户没给 Shift 就替他补上，
        // 否则注入的是 `1` 而不是 `!`。
        if needs_shift && !modifiers.contains(&ComboModifier::Shift) {
            modifiers.push(ComboModifier::Shift);
        }
        let modifier_keys: Vec<VIRTUAL_KEY> = modifiers
            .iter()
            .map(|modifier| modifier_virtual_key(*modifier))
            .collect();
        let mut inputs: Vec<INPUT> = Vec::with_capacity(modifier_keys.len() * 2 + 2);
        for &key in &modifier_keys {
            inputs.push(keyboard_input(key, 0, 0));
        }
        inputs.push(keyboard_input(virtual_key, 0, 0));
        inputs.push(keyboard_input(virtual_key, 0, KEYEVENTF_KEYUP));
        // 逆序抬起：与按下顺序相反，避免残留修饰键（比如 Win 键卡住会把后续点击吃掉）。
        for &key in modifier_keys.iter().rev() {
            inputs.push(keyboard_input(key, 0, KEYEVENTF_KEYUP));
        }
        send_inputs(&inputs, "combo")
    }
}

impl DeviceBackend for WindowsBackend {
    fn capabilities(&self) -> DeviceCapabilityReport {
        // 屏幕：能拿到屏幕 DC 就认为能截图（真正的失败会以 `Failed` 出现）。
        // SAFETY: GetDC(NULL) 只查询整个屏幕的 DC，不接管所有权；下面配对 ReleaseDC。
        let screen_dc = unsafe { GetDC(ptr::null_mut()) };
        let screen = !screen_dc.is_null();
        if screen {
            // SAFETY: `screen_dc` 是刚由 `GetDC(NULL)` 取得、且非空的 DC；配对的
            // `ReleaseDC(NULL, …)` 是唯一合法的释放方式（不能用 `DeleteDC`）。
            unsafe { ReleaseDC(ptr::null_mut(), screen_dc) };
        }

        // 输入：当前输入桌面必须是 `Default`（锁屏 / 安全桌面时拿不到或不叫这个名字）。
        let desktop_name = input_desktop_name();
        let input = desktop_name
            .as_deref()
            .is_some_and(|name| name.eq_ignore_ascii_case("default"));

        // 窗口枚举与剪贴板没有"探测"这一步：前者最多返回空列表，后者失败会以
        // `Failed` 出现（探测剪贴板等于去抢一次全系统共享资源，不值得）。
        let window = true;
        let clipboard = true;

        // OCR 没有"每次调用现建引擎"的探测：`OcrEngine::TryCreateFromUserProfileLanguages`
        // 要扫一遍用户配置的语言，`capabilities()` 会被面板与模型反复调，所以探测结果缓存在
        // 一个 `OnceLock` 里（见 `ocr_engine_probe`）。
        let ocr = ocr_engine_probe().is_ok();

        // 显示器清单：**探测结果不是缓存**（刚插上/拔掉一块屏，下一次调用就能看到）。
        // 探测失败（无交互桌面）时是空清单，那时 `screen` 多半也已经是 `false`。
        let displays = enumerate_displays().unwrap_or_default();
        let display_note = if displays.is_empty() {
            "显示器清单为空：当前会话可能没有可交互桌面".to_string()
        } else {
            let list = displays
                .iter()
                .map(|item| {
                    format!(
                        "[{}] {} {}×{}{}",
                        item.index,
                        item.device,
                        item.width,
                        item.height,
                        if item.primary { "（主屏）" } else { "" }
                    )
                })
                .collect::<Vec<_>>()
                .join("，");
            format!(
                "显示器 {} 块，序号 0 是主屏（其余按虚拟桌面左上角排序）：{list}",
                displays.len()
            )
        };

        let mut notes: Vec<String> = Vec::new();
        if !screen {
            notes.push(
                "拿不到屏幕 DC：当前会话可能没有可交互桌面上（RDP 已断开 / 服务会话）".into(),
            );
        }
        if !input {
            notes.push("当前输入桌面不是 Default：锁屏或安全桌面期间拒绝注入".into());
        }
        notes.push(format!(
            "截图走 PrintWindow/BitBlt：独占全屏 DirectX 游戏、受 DRM 保护的内容可能全黑；\
             {display_note}；monitor 给序号时抓那块屏的整屏，None 时优先抓前台窗口"
        ));
        notes.push(
            "按窗口截图走 PrintWindow（失败或位图全零则退窗口 DC 的 BitBlt）：窗口须存在、\
             未最小化；独占全屏、受 DRM 保护的内容会抓不到（报 HBOT_DEVICE_FAILED 而不是给全黑图）"
                .into(),
        );
        notes.push("输入受 UIPI 限制：完整性级别更高的窗口（提权程序、UAC 对话框）无法注入".into());
        match ocr_engine_probe() {
            Ok(()) => {
                // 语言清单是"能不能认中文"的实测口径，直接写进 notes：模型看到 `zh-*`
                // 才知道可以读中文界面（只装英文包的机器上中文会识别成空串）。
                let languages = match available_ocr_languages() {
                    Ok(tags) if tags.is_empty() => "（空）".to_string(),
                    Ok(tags) => tags.join("、"),
                    Err(reason) => format!("（取不到：{reason}）"),
                };
                notes.push(format!(
                    "OCR 走 Windows.Media.Ocr：只识别系统已安装语言包的文字，本机已装：{languages}\
                     （中文/英文各要装对应语言包），图标、艺术字、旋转超 45° 的文字识别不了；\
                     支持主屏整屏（None）与按窗口（Window{{process}}：该进程有标题、可见、\
                     未最小化且 Z 序最前的窗口，前台窗口优先）"
                ));
            }
            Err(reason) => notes.push(format!("OCR 不可用：{reason}")),
        }

        // 按窗口截图与整屏截图共用同一条判据（都要一个可交互桌面 + 窗口渲染路径）：
        // 拿不到屏幕 DC 的会话同样抓不到窗口。
        DeviceCapabilityReport {
            screen,
            input,
            window,
            window_capture: screen,
            clipboard,
            ocr,
            detail: Some(notes.join("；")),
        }
    }

    fn screenshot(&self, request: &ScreenshotRequest) -> Result<Screenshot, DeviceError> {
        self.capture(request)
    }

    fn capture_window(&self, request: &WindowCaptureRequest) -> Result<WindowCapture, DeviceError> {
        self.capture_window_frame(request)
    }

    fn ocr(&self, request: &OcrRequest) -> Result<OcrText, DeviceError> {
        self.recognize_text(request)
    }

    fn input(&self, action: &InputAction, allowed_apps: &[String]) -> Result<(), DeviceError> {
        // 第 0 步：空名单 = 全拒。**必须在任何 Win32 调用之前**（`docs/09` §4.2）。
        // 理由不只是效率：空名单是"配置错了"，此时去查询桌面/进程只会产生一堆无关的
        // 错误信息，掩盖真正的原因。
        if allowed_apps.is_empty() {
            return Err(DeviceError::AppNotAllowed {
                process: "<empty list>".to_string(),
            });
        }

        // 第 1 步：锁屏 / 安全桌面。
        ensure_default_input_desktop()?;

        // 第 2 步：前台进程白名单。取不到进程名同样拒绝 —— "不知道是谁"不能当成"允许"。
        let Some(process) = foreground_process_name() else {
            return Err(DeviceError::AppNotAllowed {
                process: "<unknown>".to_string(),
            });
        };
        if !app_is_allowed(allowed_apps, &process) {
            return Err(DeviceError::AppNotAllowed { process });
        }

        // 第 3 步：动作分发。
        match action {
            InputAction::Click { x, y, button } => self.click(*x, *y, *button),
            InputAction::Text { text } => self.type_text(text),
            InputAction::Combo { keys } => {
                let combo = parse_combo(keys)?;
                self.press_combo(&combo)
            }
            InputAction::Move { x, y } => self.move_mouse(*x, *y),
            InputAction::MouseDown { button } => self.mouse_button(*button, true),
            InputAction::MouseUp { button } => self.mouse_button(*button, false),
            InputAction::Scroll { notches } => self.scroll(*notches),
            InputAction::KeyDown { key } => self.key_button(key, true),
            InputAction::KeyUp { key } => self.key_button(key, false),
        }
    }

    fn windows(&self) -> Result<Vec<WindowInfo>, DeviceError> {
        window::enumerate_windows()
    }

    fn clipboard(&self, op: &ClipboardOp) -> Result<ClipboardValue, DeviceError> {
        clipboard::handle(op)
    }
}
