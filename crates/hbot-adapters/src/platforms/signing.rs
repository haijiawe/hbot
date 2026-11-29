//! 平台适配器共用的签名、摘要与加解密工具。
//!
//! 这里只放协议需要的**纯函数**，不碰网络、不读配置：
//! - Webhook / 飞书 / 钉钉的摘要与 HMAC；
//! - 企业微信回调的 SHA1 签名与 AES-256-CBC；
//! - 查询串百分号编码。
//!
//! 所有密钥都由调用方传入，函数本身不缓存、不打印。

use aes::Aes256;
use base64::Engine;
use cbc::cipher::block_padding::Pkcs7;
use cbc::cipher::{BlockDecryptMut, BlockEncryptMut, KeyIvInit};
use sha1::Sha1;
use sha2::{Digest, Sha256};

type Aes256CbcDec = cbc::Decryptor<Aes256>;
type Aes256CbcEnc = cbc::Encryptor<Aes256>;

/// 十六进制小写摘要。
pub fn sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    hex(&hasher.finalize())
}

/// SHA-256 摘要，返回 32 字节密钥（飞书 Encrypt Key 的派生方式）。
pub fn sha256_key(raw: &str) -> [u8; 32] {
    let digest = Sha256::digest(raw.as_bytes());
    let mut key = [0u8; 32];
    key.copy_from_slice(&digest);
    key
}

/// 十六进制小写 SHA1。
pub fn sha1_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha1::new();
    hasher.update(bytes);
    hex(&hasher.finalize())
}

/// HMAC-SHA256，输出十六进制小写。
pub fn hmac_sha256_hex(key: &[u8], message: &[u8]) -> String {
    // RFC 2104：key 超过 block（64 字节）先摘要；两侧补齐到 64 字节。
    let mut key_block = [0u8; 64];
    if key.len() > 64 {
        let mut hasher = Sha256::new();
        hasher.update(key);
        key_block[..32].copy_from_slice(&hasher.finalize());
    } else {
        key_block[..key.len()].copy_from_slice(key);
    }
    let mut inner = Sha256::new();
    let mut outer = Sha256::new();
    let mut ipad = [0x36u8; 64];
    let mut opad = [0x5cu8; 64];
    for (index, byte) in key_block.iter().enumerate() {
        ipad[index] ^= byte;
        opad[index] ^= byte;
    }
    inner.update(ipad);
    inner.update(message);
    outer.update(opad);
    outer.update(inner.finalize());
    hex(&outer.finalize())
}

/// 常量时间比较两个字节串（签名校验用，不要用 `==`）。
pub fn constant_time_eq(left: &[u8], right: &[u8]) -> bool {
    if left.len() != right.len() {
        return false;
    }
    let mut difference = 0u8;
    for (a, b) in left.iter().zip(right) {
        difference |= a ^ b;
    }
    difference == 0
}

/// 常量时间比较两个十六进制小写串。
pub fn constant_time_hex_eq(left: &str, right: &str) -> bool {
    constant_time_eq(left.as_bytes(), right.as_bytes())
}

/// 查询参数百分号编码（RFC 3986 unreserved 原样）。
pub fn percent_encode(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for byte in raw.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~') {
            out.push(char::from(byte));
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

/// 解码企业微信的 `EncodingAESKey`（43 字符 + `=` 填充 → 32 字节）。
pub fn decode_aes_key(raw: &str) -> Result<[u8; 32], String> {
    let raw = raw.trim();
    if raw.len() != 43 {
        return Err(format!(
            "EncodingAESKey 必须是 43 个字符，实际 {}",
            raw.len()
        ));
    }
    let mut padded = raw.to_owned();
    padded.push('=');
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(padded)
        .map_err(|error| format!("EncodingAESKey 不是合法 base64：{error}"))?;
    let key: [u8; 32] = bytes
        .try_into()
        .map_err(|_| "EncodingAESKey 解码后必须是 32 字节".to_owned())?;
    Ok(key)
}

/// AES-256-CBC 解密（企业微信回调），使用 key 前 16 字节作为 IV。
pub fn aes256_cbc_decrypt(key: &[u8; 32], ciphertext: &[u8]) -> Result<Vec<u8>, String> {
    let iv: [u8; 16] = key[..16]
        .try_into()
        .map_err(|_| "AES IV 初始化失败".to_owned())?;
    aes256_cbc_decrypt_with_iv(key, &iv, ciphertext)
}

/// AES-256-CBC 解密，显式 IV（飞书回调把 IV 放在密文前 16 字节）。
pub fn aes256_cbc_decrypt_with_iv(
    key: &[u8; 32],
    iv: &[u8; 16],
    ciphertext: &[u8],
) -> Result<Vec<u8>, String> {
    if ciphertext.is_empty() || !ciphertext.len().is_multiple_of(16) {
        return Err("密文长度必须是 16 的倍数".to_owned());
    }
    let mut buffer = ciphertext.to_vec();
    let plain = Aes256CbcDec::new(&(*key).into(), &(*iv).into())
        .decrypt_padded_mut::<Pkcs7>(&mut buffer)
        .map_err(|error| format!("AES 解密失败：{error}"))?;
    Ok(plain.to_vec())
}

/// AES-256-CBC 加密（企业微信被动回复），返回带 PKCS#7 填充的密文。
pub fn aes256_cbc_encrypt(key: &[u8; 32], plaintext: &[u8]) -> Result<Vec<u8>, String> {
    let iv: [u8; 16] = key[..16]
        .try_into()
        .map_err(|_| "AES IV 初始化失败".to_owned())?;
    let buffer =
        Aes256CbcEnc::new(&(*key).into(), &iv.into()).encrypt_padded_vec_mut::<Pkcs7>(plaintext);
    Ok(buffer)
}

/// 企业微信回调签名：`sha1(sort(token, timestamp, nonce, encrypt))`。
pub fn wecom_signature(token: &str, timestamp: &str, nonce: &str, encrypt: &str) -> String {
    let mut parts = [token, timestamp, nonce, encrypt];
    parts.sort_unstable();
    sha1_hex(parts.concat().as_bytes())
}

fn hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        out.push_str(&format!("{byte:02x}"));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::{
        aes256_cbc_decrypt, aes256_cbc_encrypt, constant_time_eq, decode_aes_key, hmac_sha256_hex,
        percent_encode, sha256_hex, wecom_signature,
    };

    #[test]
    fn digest_and_hmac_match_known_vectors() {
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            hmac_sha256_hex(b"key", b"The quick brown fox jumps over the lazy dog"),
            "f7bc83f430538424b13298e6aa6fb143ef4d59a14946175997479dbc2d1a3cd8"
        );
        assert!(constant_time_eq(b"a", b"a"));
        assert!(!constant_time_eq(b"a", b"b"));
    }

    #[test]
    fn aes_round_trips_and_signature_is_sorted() {
        let key = [7u8; 32];
        let plaintext = b"hello wecom";
        let ciphertext = aes256_cbc_encrypt(&key, plaintext).unwrap();
        assert_eq!(aes256_cbc_decrypt(&key, &ciphertext).unwrap(), plaintext);
        assert_eq!(
            wecom_signature("t", "1", "n", "e"),
            wecom_signature("e", "n", "1", "t")
        );
    }

    #[test]
    fn percent_encoding_keeps_unreserved() {
        assert_eq!(percent_encode("a-b_c.d~e f"), "a-b_c.d~e%20f");
        assert!(decode_aes_key("short").is_err());
    }
}
