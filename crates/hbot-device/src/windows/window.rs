use super::*;

// ---------------------------------------------------------------- 按窗口 OCR 的窗口查找

/// 按窗口 OCR 时"可读窗口"的判据，四条（顺序就是筛选顺序，全部必须满足）：
///
/// 1. `IsWindowVisible` —— 不可见的窗口没有屏幕内容可抓；
/// 2. `IsIconic` 为假 —— **最小化**的窗口要么抓出来是黑块，要么抓到的是任务栏按钮那一小块，
///    与其给模型一张错图，不如说"现在没有可读的窗口"；
/// 3. 标题非空 —— 无标题窗口基本是消息窗口、IME 候选框、托盘宿主这类，它们的"内容"不是用户
///    想读的界面；
/// 4. 进程映像名（小写，`QueryFullProcessImageNameW` → [`process_name`]）与请求**不区分大小写**
///    地相等。
///
/// **多块匹配时的次序**：先看 `GetForegroundWindow`，它是就选它（用户正在看的那个窗口最可能
/// 是他要的）；否则取 `EnumWindows` 的**第一个**命中 —— `EnumWindows` 按 Z 序**从上到下**
/// 枚举，所以第一个就是"最上面那个"。
///
/// 与 [`enum_window_proc`] 的一处**故意不同**：这里**不跳过本进程的窗口**。`windows()` 跳过
/// 自己的窗口是为了别让模型点到自己；OCR 是只读的，没有回环风险，而且进程读自己的窗口是
/// 测试"按窗口 OCR 全链路"的唯一可行做法（测试进程必须能读到它自己建的窗口）。
pub(super) fn find_window_for_process(process: &str) -> Option<HWND> {
    // 只比映像名：调用方可能传 `C:\Windows\notepad.exe`，也可能传 `notepad.exe`。
    let wanted = process_name(process);
    if wanted.is_empty() {
        return None;
    }

    // 1) 前台窗口优先。
    // SAFETY: 无参数，返回前台窗口句柄（可能为空）。
    let foreground = unsafe { GetForegroundWindow() };
    if !foreground.is_null() && window_matches_process(foreground, &wanted) {
        return Some(foreground);
    }

    // 2) 否则 Z 序最前（`EnumWindows` 从上到下）。
    let mut search = WindowSearch {
        wanted,
        found: None,
    };
    // SAFETY: `EnumWindows` 同步调用回调；`&mut search` 在调用期间有效，回调不保存这个指针。
    unsafe {
        EnumWindows(
            Some(find_window_proc),
            &mut search as *mut WindowSearch as LPARAM,
        )
    };
    search.found
}

/// [`find_window_for_process`] 用到的枚举上下文。
pub(super) struct WindowSearch {
    /// 已经过 [`process_name`] 归一化（小写）的映像名。
    wanted: String,
    /// 第一个命中的窗口（Z 序最上面那个）。
    found: Option<HWND>,
}

/// 单个窗口是否满足"可读窗口"的四条判据（见 [`find_window_for_process`]）。
pub(super) fn window_matches_process(hwnd: HWND, wanted: &str) -> bool {
    // SAFETY: `hwnd` 由调用方保证来自系统枚举或 `GetForegroundWindow`。
    if unsafe { IsWindowVisible(hwnd) } == 0 || unsafe { IsIconic(hwnd) } != 0 {
        return false;
    }
    if window_title(hwnd).is_empty() {
        return false;
    }
    // SAFETY: `hwnd` 同上；`&mut pid` 指向栈上变量。
    let mut pid: u32 = 0;
    unsafe { GetWindowThreadProcessId(hwnd, &mut pid) };
    if pid == 0 {
        return false;
    }
    process_name_of_pid(pid).is_some_and(|name| name.eq_ignore_ascii_case(wanted))
}

/// `EnumWindows` 回调：找第一个满足判据的窗口，找到就返回 `0`（FALSE）**停止枚举**。
///
/// SAFETY: 契约要求 `lparam` 是调用方传的 `&mut WindowSearch`，回调期间有效。
unsafe extern "system" fn find_window_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
    // SAFETY: 见本函数的契约。
    let search = unsafe { &mut *(lparam as *mut WindowSearch) };
    if search.found.is_some() {
        // 停下来：Z 序第一个命中就是"最上面那个"，再往后只会更靠下。
        return 0;
    }
    // SAFETY: `hwnd` 由系统给出。
    if window_matches_process(hwnd, &search.wanted) {
        search.found = Some(hwnd);
        return 0;
    }
    1
}

// ---------------------------------------------------------------- 窗口枚举

