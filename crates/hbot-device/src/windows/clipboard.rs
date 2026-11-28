use super::*;

pub(super) fn handle(op: &ClipboardOp) -> Result<ClipboardValue, DeviceError> {
    let _session = open_clipboard()?;
    match op {
        ClipboardOp::Read => read_clipboard_text(),
        ClipboardOp::Write { text } => write_clipboard_text(text),
    }
}

// ---------------------------------------------------------------- 剪贴板

/// 打开的剪贴板会话。`Drop` 负责 `CloseClipboard`。
///
/// 剪贴板是**进程级独占**的（同一时刻只能有一个窗口拿着它），所以任何提前返回的路径都必须
/// 还回去，否则整个系统的复制粘贴会卡住 —— 用户能立刻感觉到。
pub(super) struct ClipboardSession;

impl Drop for ClipboardSession {
    fn drop(&mut self) {
        // SAFETY: 只有 `open_clipboard` 成功后才构造 `ClipboardSession`，所以这里
        // 一定持有剪贴板且只关一次。
        unsafe { CloseClipboard() };
    }
}

/// 打开剪贴板（最多重试 [`CLIPBOARD_OPEN_ATTEMPTS`] 次）。
pub(super) fn open_clipboard() -> Result<ClipboardSession, DeviceError> {
    for attempt in 0..CLIPBOARD_OPEN_ATTEMPTS {
        // SAFETY: `NULL` 表示"没有特定窗口拥有它"（用完由当前线程的 `CloseClipboard` 归还）。
        if unsafe { OpenClipboard(ptr::null_mut()) } != 0 {
            return Ok(ClipboardSession);
        }
        let is_last = attempt + 1 == CLIPBOARD_OPEN_ATTEMPTS;
        if !is_last {
            std::thread::sleep(CLIPBOARD_OPEN_RETRY_DELAY);
        }
    }
    Err(DeviceError::Failed {
        message: format!(
            "OpenClipboard 试了 {CLIPBOARD_OPEN_ATTEMPTS} 次都失败：通常是别的进程正拿着剪贴板（Explorer/Office/输入法很常见），等一会儿再试"
        ),
    })
}

/// 读 `CF_UNICODETEXT`。**空剪贴板返回空字符串**，不是错误。
pub(super) fn read_clipboard_text() -> Result<ClipboardValue, DeviceError> {
    // SAFETY: 剪贴板由 `ClipboardSession` 持有；`CF_UNICODETEXT` 的类型是 `u16`，
    // 本函数要转换的正是 `u32` 参数。
    let handle: HANDLE = unsafe { GetClipboardData(CF_UNICODETEXT as u32) };
    if handle.is_null() {
        // 剪贴板里没有文本（或者是空的）：这是正常状态，不是失败。
        return Ok(ClipboardValue {
            text: String::new(),
        });
    }
    // SAFETY: `handle` 是剪贴板持有的内存句柄（可能用 `GMEM_MOVEABLE` 分配），
    // 必须先 `GlobalLock` 才能读；解锁后指针失效，所以下面只在这一段里用。
    let pointer = unsafe { GlobalLock(handle) } as *const u16;
    if pointer.is_null() {
        return Err(DeviceError::Failed {
            message: "GlobalLock 失败：剪贴板里的文本句柄锁定不了".to_string(),
        });
    }
    let mut units: Vec<u16> = Vec::new();
    let mut truncated = false;
    // SAFETY: 从 `pointer` 起逐码元读到 NUL；上限 `MAX_CLIPBOARD_UNITS` 防止脏数据
    // 让我们越过分配边界（这里假设剪贴板数据以 NUL 结尾 —— `CF_UNICODETEXT` 要求如此）。
    unsafe {
        for index in 0..MAX_CLIPBOARD_UNITS {
            let unit = *pointer.add(index);
            if unit == 0 {
                break;
            }
            if index + 1 == MAX_CLIPBOARD_UNITS {
                truncated = true;
            }
            units.push(unit);
        }
        GlobalUnlock(handle);
    }
    if truncated {
        tracing::warn!(limit = MAX_CLIPBOARD_UNITS, "剪贴板文本超过上限，已截断");
    }
    Ok(ClipboardValue {
        text: String::from_utf16_lossy(&units),
    })
}

/// 写 `CF_UNICODETEXT`。
///
/// # 所有权：`SetClipboardData` 成功之后**绝对不要再 `GlobalFree`**
///
/// 这是剪贴板最常见的崩溃/泄漏点：`SetClipboardData` 成功意味着**系统接管了这块内存**
/// 的所有权，它会在下一次 `EmptyClipboard` 或进程退出时释放。我们再释放一次就是双重释放
/// （堆损坏，症状是几天后莫名其妙的崩溃）。
///
/// 反过来，`SetClipboardData` **失败**时所有权仍在我们手里，必须自己 `GlobalFree`，
/// 否则每失败一次泄漏一份文本。
pub(super) fn write_clipboard_text(text: &str) -> Result<ClipboardValue, DeviceError> {
    let units: Vec<u16> = text.encode_utf16().collect();
    // SAFETY: 剪贴板由 `ClipboardSession` 持有；清空是写入的前置条件
    // （不清空的话格式列表里旧数据还在，粘贴行为会打架）。
    if unsafe { EmptyClipboard() } == 0 {
        return Err(DeviceError::Failed {
            message: "EmptyClipboard 失败：剪贴板可能刚被别的进程抢走了".to_string(),
        });
    }

    let bytes = (units.len() + 1) * std::mem::size_of::<u16>();
    // SAFETY: `GMEM_MOVEABLE` 是剪贴板要求的分配方式（系统要靠移动句柄管理内存）。
    let handle = unsafe { GlobalAlloc(GMEM_MOVEABLE, bytes) };
    if handle.is_null() {
        return Err(DeviceError::Failed {
            message: format!("GlobalAlloc 失败：分配 {bytes} 字节给剪贴板时内存不足"),
        });
    }
    // SAFETY: `handle` 刚分配成功、大小至少 `bytes`；写入 `units` 与结尾的 NUL。
    let pointer = unsafe { GlobalLock(handle) } as *mut u16;
    if pointer.is_null() {
        // SAFETY: 分配成功但锁定失败，所有权仍在我们手里。
        unsafe { GlobalFree(handle) };
        return Err(DeviceError::Failed {
            message: "GlobalLock 失败：刚分配的剪贴板内存锁定不了".to_string(),
        });
    }
    // SAFETY: 目标缓冲区有 `bytes` 字节 = `units.len()+1` 个码元，源有 `units.len()` 个。
    unsafe {
        std::ptr::copy_nonoverlapping(units.as_ptr(), pointer, units.len());
        *pointer.add(units.len()) = 0;
        GlobalUnlock(handle);
    }

    // SAFETY: 剪贴板由 `ClipboardSession` 持有；`handle` 是刚写好的全局内存。
    let stored = unsafe { SetClipboardData(CF_UNICODETEXT as u32, handle) };
    if stored.is_null() {
        // 失败：所有权还在我们手里，必须自己释放（否则泄漏）。
        // SAFETY: `handle` 仍然有效且未被系统接管。
        unsafe { GlobalFree(handle) };
        return Err(DeviceError::Failed {
            message: "SetClipboardData 失败：系统拒绝了这块内存（可能刚被别的进程抢走剪贴板）"
                .to_string(),
        });
    }
    // 成功：**不要** `GlobalFree(handle)` —— 所有权已经转移给系统，由它在下一次
    // `EmptyClipboard` 时释放。见本函数文档。

    Ok(ClipboardValue {
        text: text.to_string(),
    })
}
