use super::*;

// ---------------------------------------------------------------- 截图

/// 一张已解码的图像（RGB8，无 alpha）。
pub(super) struct Frame {
    pub(super) width: u32,
    pub(super) height: u32,
    pub(super) rgb: Vec<u8>,
}

/// 抓图用的**源 DC**，以及它的释放方式。
///
/// 三种 DC 的释放 API 不一样，混用会泄漏 GDI 对象（每进程上限 10000 个，泄漏到顶之后
/// 整个进程的 `CreateDIBSection` 开始失败，表现成"截图突然坏了"）：
///
/// - `GetDC(NULL)`（主屏）→ `ReleaseDC(NULL, dc)`；
/// - `CreateDCW(设备名)`（某块显示器）→ `DeleteDC(dc)`；
/// - `GetWindowDC(hwnd)`（单个窗口）→ `ReleaseDC(hwnd, dc)`。
///
/// 把"DC + 怎么还"绑在一起，是为了让 [`Surface`] 的 `Drop` 不可能还错。
pub(super) enum SourceDc {
    /// `GetDC(NULL)`：只覆盖**主显示器**。
    Screen(HDC),
    /// `CreateDCW(szDevice)`：一整块显示器自己的 DC，原点在这块屏的左上角。
    Device(HDC),
    /// `GetWindowDC(hwnd)`：整个窗口（含非客户区）的 DC，原点在窗口左上角。
    Window(HWND, HDC),
}

impl SourceDc {
    /// 取 `GetDC(NULL)`（主屏）。
    fn screen() -> Result<Self, DeviceError> {
        // SAFETY: `GetDC(NULL)` 取整个屏幕的 DC，返回空指针表示当前会话没有可用显示。
        let dc = unsafe { GetDC(ptr::null_mut()) };
        if dc.is_null() {
            return Err(DeviceError::Failed {
                message: "GetDC(NULL) 失败：当前会话没有可用的显示（RDP 已断开 / 无交互桌面）"
                    .to_string(),
            });
        }
        Ok(Self::Screen(dc))
    }

    /// 取某块显示器自己的 DC。
    ///
    /// 为什么不用 `GetDC(NULL)` + 偏移：`GetDC(NULL)` 的 DC 只覆盖主显示器，用它去
    /// `BitBlt` 副屏坐标拿到的是**主屏在那些坐标上的像素**（常见是全黑），不是副屏内容。
    /// `CreateDCW(szDevice)` 直接给出这块屏自己的绘制表面，原点就在它左上角。
    pub(super) fn device(device: &str) -> Result<Self, DeviceError> {
        let name: Vec<u16> = device.encode_utf16().chain(std::iter::once(0)).collect();
        // SAFETY: `name` 以 NUL 结尾且在调用期间有效；其余三个参数为 NULL = 用设备名建 DC。
        let dc = unsafe { CreateDCW(ptr::null(), name.as_ptr(), ptr::null(), ptr::null()) };
        if dc.is_null() {
            return Err(DeviceError::Failed {
                message: format!("CreateDCW 失败：建不出显示器 {device} 的 DC"),
            });
        }
        Ok(Self::Device(dc))
    }

    /// 取一个窗口（含边框与标题栏）的 DC。
    fn window(hwnd: HWND) -> Result<Self, DeviceError> {
        // SAFETY: `hwnd` 由调用方保证是有效窗口句柄（来自 EnumWindows / GetForegroundWindow）。
        let dc = unsafe { GetWindowDC(hwnd) };
        if dc.is_null() {
            return Err(DeviceError::Failed {
                message: "GetWindowDC 失败：窗口可能已经销毁".to_string(),
            });
        }
        Ok(Self::Window(hwnd, dc))
    }

    /// 底层句柄（`BitBlt` 的源）。
    pub(super) fn raw(&self) -> HDC {
        match self {
            Self::Screen(dc) | Self::Device(dc) | Self::Window(_, dc) => *dc,
        }
    }

