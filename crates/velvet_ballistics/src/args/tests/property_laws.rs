use crate::args;
use proptest::prelude::*;
use std::ffi::OsString;

const KNOWN_FLAG_COMMANDS: [&str; 22] = [
    "validate",
    "verify",
    "explain",
    "compile",
    "bench-run",
    "graph",
    "simulate",
    "run",
    "run-compiled",
    "submit",
    "inspect",
    "events",
    "replay",
    "resume",
    "incident",
    "retry",
    "cancel",
    "answer",
    "ai-context",
    "diff",
    "ipc-serve",
    "doctor",
];

/// All top-level subcommands recognized by `args::parse_args`.
const ALL_SUBCOMMANDS: [&str; 29] = [
    "help",
    "version",
    "agent-context",
    "ai-context",
    "status",
    "system",
    "action",
    "verify",
    "validate",
    "explain",
    "compile",
    "run",
    "run-compiled",
    "ipc-serve",
    "inspect",
    "events",
    "replay",
    "trace",
    "retry",
    "resume",
    "bench-run",
    "doctor",
    "answer",
    "graph",
    "diff",
    "incident",
    "simulate",
    "submit",
    "cancel",
];

fn to_os_args(argv: &[String]) -> Vec<OsString> {
    argv.iter().map(OsString::from).collect()
}

fn arb_adversarial_cli_token() -> impl Strategy<Value = String> {
    prop_oneof![
        Just(String::new()),
        Just(String::from("--")),
        Just(String::from("-")),
        Just(String::from("--help")),
        Just(String::from("-h")),
        Just(String::from("--json")),
        Just(String::from("--jsonl")),
        Just(String::from("--db")),
        Just(String::from("--db=")),
        Just(String::from("--emit")),
        Just(String::from("--emit=yaml")),
        Just(String::from("--emit=postcard")),
        Just(String::from("--deliver=stdout")),
        Just(String::from("--unknown=SECRET_VALUE")),
        Just(String::from("bad\0nul")),
        Just(String::from("--flag=\0secret")),
        Just(String::from("\x01\x02\x1b[31mctrl")),
        Just(String::from("list")),
        Just(String::from("inspect")),
        Just(String::from("status")),
        Just(String::from("1")),
        "[A-Za-z0-9_./:=+-]{0,24}",
        any::<String>(),
    ]
}

fn arb_unknown_flag_name() -> impl Strategy<Value = String> {
    "[a-z0-9_-]{1,16}".prop_map(|suffix| format!("--x-unknown-probe-{suffix}"))
}

