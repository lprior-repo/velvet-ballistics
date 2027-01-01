use super::{Check, Read, Write};
use std::ffi::OsStr;
use vb_compile::vl::compile_batch;

pub(super) fn emit(
    out: &mut impl Write,
    text: &str,
    cmd: Option<&OsStr>,
    path: Option<&OsStr>,
) -> Check<()> {
    let plan = compile_batch(text.as_bytes())?;
    match (cmd.and_then(OsStr::to_str), path) {
        (Some("check"), None) => writeln!(out, "ok lanes={} work={}", plan.lanes(), plan.work()),
        (Some("run"), Some(path)) => {
            let rows = read_rows(path, plan.work())?;
            let mut result = vec![0; plan.count(&rows)?];
            let _calls = plan.execute(&rows, &mut result)?;
            out.write_all(&result)
        }
        _ => return Err("E_ARGS".into()),
    }
    .and_then(|()| out.flush())
    .map_err(|_| "E_WRITE".into())
}

fn read_rows(path: &OsStr, work: usize) -> Check<Vec<u8>> {
    let size = work.checked_add(1).ok_or("E_SIZE")?;
    let mut rows = Vec::with_capacity(size);
    std::fs::File::open(path)
        .map_err(|_| "E_OPEN")?
        .take(u64::try_from(size).map_err(|_| "E_SIZE")?)
        .read_to_end(&mut rows)
        .map_err(|_| "E_READ")?;
    Ok(rows)
}

pub(super) fn fold(
    out: &mut impl Write,
    text: &str,
    cmd: Option<&OsStr>,
    path: Option<&OsStr>,
) -> Check<()> {
    use vb_compile::vl::{FoldValue, compile_fold};
    let plan = compile_fold(text.as_bytes())?;
    match (cmd.and_then(OsStr::to_str), path) {
        (Some("check"), None) => writeln!(out, "ok profile=fold max={}", plan.max_items()),
        (Some("run"), Some(path)) => {
            let rows = read_rows(path, plan.max_items())?;
            match plan.execute(&rows)? {
                FoldValue::Count(n) => writeln!(out, "{n}"),
                FoldValue::Bool(b) => writeln!(out, "{b}"),
            }
        }
        _ => return Err("E_ARGS".into()),
    }
    .and_then(|()| out.flush())
    .map_err(|_| "E_WRITE".into())
}