    /// 按各自的 API 释放。**只调用一次**（由 [`Surface::drop`] 负责）。
    ///
    /// SAFETY: 句柄必须来自本枚举的构造器，且尚未释放。
    pub(super) unsafe fn release(self) {
        // SAFETY: 见本方法的契约；三种释放 API 与构造器一一对应。
        unsafe {
            match self {
                Self::Screen(dc) => {
                    ReleaseDC(ptr::null_mut(), dc);
                }
                Self::Device(dc) => {
                    DeleteDC(dc);
                }
                Self::Window(hwnd, dc) => {
                    ReleaseDC(hwnd, dc);
                }
            }
        }
    }
}

/// 一块 GDI 离屏表面（源 DC + 内存 DC + 32bpp 自顶向下 DIB）。
///
/// `Drop` 里按**创建的反序**拆：先恢复原来的位图，再删位图，再删 DC，最后还源 DC。
/// 顺序错了（先删位图再 `SelectObject` 回去）会用到已释放的句柄。
pub(super) struct Surface {
    /// 源 DC。`Option` 只为让 [`Drop`] 能**取走**它再按各自 API 释放（`release` 拿所有权）；
    /// `Surface` 存活期间它恒为 `Some`。
    source: Option<SourceDc>,
    pub(super) mem_dc: HDC,
    bitmap: HBITMAP,
    previous: HGDIOBJ,
    pub(super) bits: *mut c_void,
    width: i32,
    height: i32,
}

impl Surface {
    /// 建一块 `width × height`、32bpp、**自顶向下**（`biHeight` 为负）的 DIB 表面，源 DC 是主屏。
    ///
    /// 自顶向下是为了让 `bits` 的第一行就是屏幕最上面一行，省掉翻转。
    pub(super) fn new(width: i32, height: i32) -> Result<Self, DeviceError> {
        let source = SourceDc::screen()?;
        Self::with_source(source, width, height)
    }

    /// 同上，但源 DC 由调用方给（某块显示器 / 某个窗口）。
    ///
    /// 源 DC 的**所有权转进来**：任何失败路径都由这里按 [`SourceDc::release`] 还掉，
    /// 成功路径由 [`Surface::drop`] 还 —— 不会有两处都还或两处都不还。
    fn with_source(source: SourceDc, width: i32, height: i32) -> Result<Self, DeviceError> {
        if width <= 0 || height <= 0 {
            // SAFETY: `source` 刚建、未释放。
            unsafe { source.release() };
            return Err(DeviceError::Failed {
                message: format!("截图区域尺寸非法（{width}×{height}）"),
            });
        }
        if width > MAX_SCREENSHOT_DIMENSION || height > MAX_SCREENSHOT_DIMENSION {
            // SAFETY: 同上。
            unsafe { source.release() };
            return Err(DeviceError::Failed {
                message: format!(
                    "截图区域过大（{width}×{height}，单边上限 {MAX_SCREENSHOT_DIMENSION}）"
                ),
            });
        }
        if u64::from(width as u32) * u64::from(height as u32) > MAX_SCREENSHOT_PIXELS {
            // SAFETY: 同上。
            unsafe { source.release() };
            return Err(DeviceError::Failed {
                message: format!(
                    "截图区域过大（{width}×{height}，总像素上限 {MAX_SCREENSHOT_PIXELS}）"
                ),
            });
        }

        // SAFETY: 与源 DC 兼容的内存 DC。
        let mem_dc = unsafe { CreateCompatibleDC(source.raw()) };
        if mem_dc.is_null() {
            // SAFETY: `source` 有效且未释放。
            unsafe { source.release() };
            return Err(DeviceError::Failed {
                message: "CreateCompatibleDC 失败：GDI 句柄可能已耗尽".to_string(),
            });
        }

        // SAFETY: `BITMAPINFO` 是 POD，全零合法；随后逐字段写满需要的值。
        let mut info: BITMAPINFO = unsafe { std::mem::zeroed() };
        info.bmiHeader = BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width,
            // 负数 = 自顶向下。
            biHeight: -height,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            biSizeImage: 0,
            biXPelsPerMeter: 0,
            biYPelsPerMeter: 0,
            biClrUsed: 0,
            biClrImportant: 0,
        };
        let mut bits: *mut c_void = ptr::null_mut();
        // SAFETY: `&info` 在调用期间有效；`&mut bits` 指向栈上的局部变量；
        // 传 `NULL` 段 + `DIB_RGB_COLORS` 表示"自己分配像素内存"。
        let bitmap = unsafe {
            CreateDIBSection(
                source.raw(),
                &info,
                DIB_RGB_COLORS,
                &mut bits,
                ptr::null_mut(),
                0,
            )
        };
        if bitmap.is_null() || bits.is_null() {
            // SAFETY: `mem_dc` 非空且由 `CreateCompatibleDC` 创建；`source` 未释放。
            unsafe {
                DeleteDC(mem_dc);
                source.release();
            }
            return Err(DeviceError::Failed {
                message: "CreateDIBSection 失败：内存不足或 GDI 句柄耗尽".to_string(),
            });
        }

