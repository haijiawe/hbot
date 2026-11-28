use super::*;

// ---------------------------------------------------------------- 输入：桌面与白名单

/// 读当前**输入桌面**的名字（`Default` / `Winlogon` …）。拿不到返回 `None`。
///
/// 锁屏时输入桌面换成 `Winlogon`，安全桌面（UAC 提权框）同理；这两种情况下注入会被系统
/// 静默丢弃，所以必须提前拒绝（`docs/09` §4.3 第 1/2 条）。
pub(super) fn input_desktop_name() -> Option<String> {
    // SAFETY: 请求 `DESKTOP_READOBJECTS` 只读权限；返回空指针表示当前没有可访问的输入桌面。
    let desktop = unsafe { OpenInputDesktop(0, 0, DESKTOP_READOBJECTS) };
    if desktop.is_null() {
        return None;
    }
    let mut buffer = [0u16; 256];
    let mut needed: u32 = 0;
    // SAFETY: `desktop` 有效；缓冲区是栈上 `[u16; 256]`，长度按字节给出；
    // `UOI_NAME` 只读地写入桌面名（UTF-16，含结尾 NUL）。
    let queried = unsafe {
        GetUserObjectInformationW(
            desktop,
            UOI_NAME,
            buffer.as_mut_ptr().cast(),
            (buffer.len() * std::mem::size_of::<u16>()) as u32,
            &mut needed,
        )
    };
    // SAFETY: `desktop` 由 `OpenInputDesktop` 取得且非空，只关一次。
    unsafe { CloseDesktop(desktop) };
    if queried == 0 {
        return None;
    }
    let units = (needed as usize / std::mem::size_of::<u16>()).min(buffer.len());
    let end = buffer
        .iter()
        .position(|&unit| unit == 0)
        .unwrap_or(units)
        .min(units);
    Some(String::from_utf16_lossy(&buffer[..end]))
}

/// 确认当前输入桌面是 `Default`，否则拒绝注入。
pub(super) fn ensure_default_input_desktop() -> Result<(), DeviceError> {
    bump();
    let name = input_desktop_name();
    match name.as_deref() {
        Some(name) if name.eq_ignore_ascii_case("default") => Ok(()),
        Some(name) => {
            tracing::warn!(desktop = %name, "注入被拒：输入桌面不是 Default");
            Err(DeviceError::HostLimit {
                detail: "锁屏或安全桌面，拒绝注入".to_string(),
            })
        }
        None => {
            tracing::warn!("注入被拒：OpenInputDesktop 取不到输入桌面");
            Err(DeviceError::HostLimit {
                detail: "锁屏或安全桌面，拒绝注入".to_string(),
            })
        }
    }
}

/// 取某个进程的映像名（小写 basename）。取不到返回 `None`。
///
/// 用 `PROCESS_QUERY_LIMITED_INFORMATION`（而不是 `PROCESS_QUERY_INFORMATION`）：
/// 前者在 Vista+ 上对"同级别或更低完整性"的进程就够用，且**不要求** `SeDebugPrivilege`。
/// 提权进程仍然可能被拒绝 —— 那就返回 `None`，调用方当成"不在白名单里"。
pub(super) fn process_name_of_pid(pid: u32) -> Option<String> {
    // SAFETY: 只请求查询权限；返回空指针表示没权限或进程已退出。
    let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if handle.is_null() {
        return None;
    }
    // 32768 个 UTF-16 码元是 `MAX_PATH` 放宽后的常见上限；`QueryFullProcessImageNameW`
    // 会在缓冲区不够时把大小写成需要的长度并返回失败，这里当作"取不到"。
    let mut buffer = vec![0u16; 32_768];
    let mut size = buffer.len() as u32;
    // SAFETY: `handle` 有效；缓冲区足够长；`dwFlags = 0` 表示要 Win32 路径格式。
    let queried = unsafe { QueryFullProcessImageNameW(handle, 0, buffer.as_mut_ptr(), &mut size) };
    // SAFETY: `handle` 由 `OpenProcess` 取得且非空，只关一次。
    unsafe { CloseHandle(handle) };
    if queried == 0 || size == 0 {
        return None;
    }
    let path = String::from_utf16_lossy(&buffer[..size as usize]);
    let name = process_name(&path);
    if name.is_empty() { None } else { Some(name) }
}

/// 前台窗口所属进程的映像名（小写）。取不到返回 `None`。
pub(super) fn foreground_process_name() -> Option<String> {
    bump();
    // SAFETY: 无参数，返回前台窗口句柄（可能为空）。
    let hwnd: HWND = unsafe { GetForegroundWindow() };
    if hwnd.is_null() {
        return None;
    }
    let mut pid: u32 = 0;
    // SAFETY: `hwnd` 有效；`&mut pid` 指向栈上有效内存。
    unsafe { GetWindowThreadProcessId(hwnd, &mut pid) };
    if pid == 0 {
        return None;
    }
    process_name_of_pid(pid)
}

