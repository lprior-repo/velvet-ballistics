#![forbid(unsafe_code)]
#[path = "../quality_repro/mod.rs"]
mod quality_repro;

fn main() -> std::process::ExitCode {
    let args: Result<Vec<String>, _> = std::env::args_os()
        .skip(1)
        .map(std::ffi::OsString::into_string)
        .collect();
    match args {
        Ok(args) => {
            let refs: Vec<&str> = args.iter().map(String::as_str).collect();
            quality_repro::run(&refs)
        }
        Err(_) => quality_repro::run(&[]),
    }
}
