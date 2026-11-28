use super::display::scale_percent_of;
use super::*;
use std::sync::{Mutex, MutexGuard};

/// 串行化所有会走输入路径的单测：计数器是进程级的，并行跑会互相干扰。
static INPUT_CALL_LOCK: Mutex<()> = Mutex::new(());

/// `scale_percent_of` 是纯计算，但它决定了 `DisplayInfo::scale_percent` 的语义，
/// 而本机是 100% 缩放（只有 96 → 100 这一档能被真机覆盖），所以非 100% 的三档只能钉在这里。
///
/// 断言的是「四舍五入到最近的整百分比」：Windows 设置页给的是 125%/150%/175%/200%，
/// 而 DPI 的真实取值就是 120/144/168/192 —— 差 1 个百分点都会让上层把 150% 判成 149%。
#[test]
fn scale_percent_rounds_dpi_to_the_nearest_whole_percent() {
    assert_eq!(scale_percent_of(96), 100, "96 DPI 必须报 100%");
    assert_eq!(scale_percent_of(120), 125, "120 DPI → 125%，不是 124%");
    assert_eq!(scale_percent_of(144), 150, "144 DPI → 150%");
    assert_eq!(scale_percent_of(168), 175, "168 DPI → 175%");
    assert_eq!(scale_percent_of(192), 200, "192 DPI → 200%");
    // 非整档：Windows 允许自定义缩放（如 110% → 105.6 DPI 取整 106），四舍五入即可。
    assert_eq!(scale_percent_of(106), 110, "106 DPI → 110%");
    // 退化值：拿不到 DPI 时 `monitor_dpi` 会兜底成 96，这里的 0 分支只为不 panic。
    assert_eq!(
        scale_percent_of(0),
        0,
        "0 DPI 只能是「拿不到」，不能谎报 100%"
    );
}

fn input_call_guard() -> MutexGuard<'static, ()> {
    // 某个测试 panic 会毒化锁；这里恢复内部值继续跑，避免级联失败。
    INPUT_CALL_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

#[test]
fn empty_allow_list_is_rejected_before_any_win32_call() {
    let _guard = input_call_guard();
    // 比增量而不是比 0：计数器是进程级的，别的用例（`virtual_key_of` 那条纯查表的）
    // 也在涨它，并行跑时绝对值毫无意义。
    let before = win32_probe::count();
    let result = WindowsBackend::new().input(
        &InputAction::Click {
            x: 10,
            y: 10,
            button: MouseButton::Left,
        },
        &[],
    );
    assert_eq!(
        result,
        Err(DeviceError::AppNotAllowed {
            process: "<empty list>".to_string()
        }),
        "空白名单必须全拒"
    );
    assert_eq!(
        win32_probe::count(),
        before,
        "空白名单必须在任何 Win32 调用之前返回（不许先查桌面/前台进程）"
    );
}

#[test]
fn a_non_matching_allow_list_is_rejected_after_checking_the_foreground_window() {
    let _guard = input_call_guard();
    let before = win32_probe::count();
    // 这个名字永远不可能匹配，所以下面无论当前前台是什么程序都会被拒 ——
    // 不会真的注入任何东西。
    let allow = vec!["hbot-device-never-a-real-process.exe".to_string()];
    let result = WindowsBackend::new().input(
        &InputAction::Click {
            x: 10,
            y: 10,
            button: MouseButton::Left,
        },
        &allow,
    );
    match result {
        Err(DeviceError::AppNotAllowed { process }) => {
            assert_ne!(process, "<empty list>", "非空名单不该走空名单分支");
        }
        Err(DeviceError::HostLimit { .. }) => {
            // 锁屏 / 无交互桌面（CI 上很常见）：同样是合法的拒绝。
        }
        other => panic!("非空且不匹配的白名单必须被拒，实际是 {other:?}"),
    }
    assert!(
        win32_probe::count() > before,
        "非空名单必须真的去查了桌面与前台进程"
    );
}

