use super::*;

// ---------------------------------------------------------------- OCR（WinRT Windows.Media.Ocr）

// 本线程的 WinRT 公寓状态：**每线程只初始化一次**。
//
// 这里踩过两个坑，两条都是实测出来的（别"修"回去）：
//
// 1. **绝不能 `CoUninitialize`**。`windows` crate 把 WinRT 的**激活工厂**缓存在进程级静态表里
//    （`factory_cache.rs`：第一次 `RoGetActivationFactory` 之后不再问系统）。缓存的是敏捷工厂，
//    但用它激活出来的对象仍属于某个公寓；把公寓拆掉之后，静态表里那份工厂会变成悬空引用 ——
//    实测：第一次建引擎成功、`CoUninitialize` 之后再建就 `STATUS_ACCESS_VIOLATION`（0xC0000005）。
//
// 2. **光"不清算"还不够，必须显式把 MTA 钉在进程上**（`hold_mta_for_process`）。原因是
//    `CoInitializeEx` 的引用计数是**按线程**的：线程退出时 combase 在 DLL_THREAD_DETACH 里
//    会把它那份还回去，最后一个引用消失就把 MTA 拆了 —— 而工厂缓存是**进程级**的，于是
//    "线程 A 建过引擎、A 退出、线程 B 再建" 必炸。这条不是理论推断：测试里就是 libtest
//    每个测试一个线程，A 跑完 capabilities（建引擎）、B 再 OCR → AV。
//    `CoIncrementMTAUsage` 的计数只有 `CoDecrementMTAUsage` 能还，我们**永不**还它，
//    于是 MTA 活到进程结束，工厂缓存不再悬空。
thread_local! {
    static APARTMENT: Result<(), String> = initialize_apartment();
}

/// 进程级的 MTA 持有：只加一次，且**刻意永不** `CoDecrementMTAUsage`（见上面第 2 条）。
pub(super) static MTA_HOLD: OnceLock<Result<(), String>> = OnceLock::new();

pub(super) fn hold_mta_for_process() -> Result<(), String> {
    MTA_HOLD
        .get_or_init(|| {
            let mut cookie: CO_MTA_USAGE_COOKIE = ptr::null_mut();
            // SAFETY: `pcookie` 是合法的出参指针；cookie 由 combase 写入，我们不还它。
            let hr = unsafe { CoIncrementMTAUsage(&mut cookie) };
            if hr < 0 {
                return Err(format!(
                    "WinRT 不可用：CoIncrementMTAUsage 失败（HRESULT 0x{hr:08X}）"
                ));
            }
            Ok(())
        })
        .clone()
}

/// 初始化当前线程的公寓（MTA）。返回的错误是给人看的原因，含 `HRESULT`。
pub(super) fn initialize_apartment() -> Result<(), String> {
    // 先让 MTA 活到进程结束，再让本线程加入它（顺序反了也"能用"，但就没有那层保护）。
    hold_mta_for_process()?;
    // SAFETY: `pvreserved` 必须是 NULL；`COINIT_MULTITHREADED` 是合法的公寓类型。
    let hr = unsafe { CoInitializeEx(ptr::null(), COINIT_MULTITHREADED as u32) };
    match hr {
        // S_OK / S_FALSE：本线程现在在 MTA 里。
        0 | S_FALSE_HRESULT => Ok(()),
        // 宿主已经把本线程初始化成 STA 了：公寓是存在的，激活与轮询照样能用。
        RPC_E_CHANGED_MODE => Ok(()),
        other => Err(format!(
            "WinRT 不可用：CoInitializeEx 失败（HRESULT 0x{other:08X}）"
        )),
    }
}

/// 确保当前线程有公寓。失败 → `HostLimit`（这是宿主/会话限制，不是识别失败）。
pub(super) fn ensure_apartment() -> Result<(), DeviceError> {
    APARTMENT.with(|state| match state {
        Ok(()) => Ok(()),
        Err(reason) => Err(DeviceError::HostLimit {
            detail: reason.clone(),
        }),
    })
}

/// 探测「本机能不能建出 OCR 引擎」，结果缓存（见 [`OCR_ENGINE_PROBE`]）。
pub(super) fn ocr_engine_probe() -> &'static Result<(), String> {
    OCR_ENGINE_PROBE.get_or_init(|| {
        // 建引擎本身就要激活 WinRT 类，也得有公寓。
        if let Err(reason) = ensure_apartment() {
            return Err(reason.to_string());
        }
        match OcrEngine::TryCreateFromUserProfileLanguages() {
            Ok(_) => Ok(()),
            Err(error) => {
                let message = format!(
                    "建不出 Windows.Media.Ocr 引擎（HRESULT 0x{:08X}）：系统可能没装 OCR 语言包\
                     （设置 → 时间和语言 → 语言 → 添加语言时勾选“光学字符识别”），或当前会话受限",
                    error.code().0
                );
                tracing::debug!(%message, "OCR 引擎探测失败");
                Err(message)
            }
        }
    })
}

