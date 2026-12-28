const CALLS: [&str; 1] = ["encoding_policy::identity"];

#[path = "crates/vb_http/src/transport/body.rs"]
mod body {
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
}