// ---------------------------------------------------------------- 输入：虚拟键与坐标

/// 单键动作里的修饰键名 → 虚拟键码。
///
/// `parse_combo` 把 `ctrl`/`shift` 当修饰符，不接受"只按一个修饰键"；
/// 但游戏里按住 Shift 跑、按住 Ctrl 蹲是常见动作，所以 `KeyDown`/`KeyUp`
/// 单独处理这几个名字。
pub(super) fn key_name_virtual_key(key: &str) -> Option<VIRTUAL_KEY> {
    match key.trim().to_ascii_lowercase().as_str() {
        "ctrl" | "control" => Some(VK_CONTROL),
        "shift" => Some(VK_SHIFT),
        "alt" | "menu" => Some(VK_MENU),
        "win" | "meta" | "super" => Some(VK_LWIN),
        _ => None,
    }
}

/// 把 `InputAction::Combo` 里的键名映射成虚拟键码，外加"是否需要 Shift"。
///
/// 字母/数字直接用自己的 ASCII 值（Windows 的 `VK_*` 对 A–Z、0–9 正好等于大写字母与数字的
/// 编码）；其它字符查 `VkKeyScanW` —— 那是**当前键盘布局**的权威答案，打不出来的字符
/// 会返回 -1，此时明确失败而不是注入一个猜的键。
pub(super) fn virtual_key_of(key: ComboKey) -> Result<(VIRTUAL_KEY, bool), DeviceError> {
    let plain = match key {
        ComboKey::Enter => Some(VK_RETURN),
        ComboKey::Tab => Some(VK_TAB),
        ComboKey::Escape => Some(VK_ESCAPE),
        ComboKey::Space => Some(VK_SPACE),
        ComboKey::Left => Some(VK_LEFT),
        ComboKey::Up => Some(VK_UP),
        ComboKey::Right => Some(VK_RIGHT),
        ComboKey::Down => Some(VK_DOWN),
        ComboKey::Function(number) => Some(VK_F1 + VIRTUAL_KEY::from(number) - 1),
        ComboKey::Char(character) => {
            if character.is_ascii_alphabetic() {
                return Ok((character.to_ascii_uppercase() as VIRTUAL_KEY, false));
            }
            if character.is_ascii_digit() {
                return Ok((character as VIRTUAL_KEY, false));
            }
            if u32::from(character) > u32::from(u16::MAX) {
                return Err(DeviceError::Failed {
                    message: format!(
                        "`{character}` 超出 BMP，键盘无法直接注入（纯文本请用 InputAction::Text）"
                    ),
                });
            }
            // 只有真去问布局才算"碰了 Win32"：上面的字母/数字/超 BMP 分支都是纯查表，
            // 记在这里而不是函数开头，否则 `combo_keys_map_to_their_virtual_key_codes`
            // 那条纯查表的用例也会把进程级计数器抬 6。
            bump();
            // SAFETY: 纯查询当前键盘布局，不改变任何状态。
            let scan = unsafe { VkKeyScanW(character as u16) };
            if scan == -1 {
                return Err(DeviceError::Failed {
                    message: format!(
                        "当前键盘布局打不出 `{character}`（组合键只能注入能映射到虚拟键的字符，纯文本请用 InputAction::Text）"
                    ),
                });
            }
            let scan = scan as u16;
            // 高字节是修饰位：0x01 Shift、0x02 Ctrl、0x04 Alt。
            if scan & 0x06 != 0 {
                return Err(DeviceError::Failed {
                    message: format!(
                        "`{character}` 需要 Ctrl/Alt（AltGr）才能打出，本后端的组合键不支持这种字符"
                    ),
                });
            }
            let virtual_key = scan & 0x00FF;
            if virtual_key == 0 {
                return Err(DeviceError::Failed {
                    message: format!("`{character}` 映射到的虚拟键码是 0，拒绝注入"),
                });
            }
            return Ok((virtual_key, scan & 0x01 != 0));
        }
    };
    match plain {
        Some(virtual_key) => Ok((virtual_key, false)),
        // 不可达：上面的 match 覆盖了所有变体。留着是为了将来加变体时编译器能提醒。
        None => Err(DeviceError::Failed {
            message: "这个键没有对应的虚拟键码".to_string(),
        }),
    }
}

/// 修饰键 → 虚拟键码。
pub(super) fn modifier_virtual_key(modifier: ComboModifier) -> VIRTUAL_KEY {
    match modifier {
        ComboModifier::Ctrl => VK_CONTROL,
        ComboModifier::Alt => VK_MENU,
        ComboModifier::Shift => VK_SHIFT,
        ComboModifier::Win => VK_LWIN,
    }
}