        // SAFETY: 两个句柄都有效；`SelectObject` 返回被替换下来的旧对象（可能就是 NULL）。
        let previous = unsafe { SelectObject(mem_dc, bitmap) };
        if previous.is_null() {
            // SAFETY: 句柄都有效，且 `bitmap` 还没被选进 DC，直接删是安全的。
            unsafe {
                DeleteObject(bitmap);
                DeleteDC(mem_dc);
                source.release();
            }
            return Err(DeviceError::Failed {
                message: "SelectObject 失败：位图没能选进内存 DC".to_string(),
            });
        }

        Ok(Self {
            source: Some(source),
            mem_dc,
            bitmap,
            previous,
            bits,
            width,
            height,
        })
    }

    /// 源 DC 的裸句柄（`BitBlt` 的源）。只在 `Surface` 存活期间调用，所以必然是 `Some`。
    fn source_dc(&self) -> HDC {
        self.source
            .as_ref()
            .map(SourceDc::raw)
            .unwrap_or(ptr::null_mut())
    }

    /// 把像素读成一份**自有**的 BGRA 拷贝（不做任何转换）。
    ///
    /// 两处共用：截图要的是 RGB（[`bgra_to_rgb`] 丢 alpha），OCR 要的正是 BGRA 本体
    /// （`SoftwareBitmap` 的 `Bgra8`）。抓图只有这一份 —— `Surface` 里的 `bits` 是 DIB 的
    /// 映射内存，`Surface` 一 drop 就没了，所以必须拷出来。
    pub(super) fn read_bgra(&self) -> Result<(u32, u32, Vec<u8>), DeviceError> {
        let width = self.width as u32;
        let height = self.height as u32;
        let expected = width as usize * height as usize * 4;
        // SAFETY: `bits` 指向 `CreateDIBSection` 分配的 `width*height*4` 字节；
        // 这块内存在 `self` 存活期间有效，且不与其它借用重叠。
        let bgra = unsafe { std::slice::from_raw_parts(self.bits as *const u8, expected) };
        Ok((width, height, bgra.to_vec()))
    }

    /// 把像素读成 RGB8。逐行去掉 4 字节里的 alpha（`BI_RGB` 下它无定义，不能当不透明用）。
    pub(super) fn read_frame(&self) -> Result<Frame, DeviceError> {
        let (width, height, bgra) = self.read_bgra()?;
        Ok(Frame {
            width,
            height,
            rgb: bgra_to_rgb(&bgra, width, height)?,
        })
    }
}