fn arb_secret_value() -> impl Strategy<Value = String> {
    "[A-Za-z0-9_!@#$%^&*()+=:/.-]{1,32}".prop_map(|payload| format!("SECRET_TOKEN_{payload}"))
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]

    #[test]
    fn cli_parse_args_totality_on_arbitrary_argv_vectors(
        raw_argv in prop::collection::vec(any::<String>(), 0..=16),
        subcommand_idx in 0_usize..ALL_SUBCOMMANDS.len(),
        structured_tail in prop::collection::vec(arb_adversarial_cli_token(), 0..=12),
    ) {
        // 1. Completely arbitrary argv vector (including empty, NULs, control chars).
        let os_raw = to_os_args(&raw_argv);
        if let Err(err) = args::parse_args(&os_raw) {
            let formatted = err.to_string();
            prop_assert!(!formatted.is_empty());
        }

        // 2. Valid subcommand prefix followed by adversarial token soup.
        let subcommand = ALL_SUBCOMMANDS
            .get(subcommand_idx)
            .copied()
            .unwrap_or("validate");
        let mut structured = Vec::with_capacity(structured_tail.len().saturating_add(2));
        structured.push(String::from("velvet-ballistics"));
        structured.push(String::from(subcommand));
        structured.extend(structured_tail);
        let os_structured = to_os_args(&structured);
        if let Err(err) = args::parse_args(&os_structured) {
            let formatted = err.to_string();
            prop_assert!(!formatted.is_empty());
        }
    }

    #[test]
    fn cli_unknown_flag_never_leaks_secret_value_for_known_flag_commands(
        cmd_idx in 0_usize..KNOWN_FLAG_COMMANDS.len(),
        unknown_flag in arb_unknown_flag_name(),
        secret in arb_secret_value(),
    ) {
        let command = KNOWN_FLAG_COMMANDS
            .get(cmd_idx)
            .copied()
            .unwrap_or("validate");
        let flag_with_secret = format!("{unknown_flag}={secret}");
        let argv = [
            OsString::from("velvet-ballistics"),
            OsString::from(command),
            OsString::from(flag_with_secret),
        ];

        let parsed = args::parse_args(&argv);
        match parsed {
            Err(ref err @ args::ParseError::UnknownFlag { command: err_cmd, ref flag }) => {
                prop_assert_eq!(err_cmd, command);
                prop_assert_eq!(flag.as_str(), unknown_flag.as_str());
                prop_assert!(!flag.contains('='));
                prop_assert!(!flag.contains(secret.as_str()));
                let rendered = err.to_string();
                prop_assert!(
                    !rendered.contains(secret.as_str()),
                    "UnknownFlag Display leaked secret `{secret}` in `{rendered}`"
                );
            }
            other => {
                prop_assert!(
                    false,
                    "expected ParseError::UnknownFlag for `{command} {unknown_flag}=<secret>`, got {other:?}"
                );
            }
        }
    }

    #[test]
    fn cli_bespoke_commands_never_leak_secret_value_on_unknown_flag(
        bespoke_kind in 0_u8..6_u8,
        unknown_flag in arb_unknown_flag_name(),
        secret in arb_secret_value(),
    ) {
        let flag_with_secret = format!("{unknown_flag}={secret}");
        let argv: Vec<OsString> = match bespoke_kind {
            0 => vec![
                OsString::from("velvet-ballistics"),
                OsString::from("agent-context"),
                OsString::from(&flag_with_secret),
            ],
            1 => vec![
                OsString::from("velvet-ballistics"),
                OsString::from("status"),
                OsString::from(&flag_with_secret),
            ],
            2 => vec![
                OsString::from("velvet-ballistics"),
                OsString::from("system"),
                OsString::from("status"),
                OsString::from(&flag_with_secret),
            ],
            3 => vec![
                OsString::from("velvet-ballistics"),
                OsString::from("action"),
                OsString::from("list"),
                OsString::from(&flag_with_secret),
            ],
            4 => vec![
                OsString::from("velvet-ballistics"),
                OsString::from("action"),
                OsString::from("inspect"),
                OsString::from("echo"),
                OsString::from(&flag_with_secret),
            ],
            _ => vec![
                OsString::from("velvet-ballistics"),
                OsString::from("trace"),
                OsString::from(&flag_with_secret),
            ],
        };

        let parsed = args::parse_args(&argv);
        match parsed {
            Err(err) => {
                let rendered = err.to_string();
                prop_assert!(
                    !rendered.contains(secret.as_str()),
                    "bespoke parser error leaked secret `{secret}` in `{rendered}`"
                );
                prop_assert!(
                    rendered.contains(unknown_flag.as_str()),
                    "bespoke parser error should still identify flag `{unknown_flag}` in `{rendered}`"
                );
            }
            Ok(cmd) => {
                prop_assert!(
                    false,
                    "bespoke command unexpectedly accepted unknown flag `{unknown_flag}`: {cmd:?}"
                );
            }
        }
    }

    #[test]
    fn cli_nul_bytes_duplicate_flags_and_double_dash_terminator_laws(
        cmd_idx in 0_usize..KNOWN_FLAG_COMMANDS.len(),
        prefix in "[a-z0-9_-]{0,8}",
        suffix in "[a-z0-9_-]{0,8}",
        unknown_flag in arb_unknown_flag_name(),
        secret in arb_secret_value(),
    ) {
        let command = KNOWN_FLAG_COMMANDS
            .get(cmd_idx)
            .copied()
            .unwrap_or("validate");

        // 1. NUL byte anywhere in an argument must be rejected.
        let nul_arg = format!("{prefix}\0{suffix}");
        let nul_argv = [
            OsString::from("velvet-ballistics"),
            OsString::from(command),
            OsString::from(nul_arg),
        ];
        prop_assert!(args::parse_args(&nul_argv).is_err());

        // 2. Duplicate `--emit` value flag must be rejected on commands accepting `--emit`.
        if command != "ipc-serve" {
            let dup_argv = [
                OsString::from("velvet-ballistics"),
                OsString::from(command),
                OsString::from("--emit"),
                OsString::from("yaml"),
                OsString::from("--emit"),
                OsString::from("yaml"),
            ];
            prop_assert!(matches!(
                args::parse_args(&dup_argv),
                Err(args::ParseError::InvalidArgument(_))
            ));
        }

        // 3. `--` terminator stops flag parsing: `--unknown=SECRET` after `--` is
        //    never classified as `ParseError::UnknownFlag`.
        let after_dd_argv = [
            OsString::from("velvet-ballistics"),
            OsString::from(command),
            OsString::from("--"),
            OsString::from(format!("{unknown_flag}={secret}")),
        ];
        let after_dd = args::parse_args(&after_dd_argv);
        prop_assert!(
            !matches!(after_dd, Err(args::ParseError::UnknownFlag { .. })),
            "`--` terminator failed to stop flag parsing for `{command}`: {after_dd:?}"
        );
    }
}
