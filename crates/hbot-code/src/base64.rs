//! 标准 base64（RFC 4648 §4）编码 —— 设备截图与 `ctx.files.readBytes` 共用。
//!
//! 实现只有一份：`hbot_core::base64`（出站附件也要用它编码，放 core 才不会让
//! `hbot-adapters` 再抄一遍）。这里只是把名字留成 crate 内的旧调用点。

pub(crate) use hbot_core::base64_encode;

/// 标准 base64 解码（RFC 4648 §4，允许 `=` 填充与换行）。
///
/// 只给 `ctx.files.writeBytes` 用：JS 侧传 base64 字符串比传一百万个数字更省内存。
/// 非法字符、长度不对、填充位置不对都返回 `Err`，不做“尽量解一点”的宽容。
pub(crate) fn base64_decode(text: &str) -> Result<Vec<u8>, String> {
    let mut output = Vec::with_capacity(text.len() / 4 * 3 + 3);
    let mut chunk = [0_u8; 4];
    let mut count = 0_usize;
    let mut padding = 0_usize;

    for byte in text.bytes() {
        if byte == b'\r' || byte == b'\n' || byte == b' ' || byte == b'\t' {
            continue;
        }
        let value = match byte {
            b'A'..=b'Z' => byte - b'A',
            b'a'..=b'z' => byte - b'a' + 26,
            b'0'..=b'9' => byte - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            b'=' => {
                padding += 1;
                0
            }
            _ => return Err(format!("base64 里有非法字符：0x{byte:02x}")),
        };
        if padding > 0 && byte != b'=' {
            return Err("base64 的填充符只能出现在末尾".to_owned());
        }
        chunk[count] = value;
        count += 1;
        if count == 4 {
            output.push((chunk[0] << 2) | (chunk[1] >> 4));
            if padding < 2 {
                output.push((chunk[1] << 4) | (chunk[2] >> 2));
            }
            if padding == 0 {
                output.push((chunk[2] << 6) | chunk[3]);
            }
            count = 0;
            if padding > 0 {
                padding = 4;
            }
        }
    }
    if count != 0 {
        return Err("base64 长度不是 4 的倍数".to_owned());
    }
    Ok(output)
}