impl Drop for Surface {
    fn drop(&mut self) {
        // SAFETY: 这些句柄都是 `Surface::with_source` 成功时取得的，且只在这里释放一次。
        // 顺序：先把旧位图选回去（否则删位图时它还在 DC 里），再删位图、内存 DC，最后还源 DC。
        unsafe {
            SelectObject(self.mem_dc, self.previous);
            DeleteObject(self.bitmap);
            DeleteDC(self.mem_dc);
        }
        // SAFETY: `source` 只在 `with_source` 里建过一次，且只在这里释放（取走后 `source`
        // 恒为 `None`，重复 drop 是不可能的 —— `Drop::drop` 只跑一次）。
        if let Some(source) = self.source.take() {
            unsafe { source.release() };
        }
    }
}

/// 抓一帧：**先试前台窗口的 `PrintWindow`，失败退化成主显示器 `BitBlt`**。
pub(super) fn capture_frame() -> Result<Frame, DeviceError> {
    match capture_foreground_window() {
        Ok(frame) => Ok(frame),
        Err(error) => {
            tracing::debug!(
                error = %error,
                "PrintWindow 抓前台窗口失败，退化为主显示器 BitBlt"
            );
            capture_primary_screen()
        }
    }
}

/// 用 `PrintWindow(PW_RENDERFULLCONTENT)` 抓前台窗口的**整窗**（含标题栏与边框）。
pub(super) fn capture_foreground_window() -> Result<Frame, DeviceError> {
    // SAFETY: 无参数，返回前台窗口句柄（可能为空）。
    let hwnd = unsafe { GetForegroundWindow() };
    if hwnd.is_null() {
        return Err(DeviceError::Failed {
            message: "没有前台窗口，不知道要截哪个窗口".to_string(),
        });
    }
    // SAFETY: `RECT` 是 POD，全零合法；`GetWindowRect` 只在成功时写入。
    let mut rect: RECT = unsafe { std::mem::zeroed() };
    // SAFETY: `hwnd` 是刚取得的前台窗口句柄；`&mut rect` 指向栈上有效内存。
    if unsafe { GetWindowRect(hwnd, &mut rect) } == 0 {
        return Err(DeviceError::Failed {
            message: "GetWindowRect 失败：前台窗口可能已经销毁".to_string(),
        });
    }
    let width = rect.right.saturating_sub(rect.left);
    let height = rect.bottom.saturating_sub(rect.top);
    let surface = Surface::new(width, height)?;
    // SAFETY: `hwnd` 有效；`surface.mem_dc` 是有效的内存 DC 且已选入同尺寸位图。
    // `PW_RENDERFULLCONTENT` 让 DWM 内容也参与渲染（对部分 UWP/合成窗口是必需的）。
    let printed = unsafe { PrintWindow(hwnd, surface.mem_dc, PW_RENDERFULLCONTENT) };
    if printed == 0 {
        return Err(DeviceError::Failed {
            message: "PrintWindow 返回 0：窗口可能拒绝渲染或被 DWM 保护".to_string(),
        });
    }
    surface.read_frame()
}

/// 退化路径：抓主显示器整屏。
///
/// 主显示器的原点就是虚拟桌面的 (0, 0)，所以 `SM_CXSCREEN/SM_CYSCREEN` 配 `BitBlt(…,0,0)`
/// 就够了，不需要 `SM_XVIRTUALSCREEN` 那套偏移（那套只在 click 的坐标归一化里用）。
pub(super) fn capture_primary_screen() -> Result<Frame, DeviceError> {
    blit_primary_screen()?.read_frame()
}

/// 把主显示器整屏 `BitBlt` 进一张自带像素内存的 DIB，**原样保留 BGRA**。
///
/// 截图与 OCR 共用这一段：截图关心的是像素内容（`read_frame` 丢 alpha 转 RGB），OCR 关心的是
/// 同一份 BGRA（`read_bgra`）。以前这段逻辑直接长在 `capture_primary_screen` 里，为了 OCR
/// 再抄一遍 `BitBlt` 是错的 —— 抓图口径只有一份。
pub(super) fn blit_primary_screen() -> Result<Surface, DeviceError> {
    // SAFETY: 纯查询，失败返回 0。
    let width = unsafe { GetSystemMetrics(SM_CXSCREEN) };
    let height = unsafe { GetSystemMetrics(SM_CYSCREEN) };
    let surface = Surface::new(width, height)?;
    blit_into(
        &surface,
        width,
        height,
        "BitBlt 失败：屏幕 DC 可能不可读（独占全屏或受保护内容）",
    )?;
    Ok(surface)
}