/// 建一个 OCR 引擎实例。**每次 OCR 现建**，不缓存对象：`OcrEngine` 不是 `Send`，把实例揣在
/// 静态里会被迫处理跨线程/公寓问题，而建一个引擎只要几毫秒。
pub(super) fn create_ocr_engine() -> Result<OcrEngine, DeviceError> {
    if let Err(reason) = ocr_engine_probe() {
        return Err(DeviceError::HostLimit {
            detail: reason.clone(),
        });
    }
    let engine = OcrEngine::TryCreateFromUserProfileLanguages();
    engine.map_err(|error| DeviceError::HostLimit {
        detail: format!(
            "建不出 Windows.Media.Ocr 引擎（HRESULT 0x{:08X}）：{error}",
            error.code().0
        ),
    })
}

/// 本机装了哪些 OCR 识别语言（返回 BCP-47 标签，例如 `en-US`、`zh-Hans-CN`）。
///
/// 这是"中文到底能不能识别"的**唯一实测口径**：语言清单里有中文标签，才说明这台机器装了
/// 中文 OCR 语言包；`TryCreateFromUserProfileLanguages` 走的是**用户配置的**语言，与这个
/// 全集不是一回事（用户可以只让引擎认英文）。所以两条都要看：
///
/// - 引擎建不出来 → `Err`（与 [`ocr_engine_probe`] 同源的 `HostLimit` 文案）；
/// - 引擎能建、清单里没有中文 → 引擎能用，只是**认不了中文**（不是错误，是事实）。
pub(super) fn available_ocr_languages() -> Result<Vec<String>, String> {
    if let Err(reason) = ocr_engine_probe() {
        return Err(reason.clone());
    }
    let languages = OcrEngine::AvailableRecognizerLanguages().map_err(|error| {
        format!(
            "OcrEngine::AvailableRecognizerLanguages 失败（HRESULT 0x{:08X}）：{error}",
            error.code().0
        )
    })?;
    let count = languages.Size().map_err(|error| {
        format!(
            "IVectorView<Language>::Size 失败（HRESULT 0x{:08X}）：{error}",
            error.code().0
        )
    })?;
    let mut tags = Vec::with_capacity(count as usize);
    for index in 0..count {
        let language = languages.GetAt(index).map_err(|error| {
            format!(
                "IVectorView<Language>::GetAt({index}) 失败（HRESULT 0x{:08X}）：{error}",
                error.code().0
            )
        })?;
        let tag = language.LanguageTag().map_err(|error| {
            format!(
                "Language::LanguageTag 失败（HRESULT 0x{:08X}）：{error}",
                error.code().0
            )
        })?;
        tags.push(tag.to_string_lossy());
    }
    Ok(tags)
}

/// 把 BGRA 字节变成 OCR 能吃的 `SoftwareBitmap`。
///
/// `CreateCopyWithAlphaFromBuffer` 收的是 `IBuffer` 而不是 `&[u8]`，所以中间用 `DataWriter`
/// （`WriteBytes` + `DetachBuffer`）转一道 —— 这是 `Storage_Streams` 这个 feature 的唯一用途。
///
/// alpha 用 [`BitmapAlphaMode::Ignore`]：GDI 的 `BI_RGB` DIB **不定义** alpha 字节，
/// 按 `Premultiplied` 解释会把那些垃圾值当成"已经乘过 alpha 的颜色"进而压暗，深色文字容易糊掉。
pub(super) fn software_bitmap_from_bgra(
    width: u32,
    height: u32,
    bgra: &[u8],
) -> Result<SoftwareBitmap, DeviceError> {
    let writer = DataWriter::new().map_err(|error| DeviceError::Failed {
        message: format!(
            "DataWriter::new 失败（HRESULT 0x{:08X}）：{error}",
            error.code().0
        ),
    })?;
    writer
        .WriteBytes(bgra)
        .map_err(|error| DeviceError::Failed {
            message: format!(
                "DataWriter::WriteBytes 失败（HRESULT 0x{:08X}）：{error}",
                error.code().0
            ),
        })?;
    let buffer = writer.DetachBuffer().map_err(|error| DeviceError::Failed {
        message: format!(
            "DataWriter::DetachBuffer 失败（HRESULT 0x{:08X}）：{error}",
            error.code().0
        ),
    })?;
    SoftwareBitmap::CreateCopyWithAlphaFromBuffer(
        &buffer,
        BitmapPixelFormat::Bgra8,
        width as i32,
        height as i32,
        BitmapAlphaMode::Ignore,
    )
    .map_err(|error| DeviceError::Failed {
        message: format!(
            "SoftwareBitmap::CreateCopyWithAlphaFromBuffer 失败（HRESULT 0x{:08X}）：{error}",
            error.code().0
        ),
    })
}