/// 虚拟桌面的原点与尺寸（物理像素）。
///
/// 多显示器时原点可能是负数（主屏左边的副屏），所以必须用 `SM_*VIRTUALSCREEN`
/// 而不是 `SM_CXSCREEN`（`docs/09` §6.4）。
pub(super) fn virtual_screen_bounds() -> Result<(i32, i32, i32, i32), DeviceError> {
    // SAFETY: 纯查询。
    let (origin_x, origin_y, width, height) = unsafe {
        (
            GetSystemMetrics(SM_XVIRTUALSCREEN),
            GetSystemMetrics(SM_YVIRTUALSCREEN),
            GetSystemMetrics(SM_CXVIRTUALSCREEN),
            GetSystemMetrics(SM_CYVIRTUALSCREEN),
        )
    };
    if width <= 0 || height <= 0 {
        return Err(DeviceError::Failed {
            message: format!("虚拟桌面尺寸非法（{width}×{height}）：可能没有可交互桌面"),
        });
    }
    Ok((origin_x, origin_y, width, height))
}

/// 把物理像素坐标映射成 `SendInput` 的绝对坐标（0..=65535）。
///
/// 公式是 `(坐标 - 虚拟桌面原点) * 65535 / (尺寸 - 1)`：`MOUSEEVENTF_ABSOLUTE` 的坐标系是
/// **归一化到 0..65535 的整个虚拟桌面**，不是像素。用 `i64` 做中间运算避免 `1920 * 65535`
/// 在 `i32` 上溢出（那是 1.25 亿，早就爆了）。
///
/// 超出虚拟桌面的坐标夹到边界：宁可点屏幕边缘，也不要让乘法溢出成一个离谱的位置。
pub(super) fn absolute_mouse_coords(
    x: i32,
    y: i32,
    origin_x: i32,
    origin_y: i32,
    width: i32,
    height: i32,
) -> (i32, i32) {
    fn normalize(value: i32, origin: i32, extent: i32) -> i32 {
        let span = i64::from(extent) - 1;
        if span <= 0 {
            return 0;
        }
        let relative = i64::from(value) - i64::from(origin);
        let scaled = relative * 65_535 / span;
        scaled.clamp(0, 65_535) as i32
    }
    (
        normalize(x, origin_x, width),
        normalize(y, origin_y, height),
    )
}

/// 鼠标按键 → (按下 flag, 抬起 flag)。
pub(super) fn mouse_button_flags(button: MouseButton) -> (u32, u32) {
    match button {
        MouseButton::Left => (MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP),
        MouseButton::Right => (MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP),
        MouseButton::Middle => (MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP),
    }
}

/// 造一个全零的 `INPUT` 数组（`windows-sys` 的 `INPUT` 没实现 `Default`）。
pub(super) fn zeroed_inputs<const N: usize>() -> [INPUT; N] {
    // SAFETY: `INPUT` 及其联合体成员都是 POD（`repr(C)`，无指针所有权语义），
    // 全零是合法位模式；`r#type = 0`（`INPUT_MOUSE`）与全零的联合体成员互相一致。
    unsafe { std::mem::zeroed() }
}

/// 造一个键盘事件。
pub(super) fn keyboard_input(
    virtual_key: VIRTUAL_KEY,
    scan: u16,
    flags: KEYBD_EVENT_FLAGS,
) -> INPUT {
    let mut input: INPUT = zeroed_inputs::<1>()[0];
    input.r#type = INPUT_KEYBOARD;
    // 写联合体成员是安全操作；不变量是"成员的 名字与 `r#type` 对应"，所以两者紧挨着写。
    input.Anonymous.ki = KEYBDINPUT {
        wVk: virtual_key,
        wScan: scan,
        dwFlags: flags,
        time: 0,
        dwExtraInfo: 0,
    };
    input
}

/// 送一批输入事件，并校验**全部**送进去了。
///
/// `SendInput` 返回实际插入输入队列的事件数；被 UIPI 拦住时是 0。部分成功也算失败：
/// 半按下的组合键会让目标应用停在奇怪的状态（比如 Ctrl 按住了没抬起）。
pub(super) fn send_inputs(inputs: &[INPUT], action: &str) -> Result<(), DeviceError> {
    if inputs.is_empty() {
        return Ok(());
    }
    bump();
    // SAFETY: `inputs.as_ptr()` 指向长度为 `len` 的有效数组，`cbSize` 用
    // `size_of::<INPUT>()` 正好是该结构的实际大小（`SendInput` 会校验这个值）。
    let sent = unsafe {
        SendInput(
            inputs.len() as u32,
            inputs.as_ptr(),
            std::mem::size_of::<INPUT>() as i32,
        )
    };
    if sent as usize != inputs.len() {
        return Err(DeviceError::Failed {
            message: format!(
                "SendInput 只送进了 {sent}/{} 个事件（{action}）；目标进程可能完整性更高（UIPI：提权窗口、UAC 对话框、任务管理器一律点不动），本后端不尝试 UIAccess 绕过",
                inputs.len()
            ),
        });
    }
    Ok(())
}