#[test]
fn absolute_mouse_coords_maps_the_virtual_screen_onto_0_65535() {
    // 单显示器 1920×1080，原点 (0,0)。
    assert_eq!(absolute_mouse_coords(0, 0, 0, 0, 1920, 1080), (0, 0));
    assert_eq!(
        absolute_mouse_coords(1919, 1079, 0, 0, 1920, 1080),
        (65_535, 65_535)
    );
    let (middle_x, middle_y) = absolute_mouse_coords(960, 540, 0, 0, 1920, 1080);
    // 正中点约等于 65535/2。注意**不是严格 32767**：公式把 0..1919 映射到 0..65535，
    // 960/1919*65535 ≈ 32784（整数除法向下取整），偏一点是正常的。
    assert!(
        (middle_x - 32_767).abs() <= 64 && (middle_y - 32_767).abs() <= 64,
        "正中点应当接近 32767（±0.1%），实际 ({middle_x}, {middle_y})"
    );
    // 副屏在主屏左边：原点 -1920，宽 3840。
    assert_eq!(
        absolute_mouse_coords(-1920, 0, -1920, 0, 3840, 1080),
        (0, 0),
        "虚拟桌面最左边是 0"
    );
    assert_eq!(
        absolute_mouse_coords(1919, 0, -1920, 0, 3840, 1080),
        (65_535, 0),
        "虚拟桌面最右边是 65535"
    );
    // 越界坐标夹到边界，不溢出。
    assert_eq!(
        absolute_mouse_coords(100_000, 100_000, 0, 0, 1920, 1080),
        (65_535, 65_535)
    );
    assert_eq!(
        absolute_mouse_coords(-100_000, -100_000, 0, 0, 1920, 1080),
        (0, 0)
    );
    // 退化的尺寸不 panic。
    assert_eq!(absolute_mouse_coords(5, 5, 0, 0, 0, 0), (0, 0));
}

#[test]
fn frame_from_bgra_drops_the_alpha_byte() {
    // 2×1：一个不透明红 (BGRA = 00 00 FF FF)，一个半透明绿 (BGRA = 00 FF 00 80)。
    // alpha 在 `BI_RGB` 下无定义，绝不能让它影响输出。
    let bgra = [0x00u8, 0x00, 0xFF, 0xFF, 0x00, 0xFF, 0x00, 0x80];
    let rgb = bgra_to_rgb(&bgra, 2, 1).expect("长度正确应当成功");
    assert_eq!(rgb, vec![0xFF, 0x00, 0x00, 0x00, 0xFF, 0x00]);
    assert!(
        !rgb.contains(&0xFF_u8) || rgb.len() == 6,
        "alpha 字节不该出现在输出里"
    );
    // 长度不够要明确失败，而不是越界读。
    let error = bgra_to_rgb(&bgra[..6], 2, 1).expect_err("长度不够必须失败");
    assert!(matches!(error, DeviceError::Failed { .. }));
}

#[test]
fn combo_keys_map_to_their_virtual_key_codes() {
    assert_eq!(
        virtual_key_of(ComboKey::Char('c')),
        Ok((u16::from(b'C'), false)),
        "字母映射到大写 ASCII（VK 码）"
    );
    assert_eq!(
        virtual_key_of(ComboKey::Char('7')),
        Ok((u16::from(b'7'), false))
    );
    assert_eq!(
        virtual_key_of(ComboKey::Function(5)),
        Ok((VK_F1 + 4, false)),
        "F5 = VK_F1 + 4"
    );
    assert_eq!(virtual_key_of(ComboKey::Enter), Ok((VK_RETURN, false)));
    assert_eq!(virtual_key_of(ComboKey::Space), Ok((VK_SPACE, false)));
    assert_eq!(modifier_virtual_key(ComboModifier::Win), VK_LWIN);
    // 超出 BMP 的字符没有虚拟键，必须明确失败。
    assert!(matches!(
        virtual_key_of(ComboKey::Char('\u{1D11E}')),
        Err(DeviceError::Failed { .. })
    ));
}

#[test]
fn single_key_names_cover_the_modifiers() {
    assert_eq!(key_name_virtual_key("ctrl"), Some(VK_CONTROL));
    assert_eq!(key_name_virtual_key("control"), Some(VK_CONTROL));
    assert_eq!(key_name_virtual_key("shift"), Some(VK_SHIFT));
    assert_eq!(key_name_virtual_key("alt"), Some(VK_MENU));
    assert_eq!(key_name_virtual_key("menu"), Some(VK_MENU));
    assert_eq!(key_name_virtual_key("win"), Some(VK_LWIN));
    assert_eq!(key_name_virtual_key("meta"), Some(VK_LWIN));
    // 其它键走 `parse_combo` + `virtual_key_of`，不是这张修饰键表。
    assert_eq!(key_name_virtual_key("space"), None);
    assert_eq!(key_name_virtual_key("w"), None);
}