/// 把某块显示器**整屏** `BitBlt` 进一张自带像素内存的 DIB。
///
/// 与 [`blit_primary_screen`] 的区别只在源 DC：这里用 `CreateDCW(szDevice)` 取那块屏
/// 自己的 DC（`GetDC(NULL)` 只覆盖主屏）。抓图口径仍只有一份（[`blit_into`]）。
pub(super) fn blit_display(display: &DisplayInfo) -> Result<Surface, DeviceError> {
    let width = display.width as i32;
    let height = display.height as i32;
    let source = SourceDc::device(&display.device)?;
    let surface = Surface::with_source(source, width, height)?;
    blit_into(
        &surface,
        width,
        height,
        "BitBlt 失败：显示器 DC 可能不可读（独占全屏或受保护内容）",
    )?;
    Ok(surface)
}

/// 把某个窗口（含边框与标题栏）的像素 `BitBlt` 进 DIB —— `PrintWindow` 失败时的退路。
pub(super) fn blit_window(hwnd: HWND, width: i32, height: i32) -> Result<Surface, DeviceError> {
    let source = SourceDc::window(hwnd)?;
    let surface = Surface::with_source(source, width, height)?;
    blit_into(
        &surface,
        width,
        height,
        "BitBlt 失败：窗口 DC 可能不可读（窗口已销毁或被保护）",
    )?;
    Ok(surface)
}

/// 从表面的源 DC `(0, 0)` 起拷 `width × height` 到它的 DIB。两条抓图路径共用。
pub(super) fn blit_into(
    surface: &Surface,
    width: i32,
    height: i32,
    failure: &str,
) -> Result<(), DeviceError> {
    // SAFETY: 源 DC 与内存 DC 都有效且尺寸匹配；`SRCCOPY` 是不做变换的逐位拷贝。
    let copied = unsafe {
        BitBlt(
            surface.mem_dc,
            0,
            0,
            width,
            height,
            surface.source_dc(),
            0,
            0,
            SRCCOPY,
        )
    };
    if copied == 0 {
        return Err(DeviceError::Failed {
            message: failure.to_string(),
        });
    }
    Ok(())
}

/// 用 `PrintWindow(PW_RENDERFULLCONTENT)` 把窗口画进一张 DIB（不读屏幕，走窗口自己的绘制）。
pub(super) fn print_window(hwnd: HWND, width: i32, height: i32) -> Result<Surface, DeviceError> {
    let surface = Surface::new(width, height)?;
    // SAFETY: `hwnd` 有效；`surface.mem_dc` 是有效的内存 DC 且已选入同尺寸位图。
    // `PW_RENDERFULLCONTENT` 让 DWM 内容也参与渲染（对部分 UWP/合成窗口是必需的）。
    let printed = unsafe { PrintWindow(hwnd, surface.mem_dc, PW_RENDERFULLCONTENT) };
    if printed == 0 {
        return Err(DeviceError::Failed {
            message: "PrintWindow 返回 0：窗口可能拒绝渲染或被 DWM 保护".to_string(),
        });
    }
    Ok(surface)
}

