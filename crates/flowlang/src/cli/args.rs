//! Strict parsing of the six command forms in "The compiler".

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Command {
    Fmt {
        file: String,
    },
    Contract {
        contract: String,
    },
    Check {
        file: String,
        contract: String,
    },
    Build {
        file: String,
        contract: String,
        out: String,
    },
    Verify {
        artifact: String,
        contract: String,
    },
    Explain {
        code: String,
    },
}

pub(crate) fn parse(args: &[String]) -> Result<Command, ()> {
    let Some((name, rest)) = args.split_first() else {
        return Err(());
    };
    match name.as_str() {
        "fmt" => one(rest).map(|file| Command::Fmt { file: file.clone() }),
        "contract" => one(rest).map(|contract| Command::Contract {
            contract: contract.clone(),
        }),
        "check" => source_contract(rest).map(|(file, contract)| Command::Check {
            file: file.clone(),
            contract: contract.clone(),
        }),
        "build" => build(rest),
        "verify" => source_contract(rest).map(|(artifact, contract)| Command::Verify {
            artifact: artifact.clone(),
            contract: contract.clone(),
        }),
        "explain" => one(rest).map(|code| Command::Explain { code: code.clone() }),
        _ => Err(()),
    }
}

fn one(args: &[String]) -> Result<&String, ()> {
    match args {
        [only] if !only.is_empty() => Ok(only),
        _ => Err(()),
    }
}

fn source_contract(args: &[String]) -> Result<(&String, &String), ()> {
    match args {
        [source, flag, contract] if flag == "--contract" && !source.is_empty() => {
            one(std::slice::from_ref(contract)).map(|contract| (source, contract))
        }
        _ => Err(()),
    }
}

fn build(args: &[String]) -> Result<Command, ()> {
    match args {
        [file, contract_flag, contract, out_flag, out]
            if contract_flag == "--contract"
                && out_flag == "--out"
                && !file.is_empty()
                && !contract.is_empty()
                && !out.is_empty() =>
        {
            Ok(Command::Build {
                file: file.clone(),
                contract: contract.clone(),
                out: out.clone(),
            })
        }
        _ => Err(()),
    }
}

#[cfg(test)]
mod tests {
    use super::{Command, parse};

    fn args(text: &str) -> Vec<String> {
        text.split_whitespace().map(str::to_owned).collect()
    }

    #[test]
    fn accepts_every_documented_command_form() {
        assert_eq!(
            parse(&args("fmt loose.vl")),
            Ok(Command::Fmt {
                file: "loose.vl".to_owned()
            })
        );
        assert_eq!(
            parse(&args("contract host.json")),
            Ok(Command::Contract {
                contract: "host.json".to_owned()
            })
        );
        assert_eq!(
            parse(&args("check flow.vl --contract host.json")),
            Ok(Command::Check {
                file: "flow.vl".to_owned(),
                contract: "host.json".to_owned()
            })
        );
        assert_eq!(
            parse(&args(
                "build flow.vl --contract host.json --out flow.artifact"
            )),
            Ok(Command::Build {
                file: "flow.vl".to_owned(),
                contract: "host.json".to_owned(),
                out: "flow.artifact".to_owned()
            })
        );
        assert_eq!(
            parse(&args("verify flow.artifact --contract host.json")),
            Ok(Command::Verify {
                artifact: "flow.artifact".to_owned(),
                contract: "host.json".to_owned()
            })
        );
        assert_eq!(
            parse(&args("explain E_DIV_ZERO")),
            Ok(Command::Explain {
                code: "E_DIV_ZERO".to_owned()
            })
        );
    }

    #[test]
    fn refuses_missing_extra_unknown_and_misordered_arguments() {
        for text in [
            "",
            "unknown",
            "fmt",
            "fmt a b",
            "fmt --contract host.json",
            "contract",
            "check flow.vl",
            "check flow.vl host.json",
            "check --contract host.json flow.vl",
            "check flow.vl --contract host.json extra",
            "check flow.vl --out host.json",
            "build flow.vl --contract host.json",
            "build flow.vl --out artifact --contract host.json",
            "build flow.vl --contract host.json --out",
            "verify artifact",
            "verify artifact --contract",
            "explain",
            "explain E_SIZE extra",
        ] {
            assert_eq!(parse(&args(text)), Err(()), "accepted {text:?}");
        }
    }

    #[test]
    fn refuses_empty_path_and_code_arguments() {
        for text in ["fmt ", "contract ", "explain "] {
            let mut input = args(text);
            input.push(String::new());
            assert_eq!(parse(&input), Err(()));
        }
    }
}