#[test]
fn the_windows_backend_satisfies_the_send_sync_contract() {
    fn assert_send_sync<T: Send + Sync>(_: &T) {}
    assert_send_sync(&WindowsBackend::new());
}

// ------------------------------------------------------------ OCR（真识别，不 #[ignore]）

use windows_sys::Win32::Graphics::Gdi::{
    ANTIALIASED_QUALITY, CLIP_DEFAULT_PRECIS, CreateFontW, DEFAULT_CHARSET, DEFAULT_PITCH,
    FF_DONTCARE, FW_BOLD, GetTextFaceW, OUT_TT_PRECIS, SetBkMode, SetTextColor, TRANSPARENT,
    TextOutW,
};

/// 本机能不能真的跑 OCR。`None` = 建不出引擎（没语言包/受限会话），调用方打印原因后跳过。
///
/// 这条分支是需求里的硬要求：**"引擎不可用"必须能被区分出来**，否则同一个 `assert` 在
/// 没装语言包的机器上会把"这台机器没装 OCR"报成"我们的代码坏了"。
fn ocr_engine_or_skip(test: &str) -> Option<()> {
    match ocr_engine_probe() {
        Ok(()) => {
            eprintln!("[{test}] 分支：引擎可用 → 跑真识别");
            Some(())
        }
        Err(reason) => {
            eprintln!("[{test}] 分支：引擎不可用 → 跳过（不是测试失败）。原因：{reason}");
            None
        }
    }
}

/// 用 GDI 把一段文字画进一张 1600x240 的白底 DIB，**黑字、大字**（96px）。
///
/// 画布必须比文字宽：这张图要放 `HBOT OCR TEST 12345` 十九个 96px 粗体字符（约 1.1k 像素），
/// 窄了会把结尾的字符切掉，测试就会以"识别不全"的样子失败，看起来像 OCR 的问题。
///
/// 走的是与 OCR 完全相同的 `Surface`（同一个 `CreateDIBSection`），所以这条测试测的是
/// "BGRA → SoftwareBitmap → OcrEngine" 的真实链路，不是另造一份夹具。
fn surface_with_text(text: &str) -> Surface {
    const WIDTH: i32 = 1600;
    const HEIGHT: i32 = 240;
    let surface = Surface::new(WIDTH, HEIGHT)
        .expect("建 DIB 失败：当前会话大概没有可交互桌面（服务会话/RDP 已断开），GDI 画不出字");
    // 白底：BGRA 四字节全 0xFF（BI_RGB 不定义 alpha，但填满能避免 alpha 字节是随机值）。
    // 直接写 DIB 的映射内存，省一次 GDI 填充。
    let bytes = (WIDTH as usize) * (HEIGHT as usize) * 4;
    // SAFETY: `bits` 指向 `CreateDIBSection` 分配的 `WIDTH*HEIGHT*4` 字节可写映射内存。
    unsafe { std::ptr::write_bytes(surface.bits, 0xFF, bytes) };

    let units: Vec<u16> = text.encode_utf16().collect();
    let face: Vec<u16> = "Segoe UI\0".encode_utf16().collect();
    // SAFETY: `mem_dc` 来自刚建的 `Surface`（有效且已选入同尺寸位图）；字体名以 NUL 结尾；
    // `units` 在调用期间存活；`CreateFontW` 返回的字体在这里创建、选入、用完即删。
    unsafe {
        let font = CreateFontW(
            -96, // 字高 96px（负值 = 字符高度，不含内部行距）
            0,
            0,
            0,
            FW_BOLD as i32,
            0,
            0,
            0,
            DEFAULT_CHARSET as u32,
            OUT_TT_PRECIS as u32,
            CLIP_DEFAULT_PRECIS as u32,
            ANTIALIASED_QUALITY as u32,
            (DEFAULT_PITCH | FF_DONTCARE) as u32,
            face.as_ptr(),
        );
        assert!(!font.is_null(), "CreateFontW 失败：拿不到 GDI 字体句柄");
        let previous = SelectObject(surface.mem_dc, font);
        SetBkMode(surface.mem_dc, TRANSPARENT as i32);
        SetTextColor(surface.mem_dc, 0x0000_0000); // COLORREF：黑
        TextOutW(surface.mem_dc, 30, 50, units.as_ptr(), units.len() as i32);
        SelectObject(surface.mem_dc, previous);
        DeleteObject(font);
    }
    surface
}