/// 抓一个窗口的位图（给 OCR 用）：**先 `PrintWindow`，失败或画出来全黑就退 `GetWindowDC` + `BitBlt`**。
///
/// 为什么留退路（两条都是实测出来的）：
///
/// 1. `PrintWindow` 对部分窗口返回 0（拒绝渲染、被 DWM 保护、纯 GDI 且不处理 `WM_PRINT`）；
/// 2. **更阴的一条：`PrintWindow` 返回 1，但位图一个像素都没画**（新 DIB 是全零，于是整张图纯黑）。
///    实测场景：窗口刚 `ShowWindow` 完、DWM 还没合成第一帧时立刻抓图 —— 返回 1、位图全零。
///    如果只看返回值，这里就会把"没抓到"当成"抓到了纯黑窗口"，然后 OCR 返回空串，
///    调用方无法区分"窗口里没字"和"我们根本没抓到图"——那正是契约禁止的"空串冒充成功"。
///    所以退路判据是**内容**（全零）而不只是返回值。
/// 3. 两条都拿不到内容时**明确失败**（`Failed`），不返回空位图。
pub(super) fn capture_window_for_ocr(hwnd: HWND) -> Result<Surface, DeviceError> {
    // SAFETY: `RECT` 是 POD，全零合法；`GetWindowRect` 只在成功时写入。
    let mut rect: RECT = unsafe { std::mem::zeroed() };
    // SAFETY: `hwnd` 由调用方保证有效；`&mut rect` 指向栈上有效内存。
    if unsafe { GetWindowRect(hwnd, &mut rect) } == 0 {
        return Err(DeviceError::Failed {
            message: "GetWindowRect 失败：窗口可能已经销毁".to_string(),
        });
    }
    let width = rect.right.saturating_sub(rect.left);
    let height = rect.bottom.saturating_sub(rect.top);

    let mut printed_nothing = false;
    match print_window(hwnd, width, height) {
        Ok(surface) if !surface_is_blank(&surface) => return Ok(surface),
        Ok(_) => {
            printed_nothing = true;
            tracing::debug!(
                "PrintWindow 返回成功但位图全零（DWM 还没合成这一帧？），退化为窗口 DC 的 BitBlt"
            );
        }
        Err(error) => {
            tracing::debug!(
                error = %error,
                "PrintWindow 抓窗口失败，退化为窗口 DC 的 BitBlt"
            );
        }
    }

    let surface = blit_window(hwnd, width, height)?;
    if surface_is_blank(&surface) {
        return Err(DeviceError::Failed {
            message: format!(
                "窗口位图是空的（{width}x{height} 全零）：PrintWindow 没能渲染这块窗口\
                 （DWM 保护 / DRM 内容 / 窗口尚未合成），从窗口 DC 也读不到像素"
            ),
        });
    }
    if printed_nothing {
        tracing::debug!("窗口 DC 的 BitBlt 拿到了内容（PrintWindow 那条路是空的）");
    }
    Ok(surface)
}

/// 位图是不是"一个像素都没画"（全零 = 纯黑）。
///
/// 只把**纯全零**当空：GDI 新建的 DIB 就是全零，任何真的被渲染过的窗口（哪怕深色主题）
/// 都会有抗锯齿边缘或非零背景色。判"全零"而不是"接近黑"是为了不把深色窗口误判成没抓到。
pub(super) fn surface_is_blank(surface: &Surface) -> bool {
    match surface.read_bgra() {
        Ok((_, _, bgra)) => bgra.iter().all(|byte| *byte == 0),
        // 读不出像素就没法证明它是空的；交给后面的识别链路去报真正的错误。
        Err(_) => false,
    }
}

/// BGRA → RGB：丢掉 alpha（`BI_RGB` 下它是垃圾值），保留行序。
pub(super) fn bgra_to_rgb(bgra: &[u8], width: u32, height: u32) -> Result<Vec<u8>, DeviceError> {
    let expected = width as usize * height as usize * 4;
    if bgra.len() < expected {
        return Err(DeviceError::Failed {
            message: format!(
                "像素缓冲区长度不对：期望 {expected} 字节，实际 {}",
                bgra.len()
            ),
        });
    }
    let mut rgb = Vec::with_capacity(width as usize * height as usize * 3);
    for pixel in bgra[..expected].as_chunks::<4>().0 {
        rgb.push(pixel[2]);
        rgb.push(pixel[1]);
        rgb.push(pixel[0]);
    }
    Ok(rgb)
}
