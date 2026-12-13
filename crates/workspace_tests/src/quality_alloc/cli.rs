//! Argument parsing for `quality-alloc`. Accepts exactly `alloc-check --suite hotpath`.

use std::ffi::OsString;

pub(crate) const USAGE: &str = "usage: quality-alloc alloc-check --suite hotpath";

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Suite {
    Hotpath,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Command {
    AllocCheck(Suite),
}

/// Parses the arguments that follow the program name.
pub(crate) fn parse<I>(args: I) -> Result<Command, &'static str>
where
    I: IntoIterator<Item = OsString>,
{
    let args: Vec<OsString> = args.into_iter().collect();
    match args.as_slice() {
        [command, flag, suite]
            if command.to_str() == Some("alloc-check")
                && flag.to_str() == Some("--suite")
                && suite.to_str() == Some("hotpath") =>
        {
            Ok(Command::AllocCheck(Suite::Hotpath))
        }
        _ => Err(USAGE),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_only_exact_hotpath_invocation() {
        let ok = parse(["alloc-check", "--suite", "hotpath"].map(OsString::from));
        assert_eq!(ok, Ok(Command::AllocCheck(Suite::Hotpath)));
        let extra = parse(["alloc-check", "--suite", "hotpath", "x"].map(OsString::from));
        assert_eq!(extra, Err(USAGE));
        let unknown = parse(["alloc-check", "--suite", "cold"].map(OsString::from));
        assert_eq!(unknown, Err(USAGE));
    }
}