/// 只用于比较的归一化：去空白 + 大写（OCR 的空白与大小写不可靠）。
fn squashed(text: &str) -> String {
    text.chars()
        .filter(|character| !character.is_whitespace())
        .collect::<String>()
        .to_uppercase()
}

/// 在**指定字体**下把文字画进一张白底 DIB，并回读 GDI 实际选中的字体名。
///
/// 为什么必须回读字体名：`CreateFontW` 对不存在的字体名**不报错**，它静默做字体映射
/// （落回某个系统字体）。中文用例里如果本机没有中文字体，`Microsoft YaHei` 会被映射成
/// 一个画不出汉字的字体，字会变成方框或空白 —— 那时断言"识别出中文"就是假通过。
/// 所以先回读 `GetTextFaceW`，再由调用方自检像素，两条都过才敢说"中文真的画出来并被认出来"。
fn surface_with_face(text: &str, face: &str, width: i32, height_px: i32) -> (Surface, String) {
    let surface = Surface::new(width, height_px)
        .expect("建 DIB 失败：当前会话大概没有可交互桌面（服务会话/RDP 已断开），GDI 画不出字");
    let bytes = (width as usize) * (height_px as usize) * 4;
    // SAFETY: `bits` 指向 `CreateDIBSection` 分配的 `width*height*4` 字节可写映射内存。
    unsafe { std::ptr::write_bytes(surface.bits, 0xFF, bytes) };

    let units: Vec<u16> = text.encode_utf16().collect();
    let face_spec: Vec<u16> = face.encode_utf16().chain(std::iter::once(0)).collect();
    let mut actual_face: Vec<u16> = Vec::new();
    // SAFETY: `mem_dc` 来自刚建的 `Surface`；字体名以 NUL 结尾；`units`/`buffer` 调用期间存活。
    unsafe {
        let font = CreateFontW(
            -96,
            0,
            0,
            0,
            FW_BOLD as i32,
            0,
            0,
            0,
            DEFAULT_CHARSET as u32,
            OUT_TT_PRECIS as u32,
            CLIP_DEFAULT_PRECIS as u32,
            ANTIALIASED_QUALITY as u32,
            (DEFAULT_PITCH | FF_DONTCARE) as u32,
            face_spec.as_ptr(),
        );
        assert!(!font.is_null(), "CreateFontW 失败：拿不到 GDI 字体句柄");
        let previous = SelectObject(surface.mem_dc, font);
        let mut buffer = [0u16; 64];
        let length = GetTextFaceW(surface.mem_dc, buffer.len() as i32, buffer.as_mut_ptr());
        if length > 0 {
            actual_face.extend_from_slice(&buffer[..(length as usize).min(buffer.len())]);
        }
        SetBkMode(surface.mem_dc, TRANSPARENT as i32);
        SetTextColor(surface.mem_dc, 0x0000_0000); // COLORREF：黑
        TextOutW(surface.mem_dc, 30, 60, units.as_ptr(), units.len() as i32);
        SelectObject(surface.mem_dc, previous);
        DeleteObject(font);
    }
    (surface, String::from_utf16_lossy(&actual_face))
}

/// 白底上"暗像素"的个数：用来证明字**真的画出来了**（不是空白画布，也不是方框雨）。
///
/// 阈值取 2000：96px 粗体的几个汉字/十几个字母远远超过这个数，而抗锯齿边缘噪声远低于它。
fn dark_pixel_count(bgra: &[u8]) -> usize {
    bgra.as_chunks::<4>()
        .0
        .iter()
        .filter(|pixel| pixel[0] < 128 && pixel[1] < 128 && pixel[2] < 128)
        .count()
}

/// 「本机装了哪些 OCR 语言」的**非跳过**断言：引擎能建出来就至少有一种语言。
///
/// 这条不 `#[ignore]`：它是"OCR 真的可用"的最小钉子。引擎建不出来时由
/// [`ocr_engine_or_skip`] 打印原因并跳过（那属于宿主限制，不是代码坏了）。
#[test]
fn ocr_language_list_is_not_empty() {
    if ocr_engine_or_skip("ocr_language_list_is_not_empty").is_none() {
        return;
    }
    let languages = available_ocr_languages().expect("引擎可用时必须能列出识别语言");
    eprintln!(
        "[ocr] 本机 OCR 语言清单（{} 种）：{languages:?}",
        languages.len()
    );
    assert!(
        !languages.is_empty(),
        "引擎能建出来却一种识别语言都没有，这不合理"
    );
    for tag in &languages {
        assert!(!tag.trim().is_empty(), "语言标签不该是空串：{languages:?}");
    }
}