/// 一帧 BGRA8 → WinRT OCR → **未截断**的识别文本。
///
/// 错误分流（这条是硬要求，不许把两者混成一个空串）：
/// - 引擎建不出来（没语言包 / 会话受限）、图像超过引擎上限 → [`DeviceError::HostLimit`]；
/// - 交给引擎之后的任何一步失败（建位图、异步操作超时、取结果）→ [`DeviceError::Failed`]。
///
/// 空字符串是**合法**返回值：那表示"这一帧里没识别到字"。
pub(super) fn recognize_bgra(width: u32, height: u32, bgra: &[u8]) -> Result<String, DeviceError> {
    if width == 0 || height == 0 {
        return Err(DeviceError::Failed {
            message: format!("OCR 输入尺寸非法：{width}x{height}"),
        });
    }
    let expected = width as usize * height as usize * 4;
    if bgra.len() < expected {
        return Err(DeviceError::Failed {
            message: format!(
                "OCR 像素缓冲区长度不对：期望 {expected} 字节，实际 {}",
                bgra.len()
            ),
        });
    }
    ensure_apartment()?;
    let engine = create_ocr_engine()?;

    // 引擎对图像边长有上限（多数机器 10000+，见 `OcrEngine::MaxImageDimension`）。超了先拒，
    // 而不是让它返回一个说不清的失败 —— 那种失败会被上层当成"识别出错"，排查方向就错了。
    match OcrEngine::MaxImageDimension() {
        Ok(limit) if width > limit || height > limit => {
            return Err(DeviceError::HostLimit {
                detail: format!("OCR 单边上限 {limit} 像素，当前图像 {width}x{height}"),
            });
        }
        Ok(_) => {}
        Err(error) => {
            tracing::debug!(%error, "读不到 OcrEngine::MaxImageDimension，跳过尺寸预检");
        }
    }

    let bitmap = software_bitmap_from_bgra(width, height, &bgra[..expected])?;
    let operation = engine
        .RecognizeAsync(&bitmap)
        .map_err(|error| DeviceError::Failed {
            message: format!(
                "OcrEngine::RecognizeAsync 失败（HRESULT 0x{:08X}）：{error}",
                error.code().0
            ),
        })?;

    // 等异步操作完成。`AsyncStatus` 的类型在 windows 0.62 里搬去了 `windows-future` crate
    // （没被 re-export），所以这里只比较 `.0` 与 `Started` 的数值，不命名那个类型。
    let deadline = Instant::now() + OCR_TIMEOUT;
    loop {
        let status = operation.Status().map_err(|error| DeviceError::Failed {
            message: format!(
                "读 OCR 异步操作状态失败（HRESULT 0x{:08X}）：{error}",
                error.code().0
            ),
        })?;
        if status.0 != ASYNC_STATUS_STARTED {
            break;
        }
        if Instant::now() >= deadline {
            return Err(DeviceError::Failed {
                message: format!(
                    "OCR 识别超时（{} 秒）：引擎没有在时限内完成",
                    OCR_TIMEOUT.as_secs()
                ),
            });
        }
        std::thread::sleep(OCR_POLL_INTERVAL);
    }

    let result = operation
        .GetResults()
        .map_err(|error| DeviceError::Failed {
            message: format!(
                "取 OCR 结果失败（HRESULT 0x{:08X}）：{error}",
                error.code().0
            ),
        })?;
    let text = result.Text().map_err(|error| DeviceError::Failed {
        message: format!(
            "读 OcrResult::Text 失败（HRESULT 0x{:08X}）：{error}",
            error.code().0
        ),
    })?;
    Ok(text.to_string_lossy())
}

/// 按 **char**（不是字节）截断，并标记是否真的丢掉了东西。
///
/// 按字节截会把中文/emoji 切成半个字符；`max_chars == 0` 时返回空串，且只要有字被丢掉就是
/// `truncated = true`（调用方明确要 0 个字符，那就别假装"没截断"）。
pub(super) fn truncate_ocr_text(text: String, max_chars: usize) -> OcrText {
    let mut chars = text.chars();
    let head: String = chars.by_ref().take(max_chars).collect();
    let truncated = chars.next().is_some();
    OcrText {
        text: head,
        truncated,
    }
}