/// `EnumWindows` 回调之间共享的可变状态。
pub(super) struct EnumContext {
    windows: Vec<WindowInfo>,
    own_pid: u32,
    foreground: HWND,
    truncated: bool,
}

/// `EnumWindows` 回调：把"人眼看得见的顶层窗口"收进 `context.windows`。
///
/// 过滤顺序都是先便宜后贵（`IsWindowVisible` 最便宜，查进程名最贵）。
///
/// # Safety
///
/// `lparam` 必须是 `EnumWindows` 调用方传进来的、指向一个存活 `EnumContext` 的指针；
/// 回调不保存它，只在本同步调用期间使用。
unsafe extern "system" fn enum_window_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
    // SAFETY: 见本函数的文档 —— 指针来自同步调用期间的 `&mut EnumContext`。
    let context = unsafe { &mut *(lparam as *mut EnumContext) };
    if context.windows.len() >= MAX_WINDOWS {
        context.truncated = true;
        // 返回 0 = 停止枚举。
        return 0;
    }
    // SAFETY: 每个调用都只查询传入句柄的属性，失败返回 0。
    unsafe {
        if IsWindowVisible(hwnd) == 0 {
            return 1;
        }
        if IsIconic(hwnd) != 0 {
            return 1;
        }
    }
    // SAFETY: 同上，只查询。
    let ex_style = unsafe { GetWindowLongPtrW(hwnd, GWL_EXSTYLE) } as u32;
    if ex_style & WS_EX_TOOLWINDOW != 0 {
        // 工具窗口（输入法候选框、托盘辅助窗口）不是"用户眼里的窗口"。
        return 1;
    }
    let mut pid: u32 = 0;
    // SAFETY: `&mut pid` 指向栈上有效内存。
    unsafe { GetWindowThreadProcessId(hwnd, &mut pid) };
    if pid == 0 || pid == context.own_pid {
        // 自己（宿主/面板）不该出现在可操作窗口列表里：模型点自己的窗口是死循环。
        return 1;
    }
    // 取不到进程名的窗口直接丢弃：白名单按进程名匹配，留着它也无法被授权。
    let Some(process) = process_name_of_pid(pid) else {
        return 1;
    };
    context.windows.push(WindowInfo {
        id: hwnd as usize as u64,
        title: window_title(hwnd),
        process,
        focused: hwnd == context.foreground,
    });
    1
}

/// 取窗口标题（不含结尾 NUL）。取不到返回空串 —— 有些窗口确实没有标题。
pub(super) fn window_title(hwnd: HWND) -> String {
    // SAFETY: 只查询；返回不含 NUL 的长度。
    let length = unsafe { GetWindowTextLengthW(hwnd) };
    if length <= 0 {
        return String::new();
    }
    // 长度可能在我们读之前变长，多留一个位置放 NUL。
    let mut buffer = vec![0u16; length as usize + 1];
    // SAFETY: 缓冲区长度为 `buffer.len()`，`GetWindowTextW` 最多写这么多码元。
    let copied = unsafe { GetWindowTextW(hwnd, buffer.as_mut_ptr(), buffer.len() as i32) };
    if copied <= 0 {
        return String::new();
    }
    String::from_utf16_lossy(&buffer[..copied as usize])
}

pub(super) fn enumerate_windows() -> Result<Vec<WindowInfo>, DeviceError> {
    let mut context = EnumContext {
        windows: Vec::new(),
        // SAFETY: GetCurrentProcessId 无参数、无副作用。
        own_pid: unsafe { GetCurrentProcessId() },
        // SAFETY: GetForegroundWindow 无参数，返回可能为空的前台窗口句柄。
        foreground: unsafe { GetForegroundWindow() },
        truncated: false,
    };
    // SAFETY: `EnumWindows` 是同步的，回调在此期间持有 `context` 的可变借用；
    // 我们把 `&mut context` 转成 `LPARAM`（isize）传进去，回调里再转回来。
    // 回调只在本次调用内被调用，且不保存这个指针。
    let ok = unsafe {
        EnumWindows(
            Some(enum_window_proc),
            &mut context as *mut EnumContext as LPARAM,
        )
    };
    if ok == 0 && !context.truncated {
        return Err(DeviceError::Failed {
            message: "EnumWindows 失败：取不到窗口列表".to_string(),
        });
    }
    if context.truncated {
        tracing::warn!(
            limit = MAX_WINDOWS,
            "可见窗口超过上限，只返回前 {MAX_WINDOWS} 个"
        );
    }
    Ok(context.windows)
}