/// 中文实测：装了中文语言包 + 本机有中文字体时，`你好，世界` 必须被认出来。
///
/// **运行时判定，不用 `#[ignore]`**：条件不全时打印"本机不可测"并返回（诚实跳过），
/// 条件齐了就必须真认出来。为什么不用 `#[ignore]`：`#[ignore]` 会被无条件跳过，
/// 而"这台机器到底能不能认中文"正是要实测的东西 —— 用运行时判定才能让结果随机器说话。
///
/// 三道自检，缺一道就可能假通过：
/// 1. 语言清单里有 `zh*`（没装中文包时中文必然认不出，这不算代码问题）；
/// 2. GDI 实际选中的字体确实是中文字体（`Microsoft YaHei`，回退时说明无中文字体）；
/// 3. 画布上有足够多的暗像素（字体在但字形画不出来时是空白）。
#[test]
fn chinese_text_is_recognized_when_a_chinese_language_pack_is_installed() {
    if ocr_engine_or_skip("chinese_text_is_recognized_when_a_chinese_language_pack_is_installed")
        .is_none()
    {
        return;
    }
    let languages = available_ocr_languages().unwrap_or_default();
    eprintln!("[ocr/zh] 语言清单：{languages:?}");
    let has_chinese_pack = languages
        .iter()
        .any(|tag| tag.to_ascii_lowercase().starts_with("zh"));
    if !has_chinese_pack {
        eprintln!("[ocr/zh] 本机没装中文 OCR 语言包（清单里没有 zh-*）→ 中文识别本机不可测，跳过");
        return;
    }

    const DRAWN: &str = "你好，世界";
    let (surface, actual_face) = surface_with_face(DRAWN, "Microsoft YaHei", 1200, 260);
    eprintln!("[ocr/zh] 请求字体 Microsoft YaHei，GDI 实际选中：{actual_face:?}");
    let lowered = actual_face.to_ascii_lowercase();
    if !(lowered.contains("yahei")
        || lowered.contains("simsun")
        || lowered.contains("simhei")
        || actual_face.contains("雅黑")
        || actual_face.contains("宋体")
        || actual_face.contains("黑体"))
    {
        eprintln!(
            "[ocr/zh] 本机没有中文字体（回退到 {actual_face:?}）→ 中文画不出来，本机不可测，跳过"
        );
        return;
    }

    let (width, height, bgra) = surface.read_bgra().expect("读回 BGRA 像素");
    let dark = dark_pixel_count(&bgra);
    eprintln!("[ocr/zh] 画布 {width}×{height}，暗像素 {dark} 个");
    assert!(
        dark > 2000,
        "字体选对了但画布上几乎没有墨迹（{dark} 个暗像素）：中文没画出来，不能拿识别结果说事"
    );

    let recognized = recognize_bgra(width, height, &bgra)
        .expect("引擎可用时识别不该失败（失败要查日志里的 HRESULT）");
    eprintln!("[ocr/zh] 画进去的是 {DRAWN:?}，识别结果是 {recognized:?}");
    let normalized: String = recognized
        .chars()
        .filter(|character| !character.is_whitespace())
        .collect();
    assert!(
        normalized.contains("你好") || normalized.contains("世界"),
        "装了中文语言包、字也画出来了，却没认出一个中文词：画的是 {DRAWN:?}，认出来是 {recognized:?}"
    );
}

/// 真的识出文字：GDI 画 `HBOT OCR TEST 12345` → 走 `recognize_bgra` → 断言认出来了。
#[test]
fn ocr_recognizes_text_drawn_into_a_dib() {
    const DRAWN: &str = "HBOT OCR TEST 12345";
    if ocr_engine_or_skip("ocr_recognizes_text_drawn_into_a_dib").is_none() {
        return;
    }
    let surface = surface_with_text(DRAWN);
    let (width, height, bgra) = surface.read_bgra().expect("读回 BGRA 像素");
    let recognized = recognize_bgra(width, height, &bgra)
        .expect("引擎可用时识别不该失败（失败要查日志里的 HRESULT）");
    eprintln!(
        "[ocr] 画进去的是 {DRAWN:?}，识别结果是 {recognized:?}（{} 个字符）",
        recognized.chars().count()
    );
    assert!(
        squashed(&recognized).contains(&squashed(DRAWN)),
        "识别结果里没有画进去的文字：画的是 {DRAWN:?}，认出来是 {recognized:?}"
    );
    // 同一条真实结果再验一次按 char 截断：截断真的走在这条链路上，而不只是纯函数。
    let limited = truncate_ocr_text(recognized.clone(), 5);
    assert!(
        limited.truncated,
        "上限 5 个字符时必须标记截断：{recognized:?}"
    );
    assert!(limited.text.chars().count() <= 5);
}

