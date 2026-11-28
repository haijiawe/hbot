//! 行范围读写：不整文件入内存，按字节上限收尾，原子替换。
//!
//! 行分隔只用 `\n`，行尾 `\r` 原样保留；截断点优先退到整行，单行超限时才在 UTF-8
//! 字符边界切。

use std::fs;
use std::io::{self, BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use hbot_core::{FileError, LineRange};

/// 逐行读一段范围，不把整个文件放进内存。
///
/// 三条判据：
/// 1. **按字节上限收尾，且不切断字符** —— 截断点退到上一行的行尾（整行为单位），
///    只有「单独一行就超上限」时才在字符边界上切，绝不产出半个 UTF-8 字符；
/// 2. **`truncated` 的语义是「你要的还没给完」**：撞到字节上限，或者范围到 endLine
///    而文件后面还有内容，都算；到 EOF 正好读完不算；
/// 3. 行分隔只用 `\n`，行尾的 `\r` 原样保留（CRLF 文件的读取结果与原始字节一致）。
pub(super) fn read_line_range(
    resolved: &Path,
    path: &str,
    range: LineRange,
    max_bytes: usize,
) -> Result<(Vec<u8>, bool), FileError> {
    let file = fs::File::open(resolved).map_err(|error| match error.kind() {
        io::ErrorKind::NotFound => FileError::NotFound {
            path: path.to_owned(),
        },
        _ => FileError::Failed {
            message: format!("{path}: {error}"),
        },
    })?;
    let mut reader = BufReader::new(file);
    let mut line = Vec::new();
    let mut out = Vec::new();
    let mut line_no: u64 = 0;
    let mut truncated = false;
    loop {
        line.clear();
        let read = reader
            .read_until(b'\n', &mut line)
            .map_err(|error| FileError::Failed {
                message: format!("{path}: {error}"),
            })?;
        if read == 0 {
            break;
        }
        line_no += 1;
        if line_no < range.start {
            continue;
        }
        if line_no > range.end {
            truncated = true;
            break;
        }
        if out.len() + line.len() > max_bytes {
            let room = max_bytes.saturating_sub(out.len());
            out.extend_from_slice(&line[..char_boundary(&line, room)]);
            truncated = true;
            break;
        }
        out.extend_from_slice(&line);
    }
    Ok((out, truncated))
}

/// 从 `limit` 往回退到最近的 UTF-8 字符边界（切在字符中间会让整段读变成「不是 UTF-8」）。
pub(super) fn char_boundary(bytes: &[u8], limit: usize) -> usize {
    let mut end = limit.min(bytes.len());
    while end > 0 && end < bytes.len() && (bytes[end] & 0xC0) == 0x80 {
        end -= 1;
    }
    end
}

/// 把 `range` 那几行替换成 `text`，其余行按字节原样复制到 tmp，再整体 rename 过去。
///
/// 行尾规则：被替换段连同它自己的终止符一起移除；`text` 不以换行结尾就补上**该段最后
/// 一行**的终止符。这样 CRLF 项目改一行不会变成全文件 diff，空的末行也不会凭空多一个
/// 换行。范围起点超过文件行数时报错，不静默追加到末尾 —— 「替换第 100 行」在 5 行的
/// 文件上应该是用户发现自己的错误，而不是文件被悄悄改了。
pub(super) fn write_line_range(
    resolved: &Path,
    path: &str,
    text: &str,
    range: LineRange,
) -> Result<(), FileError> {
    let file = fs::File::open(resolved).map_err(|error| match error.kind() {
        io::ErrorKind::NotFound => FileError::NotFound {
            path: path.to_owned(),
        },
        _ => FileError::Failed {
            message: format!("{path}: {error}"),
        },
    })?;
    let parent = resolved.parent().unwrap_or_else(|| Path::new("."));
    let tmp_path = temp_path(parent);
    let tmp_file = fs::File::create(&tmp_path).map_err(|error| FileError::Failed {
        message: format!("{path}: 建不了临时文件：{error}"),
    })?;
    let mut reader = BufReader::new(file);
    let mut writer = std::io::BufWriter::new(tmp_file);
    let outcome = copy_lines(&mut reader, &mut writer, text, range);
    let finish = outcome.and_then(|()| {
        writer.flush().map_err(|error| FileError::Failed {
            message: format!("{path}: 写入临时文件失败：{error}"),
        })?;
        Ok(())
    });
    if let Err(error) = finish {
        drop(writer);
        let _ = fs::remove_file(&tmp_path);
        return Err(error);
    }
    // 先落盘再改名：rename 成功而数据还在页缓存里，掉电后会得到一个空文件。
    let flushed = {
        let file = writer.into_inner().map_err(|error| FileError::Failed {
            message: format!("{path}: 收尾临时文件失败：{}", error.error()),
        })?;
        file.sync_all()
    };
    if let Err(error) = flushed {
        let _ = fs::remove_file(&tmp_path);
        return Err(FileError::Failed {
            message: format!("{path}: 落盘失败：{error}"),
        });
    }
    if let Err(error) = rename_with_retry(&tmp_path, resolved) {
        let _ = fs::remove_file(&tmp_path);
        return Err(FileError::Failed {
            message: format!("{path}: 替换原文件失败：{error}"),
        });
    }
    Ok(())
}

fn copy_lines<R: BufRead, W: Write>(
    reader: &mut R,
    writer: &mut W,
    text: &str,
    range: LineRange,
) -> Result<(), FileError> {
    let mut line = Vec::new();
    let mut line_no: u64 = 0;
    let mut seen_start = false;
    let mut wrote = false;
    let mut terminator = "";
    loop {
        line.clear();
        let read = reader
            .read_until(b'\n', &mut line)
            .map_err(|error| FileError::Failed {
                message: format!("读原文失败：{error}"),
            })?;
        if read == 0 {
            break;
        }
        line_no += 1;
        if line_no < range.start {
            writer.write_all(&line).map_err(write_failed)?;
            continue;
        }
        seen_start = true;
        terminator = line_terminator(&line);
        if line_no < range.end {
            continue;
        }
        if wrote {
            // 替换段已经写完，后面都是未触碰的行：按字节原样复制（行尾也不动）。
            writer.write_all(&line).map_err(write_failed)?;
            continue;
        }
        write_replacement(writer, text, terminator)?;
        wrote = true;
    }
    if !seen_start {
        return Err(FileError::Invalid {
            message: format!("文件只有 {line_no} 行，startLine 是 {}", range.start),
        });
    }
    if !wrote {
        // 范围越过 EOF：替换段一直到文件末尾，终止符取最后一行自己的。
        write_replacement(writer, text, terminator)?;
    }
    Ok(())
}

fn write_replacement<W: Write>(
    writer: &mut W,
    text: &str,
    terminator: &str,
) -> Result<(), FileError> {
    writer.write_all(text.as_bytes()).map_err(write_failed)?;
    if !text.ends_with('\n') && !terminator.is_empty() {
        writer
            .write_all(terminator.as_bytes())
            .map_err(write_failed)?;
    }
    Ok(())
}

fn line_terminator(line: &[u8]) -> &'static str {
    if line.ends_with(b"\r\n") {
        "\r\n"
    } else if line.ends_with(b"\n") {
        "\n"
    } else {
        ""
    }
}

fn write_failed(error: io::Error) -> FileError {
    FileError::Failed {
        message: format!("写临时文件失败：{error}"),
    }
}

fn temp_path(parent: &Path) -> PathBuf {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let seq = NEXT.fetch_add(1, Ordering::Relaxed);
    parent.join(format!(".hbot-files-tmp-{}-{seq}", std::process::id()))
}

/// Windows 上目标被编辑器/杀软短暂占用时 `rename` 会 `EPERM`；有界重试，不做无限等待。
fn rename_with_retry(from: &Path, to: &Path) -> io::Result<()> {
    let mut last = None;
    for attempt in 0..20_u64 {
        match fs::rename(from, to) {
            Ok(()) => return Ok(()),
            Err(error)
                if matches!(
                    error.kind(),
                    io::ErrorKind::PermissionDenied | io::ErrorKind::AlreadyExists
                ) =>
            {
                last = Some(error);
                std::thread::sleep(std::time::Duration::from_millis(20 * (attempt + 1)));
            }
            Err(error) => return Err(error),
        }
    }
    Err(last.unwrap_or_else(|| io::Error::other("rename retries exhausted")))
}
