use crate::AttemptFailure;
use std::io::Read;
use ureq::http::HeaderMap;

pub(super) fn check_encoding(headers: &HeaderMap) -> Result<(), AttemptFailure> {
    for value in headers.get_all("content-encoding") {
        let token = value
            .as_bytes()
            .try_into()
            .map_err(|_| AttemptFailure::Encoding)?;
        if !super::encoding_policy::identity(token, b"identity", b"IDENTITY") {
            return Err(AttemptFailure::Encoding);
        }
    }
    Ok(())
}

pub(super) fn json_media(headers: &HeaderMap) -> bool {
    let mut values = headers.get_all("content-type").iter();
    let Some(value) = values.next() else {
        return false;
    };
    if values.next().is_some() {
        return false;
    }
    let Ok(value) = value.to_str() else {
        return false;
    };
    let mut parts = value.split(';');
    let Some(media) = parts.next() else {
        return false;
    };
    let media = media.trim();
    if !media.eq_ignore_ascii_case("application/json")
        && !media.eq_ignore_ascii_case("application/vnd.github+json")
    {
        return false;
    }
    match (parts.next(), parts.next()) {
        (None, None) => true,
        (Some(charset), None) => {
            let Some((name, value)) = charset.trim().split_once('=') else {
                return false;
            };
            let value = value.trim();
            let unquoted = match (value.strip_prefix('"'), value.strip_suffix('"')) {
                (Some(without_first), Some(_)) => without_first.strip_suffix('"'),
                _ => Some(value),
            };
            name.trim().eq_ignore_ascii_case("charset")
                && matches!(unquoted, Some(v) if v.eq_ignore_ascii_case("utf-8"))
        }
        _ => false,
    }
}

pub(super) struct Body {
    pub(super) bytes: Vec<u8>,
    limit: usize,
    declared: Option<usize>,
}

impl Body {
    pub(super) fn new(limit: usize, declared: Option<usize>) -> Result<Self, AttemptFailure> {
        let mut bytes = Vec::new();
        let initial = declared.unwrap_or(0).min(limit).min(4096);
        bytes
            .try_reserve_exact(initial)
            .map_err(|_| AttemptFailure::Resources)?;
        Ok(Self {
            bytes,
            limit,
            declared,
        })
    }

    pub(super) fn request(&self) -> Result<usize, AttemptFailure> {
        self.limit
            .checked_sub(self.bytes.len())
            .and_then(|n| n.checked_add(1))
            .map(|n| n.min(4096))
            .ok_or(AttemptFailure::BodyLimit)
    }

    pub(super) fn complete(
        &mut self,
        buffer: &[u8],
        completion: std::io::Result<usize>,
    ) -> Result<bool, AttemptFailure> {
        let read = completion.map_err(map_io_error)?;
        if read == 0 {
            if self.declared.is_some_and(|n| n != self.bytes.len()) {
                return Err(AttemptFailure::Transport);
            }
            return Ok(true);
        }
        if read > self.limit.saturating_sub(self.bytes.len()) {
            return Err(AttemptFailure::BodyLimit);
        }
        let chunk = buffer.get(..read).ok_or(AttemptFailure::Transport)?;
        self.bytes
            .try_reserve(chunk.len())
            .map_err(|_| AttemptFailure::Resources)?;
        self.bytes.extend_from_slice(chunk);
        Ok(false)
    }
}

pub(super) fn read_body(
    mut reader: impl Read,
    limit: usize,
    declared: Option<usize>,
) -> Result<Vec<u8>, AttemptFailure> {
    let mut body = Body::new(limit, declared)?;
    let mut buffer = [0_u8; 4096];
    for _ in 0..=crate::limits::MAX_BODY_BYTES {
        let destination = buffer
            .get_mut(..body.request()?)
            .ok_or(AttemptFailure::BodyLimit)?;
        let completion = reader.read(destination);
        if body.complete(destination, completion)? {
            return Ok(body.bytes);
        }
    }
    Err(AttemptFailure::BodyLimit)
}