/// `max_chars` 按 **char** 截断，不是字节。
///
/// 这条**不需要** OCR 引擎（截断是纯函数），所以任何机器上都会真跑：
/// 否则"引擎装没装"会决定"截断逻辑有没有被测过"，那不算测过。
#[test]
fn ocr_truncation_counts_chars_not_bytes() {
    let text = "中文AB🙂".to_string(); // 5 个 char，其中 3 个是多字节
    let kept = truncate_ocr_text(text.clone(), 3);
    assert_eq!(kept.text, "中文A", "按字节截会把中文切成半个字符");
    assert!(kept.truncated);
    assert_eq!(kept.text.chars().count(), 3);

    let exact = truncate_ocr_text(text.clone(), 5);
    assert_eq!(exact.text, text, "正好等于上限时不该丢字");
    assert!(!exact.truncated, "正好等于上限不算截断");

    let zero = truncate_ocr_text(text, 0);
    assert_eq!(zero.text, "", "上限 0 就是不要字");
    assert!(zero.truncated, "有字被丢掉就必须标记截断");

    let already_empty = truncate_ocr_text(String::new(), 0);
    assert!(!already_empty.truncated, "本来就是空文本：没有东西被截掉");
}

/// 找不到可读窗口时必须是 `AppNotAllowed`，**不能**退回截主屏、也不能返回空串。
///
/// 这条不依赖 OCR 引擎：窗口查找发生在建引擎之前，所以没装语言包的机器上也必须成立
/// （而且查找失败时根本不会去建引擎）。
#[test]
fn window_ocr_without_a_readable_window_is_an_app_not_allowed_error() {
    let process = "hbot-device-never-a-real-window.exe";
    let result = WindowsBackend::new().ocr(&OcrRequest {
        target: DeviceTarget::Window {
            process: process.to_string(),
        },
        max_chars: 100,
    });
    match result {
        Err(DeviceError::AppNotAllowed { process: reported }) => {
            assert_eq!(reported, process, "要把被拒的进程原样回给调用方");
        }
        other => panic!(
            "没有可读窗口的进程必须返回 AppNotAllowed（不许静默截主屏，也不许空串）：{other:?}"
        ),
    }
}

/// 回归测试：**在别的线程建过引擎之后，本线程还能再建**（曾经这里必崩 `0xC0000005`）。
///
/// 崩因（已修，见 [`hold_mta_for_process`] 上方那两条）：`CoInitializeEx` 的引用计数按线程算，
/// 线程退出时 combase 会还回它那一份；最后一个引用消失就把 MTA 拆了，而 `windows` crate 的
/// 激活工厂缓存是**进程级**的 —— 于是"A 线程建过、A 退出、B 线程再建"拿到悬空工厂 → AV。
///
/// 为什么必须钉住：`DeviceBackend` 是 `Send + Sync` 的，`ocr()` 可以被任何线程调用，
/// 而 libtest 本身每个测试一个线程 —— 这条链路必须跨线程成立，不是"测试环境的怪癖"。
#[test]
fn ocr_engine_survives_an_engine_created_on_another_thread() {
    if ocr_engine_or_skip("ocr_engine_survives_an_engine_created_on_another_thread").is_none() {
        return;
    }
    // 先在一个**马上就会退出**的线程里建一次引擎并 drop（就是崩的那个场景）。
    std::thread::spawn(|| {
        let _ = ensure_apartment();
        let _ = OcrEngine::TryCreateFromUserProfileLanguages();
    })
    .join()
    .expect("探测线程不该 panic");

    // 回到本线程再建一次：修好之前这里会 STATUS_ACCESS_VIOLATION。
    let _engine = create_ocr_engine().expect("别的线程建过引擎之后，本线程仍必须能建引擎");
    let limit = OcrEngine::MaxImageDimension().expect("建出来的引擎要能用");
    assert!(limit > 0, "引擎报的图像上限必须为正：{limit}");
    eprintln!("[ocr] 跨线程后重建引擎成功，引擎单边上限 {limit} 像素");
}
