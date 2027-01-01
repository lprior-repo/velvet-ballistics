#![forbid(unsafe_code, unused_must_use)]
#![deny(clippy::pedantic)]
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use vb_compile::vl_expr::{
    affine_wire,
    dense::{expand_score, prove_score},
    review::check_review,
    review::compact::expand_review,
    scoring::check_scoring,
};

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(code) => match writeln!(std::io::stderr().lock(), "{code}") {
            Ok(()) => ExitCode::FAILURE,
            Err(_) => ExitCode::from(2),
        },
    }
}

fn run() -> Result<(), &'static str> {
    let mut args = std::env::args_os().skip(1);
    let profile = args.next().ok_or("E_PROFILE")?;
    let file = PathBuf::from(args.next().ok_or("E_PATH")?);
    if profile == "affine" {
        let goals = PathBuf::from(args.next().ok_or("E_PATH")?);
        if args.next().is_some() {
            return Err("E_ARGS");
        }
        return affine(&file, &goals);
    }
    if args.next().is_some() || file.extension().and_then(|s| s.to_str()) != Some("vl") {
        return Err("E_ARGS");
    }
    let mut source = String::new();
    std::fs::File::open(file)
        .map_err(|_| "E_OPEN")?
        .take(16385)
        .read_to_string(&mut source)
        .map_err(|_| "E_READ")?;
    report(profile.to_str(), &source)
}

fn report(profile: Option<&str>, source: &str) -> Result<(), &'static str> {
    let mut out = std::io::stdout().lock();
    match profile {
        Some("expand-score") => write!(out, "{}", expand_score(source)?),
        Some("expand-review") => write!(out, "{}", expand_review(source)?),
        Some("dense-score") => writeln!(out, "pinned points={:?}", prove_score(source)?),
        Some("dense-review") => {
            let graph = expand_review(source)?;
            writeln!(out, "{:?}", check_review(&graph, 9_000_000)?)
        }
        Some("score") => writeln!(out, "points={:?}", check_scoring(source)?),
        Some("review") => writeln!(out, "{:?}", check_review(source, 9_000_000)?),
        _ => return Err("E_PROFILE"),
    }
    .map_err(|_| "E_WRITE")
}

fn affine(wire: &Path, goals: &Path) -> Result<(), &'static str> {
    let certificate = read_binary(wire, "w", 16_777_216)?;
    let obligations = read_binary(goals, "bin", 268_435_456)?;
    affine_wire::verify(&certificate, &obligations)?;
    writeln!(
        std::io::stdout().lock(),
        "verified affine implications only"
    )
    .map_err(|_| "E_WRITE")
}

fn read_binary(path: &Path, extension: &str, limit: u64) -> Result<Vec<u8>, &'static str> {
    if path.extension().and_then(|s| s.to_str()) != Some(extension) {
        return Err("E_ARGS");
    }
    let file = std::fs::File::open(path).map_err(|_| "E_OPEN")?;
    let size = file.metadata().map_err(|_| "E_READ")?.len();
    if size == 0 || size > limit {
        return Err("E_SIZE");
    }
    let cap = size.checked_add(1).ok_or("E_SIZE")?;
    let mut bytes = Vec::new();
    let bound = usize::try_from(cap).map_err(|_| "E_SIZE")?;
    bytes.try_reserve_exact(bound).map_err(|_| "E_SIZE")?;
    file.take(cap)
        .read_to_end(&mut bytes)
        .map_err(|_| "E_READ")?;
    if u64::try_from(bytes.len()) != Ok(size) {
        return Err("E_SIZE");
    }
    Ok(bytes)
}