pub(super) fn declared_length(
    headers: &HeaderMap,
    limit: usize,
) -> Result<Option<usize>, AttemptFailure> {
    let mut values = headers.get_all("content-length").iter();
    let Some(value) = values.next() else {
        return Ok(None);
    };
    if values.next().is_some() || headers.contains_key("transfer-encoding") {
        return Err(AttemptFailure::Transport);
    }
    let value = value.to_str().map_err(|_| AttemptFailure::Transport)?;
    if value.is_empty() || !value.bytes().all(|b| b.is_ascii_digit()) {
        return Err(AttemptFailure::Transport);
    }
    let length = value
        .parse::<usize>()
        .map_err(|_| AttemptFailure::BodyLimit)?;
    if length > limit {
        return Err(AttemptFailure::BodyLimit);
    }
    Ok(Some(length))
}

fn map_io_error(error: std::io::Error) -> AttemptFailure {
    if matches!(
        error.kind(),
        std::io::ErrorKind::TimedOut | std::io::ErrorKind::WouldBlock
    ) {
        return AttemptFailure::Timeout;
    }
    match error
        .get_ref()
        .and_then(|inner| inner.downcast_ref::<ureq::Error>())
    {
        Some(ureq::Error::Timeout(_)) => AttemptFailure::Timeout,
        _ => AttemptFailure::Transport,
    }
}

#[cfg(test)]
mod wire_properties {
    use super::*;
    use proptest::prelude::*;
    use ureq::http::HeaderValue;

    proptest! {
        #[test]
        fn probe_window(limit in prop_oneof![0usize..10000, Just(usize::MAX)], used in 0usize..8192) {
            let mut body = Body::new(limit, None)?;
            body.bytes.resize(used, 0);
            let window = i128::try_from(limit)?.saturating_sub(i128::try_from(used)?).saturating_add(1);
            let expected = match usize::try_from(window) {
                Ok(n) if n > 0 => Ok(n.min(4096)),
                _ => Err(AttemptFailure::BodyLimit),
            };
            prop_assert_eq!(body.request(), expected);
        }

        #[test]
        fn length_headers(n in prop_oneof![0u128..2048, any::<u128>()], limit in 0usize..2048,
                          copies in 0usize..3, transfer in any::<bool>(), junk in any::<bool>()) {
            let mut headers = HeaderMap::new();
            let suffix = if junk { "x" } else { "" };
            let value = HeaderValue::from_str(&format!("00{n}{suffix}"))?;
            for _ in 0..copies {
                headers.append("content-length", value.clone());
            }
            if transfer {
                headers.insert("transfer-encoding", HeaderValue::from_static("chunked"));
            }
            let expected = match copies {
                0 => Ok(None),
                1 if !transfer && !junk && n <= u128::try_from(limit)? => Ok(Some(usize::try_from(n)?)),
                1 if !transfer && !junk => Err(AttemptFailure::BodyLimit),
                _ => Err(AttemptFailure::Transport),
            };
            prop_assert_eq!(declared_length(&headers, limit), expected);
        }
    }
}

#[cfg(test)]
proptest::proptest! {
    #[test]
    fn coding_matches_standard_ascii(
        spellings in proptest::collection::vec(proptest::prop_oneof![
            "[iI][dD][eE][nN][tT][iI][tT][yY]", "[a-zA-Z]{0,12}"], 0..6)
    ) {
        let mut headers = HeaderMap::new();
        for value in &spellings {
            headers.append("content-encoding", ureq::http::HeaderValue::from_str(value)?);
        }
        let plain = spellings.iter().all(|s| s.eq_ignore_ascii_case("identity"));
        proptest::prop_assert_eq!(check_encoding(&headers).is_ok(), plain);
    }
}
