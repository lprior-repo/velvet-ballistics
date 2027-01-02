//! Canonical byte and text encodings shared by JSON and built-ins.

use crate::value::scalar::{EvalError, EvalResult};

const BASE64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

#[must_use]
pub fn encode64(bytes: &[u8]) -> String {
    let capacity = bytes
        .len()
        .saturating_add(2)
        .checked_div(3)
        .unwrap_or(usize::MAX)
        .saturating_mul(4);
    let mut out = String::with_capacity(capacity);
    for chunk in bytes.chunks(3) {
        let a = chunk.first().copied().unwrap_or(0);
        let b = chunk.get(1).copied().unwrap_or(0);
        let c = chunk.get(2).copied().unwrap_or(0);
        let n = (u32::from(a) << 16) | (u32::from(b) << 8) | u32::from(c);
        for shift in [18, 12, 6, 0] {
            let index = usize::try_from((n >> shift) & 63).unwrap_or(0);
            out.push(char::from(BASE64.get(index).copied().unwrap_or(b'A')));
        }
        let len = out.len();
        match chunk.len() {
            1 => {
                out.replace_range(len.saturating_sub(2)..len, "==");
            }
            2 => {
                out.replace_range(len.saturating_sub(1)..len, "=");
            }
            _ => {}
        }
    }
    out
}

pub fn decode64(text: &str) -> Option<Vec<u8>> {
    let bytes = text.as_bytes();
    if !bytes.len().is_multiple_of(4) {
        return None;
    }
    let mut out = Vec::with_capacity(bytes.len().checked_div(4)?.saturating_mul(3));
    for (index, chunk) in bytes.chunks(4).enumerate() {
        let last = index.checked_add(1) == Some(bytes.len().checked_div(4)?);
        let pad = chunk.iter().rev().take_while(|b| **b == b'=').count();
        let data_len = chunk.len().checked_sub(pad)?;
        if pad > 2 || (!last && pad != 0) || chunk.get(..data_len)?.contains(&b'=') {
            return None;
        }
        let mut n: u32 = 0;
        for (position, byte) in chunk.iter().copied().enumerate() {
            let value = if position >= chunk.len().checked_sub(pad)? {
                0
            } else {
                u32::try_from(BASE64.iter().position(|candidate| *candidate == byte)?).ok()?
            };
            n = (n << 6) | value;
        }
        out.push(u8::try_from((n >> 16) & 0xff).ok()?);
        if pad < 2 {
            out.push(u8::try_from((n >> 8) & 0xff).ok()?);
        }
        if pad == 0 {
            out.push(u8::try_from(n & 0xff).ok()?);
        }
        let start = out.len().checked_sub(3_usize.saturating_sub(pad))?;
        if encode64(out.get(start..)?) != std::str::from_utf8(chunk).ok()? {
            return None;
        }
    }
    // Checking the complete spelling also validates every unused pad bit.
    if encode64(&out) == text {
        Some(out)
    } else {
        None
    }
}

#[must_use]
pub fn hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len().saturating_mul(2));
    for byte in bytes {
        for nibble in [byte >> 4, byte & 15] {
            out.push(char::from(
                b"0123456789abcdef"
                    .get(usize::from(nibble))
                    .copied()
                    .unwrap_or(b'0'),
            ));
        }
    }
    out
}

pub fn unhex(text: &str) -> Option<Vec<u8>> {
    let bytes = text.as_bytes();
    if !bytes.len().is_multiple_of(2) {
        return None;
    }
    bytes
        .chunks(2)
        .map(|pair| {
            let high = digit(*pair.first()?)?;
            let low = digit(*pair.get(1)?)?;
            high.checked_mul(16)?.checked_add(low)
        })
        .collect()
}

fn digit(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => byte.checked_sub(b'0'),
        b'a'..=b'f' => byte.checked_sub(b'a')?.checked_add(10),
        _ => None,
    }
}

#[must_use]
pub fn uri_component(text: &str, reserved: bool) -> String {
    let mut out = String::new();
    for byte in text.bytes() {
        let safe = byte.is_ascii_alphanumeric()
            || b"-_.!~*'()".contains(&byte)
            || (reserved && b";/?:@&=+$,#".contains(&byte));
        if safe {
            out.push(char::from(byte));
        } else {
            out.push('%');
            out.push_str(&hex(&[byte]));
        }
    }
    out
}

pub fn uri_decode(text: &str) -> EvalResult<String> {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        let byte = bytes.get(at).copied().ok_or_else(EvalError::range)?;
        if byte == b'%' {
            let pair = bytes
                .get(
                    at.checked_add(1).ok_or_else(EvalError::range)?
                        ..at.checked_add(3).ok_or_else(EvalError::range)?,
                )
                .ok_or_else(EvalError::range)?;
            let decoded = unhex(std::str::from_utf8(pair).map_err(|_| EvalError::range())?)
                .ok_or_else(EvalError::range)?;
            out.extend_from_slice(&decoded);
            at = at.checked_add(3).ok_or_else(EvalError::range)?;
        } else {
            out.push(byte);
            at = at.checked_add(1).ok_or_else(EvalError::range)?;
        }
    }
    String::from_utf8(out).map_err(|_| EvalError::new("E_URI", "invalid URI encoding"))
}

pub fn invalid_encoding() -> EvalError {
    EvalError::new("E_ENCODING", "invalid canonical encoding")
}

#[cfg(test)]
mod tests {
    use super::{decode64, encode64};

    #[test]
    fn rfc4648_vectors_are_canonical() {
        for (plain, encoded) in [
            ("", ""),
            ("f", "Zg=="),
            ("fo", "Zm8="),
            ("foo", "Zm9v"),
            ("foob", "Zm9vYg=="),
            ("fooba", "Zm9vYmE="),
            ("foobar", "Zm9vYmFy"),
        ] {
            assert_eq!(encode64(plain.as_bytes()), encoded);
            assert_eq!(decode64(encoded), Some(plain.as_bytes().to_vec()));
        }
    }

    #[test]
    fn nonzero_pad_bits_and_bad_padding_are_rejected() {
        for encoded in ["Zh==", "Zm==", "Zm9=", "Zg=", "Zg===", "=Zg==", "Zg==AAAA"] {
            assert_eq!(decode64(encoded), None, "{encoded}");
        }
    }
}
