#![forbid(unsafe_code)]

//! TigerBeetle-style algebraic and total-function property-test suite.
//!
//! Verifies core algebraic, wire-framing, parser-totality, and diagnostic
//! registry invariants across `vb_core`, `vb_ipc`, and `vb_yaml`:
//!
//! 1. `vb_core::join_taint` join-semilattice laws (commutativity, associativity,
//!    idempotence, `Clean` identity, and `TimeDependent` top absorption).
//! 2. `vb_ipc` frame wire encode/decode roundtrip, `CommandFlags` mask
//!    consistency, trailing-byte rejection, truncated-buffer rejection, and
//!    arbitrary wire-byte totality.
//! 3. `vb_yaml` total-function safety on arbitrary UTF-8 strings, adversarial
//!    nesting/anchors/directives, and explicit `YamlLimits` depth bounds.
//! 4. `vb_core::DiagnosticCode` registry lookup consistency and totality across
//!    all `u16` values and `CODE_REGISTRY` entries.

use std::io::Cursor;

use bytes::Bytes;
use proptest::prelude::*;
use vb_core::diagnostic::{
    CODE_REGISTRY, DiagnosticCodeParseError, SymbolicCode, category_from_numeric,
    is_registered_numeric, is_registered_symbolic, numeric_to_symbolic, numeric_to_symbolic_code,
    symbolic_to_numeric,
};
use vb_core::{DiagnosticCode, RunId, Taint, join_taint};
use vb_ipc::{
    BoundedPayload, CommandFlags, IPC_HEADER_LEN, IpcCommand, IpcError, IpcFrameHeader, IpcPayload,
    MaxPayloadBytes, decode_frame, decode_frame_header, decode_frame_payload, decode_payload,
    encode_frame, encode_payload, read_frame_header, read_frame_payload,
};
use vb_yaml::yaml_limits::YamlLimits;
use vb_yaml::{parse_workflow_source, parse_workflow_source_with_limits, parse_yaml_events};

// ---------------------------------------------------------------------------
// 1. vb_core::join_taint algebraic laws
// ---------------------------------------------------------------------------

const ALL_TAINTS: &[Taint] = &[
    Taint::Clean,
    Taint::DerivedFromSecret,
    Taint::Secret,
    Taint::Random,
    Taint::TimeDependent,
];

fn arb_taint() -> impl Strategy<Value = Taint> {
    proptest::sample::select(ALL_TAINTS)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]

    #[test]
    fn join_taint_is_commutative(a in arb_taint(), b in arb_taint()) {
        prop_assert_eq!(join_taint(a, b), join_taint(b, a));
    }

    #[test]
    fn join_taint_is_associative(a in arb_taint(), b in arb_taint(), c in arb_taint()) {
        prop_assert_eq!(
            join_taint(join_taint(a, b), c),
            join_taint(a, join_taint(b, c)),
        );
    }

    #[test]
    fn join_taint_is_idempotent(a in arb_taint()) {
        prop_assert_eq!(join_taint(a, a), a);
    }

    #[test]
    fn join_taint_has_clean_identity(a in arb_taint()) {
        prop_assert_eq!(join_taint(Taint::Clean, a), a);
        prop_assert_eq!(join_taint(a, Taint::Clean), a);
    }

    #[test]
    fn join_taint_time_dependent_absorbs(a in arb_taint()) {
        prop_assert_eq!(join_taint(Taint::TimeDependent, a), Taint::TimeDependent);
        prop_assert_eq!(join_taint(a, Taint::TimeDependent), Taint::TimeDependent);
    }
}

// ---------------------------------------------------------------------------
// 2. vb_ipc frame wire encode/decode roundtrip & rejection properties
// ---------------------------------------------------------------------------

const KNOWN_IPC_COMMANDS: &[IpcCommand] = &[
    IpcCommand::SubmitRun,
    IpcCommand::SubmitRunInline,
    IpcCommand::CancelRun,
    IpcCommand::InspectRun,
    IpcCommand::ListEvents,
    IpcCommand::AnswerAsk,
    IpcCommand::CompleteAction,
    IpcCommand::FailAction,
    IpcCommand::DrainTrace,
    IpcCommand::Health,
    IpcCommand::Shutdown,
    IpcCommand::SubmitBoundGateDecision,
];

fn arb_known_ipc_command() -> impl Strategy<Value = IpcCommand> {
    proptest::sample::select(KNOWN_IPC_COMMANDS)
}

fn arb_simple_ipc_payload() -> impl Strategy<Value = (IpcCommand, IpcPayload)> {
    prop_oneof![
        Just((IpcCommand::Health, IpcPayload::Health)),
        Just((IpcCommand::Shutdown, IpcPayload::Shutdown)),
        any::<u64>().prop_map(|id| (
            IpcCommand::CancelRun,
            IpcPayload::CancelRun {
                run_id: RunId::new(id),
            },
        )),
        any::<u64>().prop_map(|id| (
            IpcCommand::InspectRun,
            IpcPayload::InspectRun {
                run_id: RunId::new(id),
            },
        )),
        (any::<u64>(), any::<u64>()).prop_map(|(id, from_sequence)| (
            IpcCommand::ListEvents,
            IpcPayload::ListEvents {
                run_id: RunId::new(id),
                from_sequence,
            },
        )),
        (any::<u64>(), any::<u32>()).prop_map(|(id, max_records)| (
            IpcCommand::DrainTrace,
            IpcPayload::DrainTrace {
                run_id: RunId::new(id),
                max_records,
            },
        )),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]

    #[test]
    fn ipc_command_flags_validate_matches_masks(
        cmd_id in any::<u16>(),
        raw_flags in any::<u16>(),
    ) {
        let parsed_cmd = IpcCommand::from_u16(cmd_id);
        prop_assert!(parsed_cmd.is_ok());
        let Ok(command) = parsed_cmd else {
            return Ok(());
        };
        prop_assert_eq!(command.as_u16(), cmd_id);

        let validated = CommandFlags::validate(command, raw_flags);
        if (raw_flags & CommandFlags::reserved_global_mask()) != 0 {
            prop_assert_eq!(
                validated,
                Err(IpcError::ReservedBitsSet {
                    command,
                    actual: raw_flags,
                    reserved_mask: CommandFlags::reserved_global_mask(),
                }),
            );
        } else if (raw_flags & !CommandFlags::valid_mask(command)) != 0 {
            prop_assert_eq!(
                validated,
                Err(IpcError::InvalidCommandFlags {
                    command,
                    flags: raw_flags,
                }),
            );
        } else {
            prop_assert!(validated.is_ok());
            let Ok(flags) = validated else {
                return Ok(());
            };
            prop_assert_eq!(flags.command(), command);
            prop_assert_eq!(flags.as_u16(), raw_flags);
        }
    }

    #[test]
    fn ipc_frame_wire_encode_decode_roundtrip(
        command in arb_known_ipc_command(),
        raw_flags in any::<u16>(),
        correlation in any::<u64>(),
        payload_bytes in prop::collection::vec(any::<u8>(), 0..=256),
    ) {
        let flags = raw_flags & CommandFlags::valid_mask(command);
        let validated_flags = CommandFlags::validate(command, flags);
        prop_assert!(validated_flags.is_ok());

        let encoded = encode_frame(command, flags, correlation, &payload_bytes);
        prop_assert!(encoded.is_ok());
        let Ok(wire) = encoded else {
            return Ok(());
        };

        prop_assert_eq!(wire.len(), IPC_HEADER_LEN.saturating_add(payload_bytes.len()));

        let split = wire.split_at_checked(IPC_HEADER_LEN);
        prop_assert!(split.is_some());
        let Some((header_slice, body_slice)) = split else {
            return Ok(());
        };

        let header_arr = <[u8; IPC_HEADER_LEN]>::try_from(header_slice);
        prop_assert!(header_arr.is_ok());
        let Ok(header_arr) = header_arr else {
            return Ok(());
        };

        let decoded = decode_frame(
            &header_arr,
            Bytes::copy_from_slice(body_slice),
            MaxPayloadBytes::DEFAULT,
        );
        prop_assert!(decoded.is_ok());
        let Ok(frame) = decoded else {
            return Ok(());
        };

        let expected_len = u32::try_from(payload_bytes.len());
        prop_assert!(expected_len.is_ok());
        let Ok(expected_len) = expected_len else {
            return Ok(());
        };

        let decoded_bytes: &[u8] = frame.payload().bytes();
        prop_assert_eq!(frame.header().command, command);
        prop_assert_eq!(frame.header().flags, flags);
        prop_assert_eq!(frame.header().correlation, correlation);
        prop_assert_eq!(frame.header().payload_len, expected_len);
        prop_assert_eq!(decoded_bytes, payload_bytes.as_slice());

        // Stream read roundtrip via Cursor must agree with direct frame decode.
        let mut cursor = Cursor::new(wire.as_slice());
        let streamed_header = read_frame_header(&mut cursor);
        prop_assert_eq!(&streamed_header, &Ok(frame.header()));
        if let Ok(hdr) = streamed_header {
            let streamed_body = read_frame_payload(&mut cursor, &hdr);
            prop_assert_eq!(streamed_body, Ok(payload_bytes));
        }
    }

    #[test]
    fn ipc_frame_rejects_trailing_bytes(
        (command, payload) in arb_simple_ipc_payload(),
        correlation in any::<u64>(),
        trailing in prop::collection::vec(any::<u8>(), 1..=64),
    ) {
        let encoded = encode_payload(&payload, MaxPayloadBytes::DEFAULT);
        prop_assert!(encoded.is_ok());
        let Ok(bounded) = encoded else {
            return Ok(());
        };

        // Sanity check: unmodified payload roundtrips cleanly.
        prop_assert_eq!(decode_payload(&bounded), Ok(payload));

        let orig_bytes: &[u8] = bounded.bytes();
        let orig_len = u32::try_from(orig_bytes.len());
        prop_assert!(orig_len.is_ok());
        let Ok(orig_len) = orig_len else {
            return Ok(());
        };

        let mut extended = Vec::with_capacity(orig_bytes.len().saturating_add(trailing.len()));
        extended.extend_from_slice(orig_bytes);
        extended.extend_from_slice(&trailing);

        let extended_len = u32::try_from(extended.len());
        prop_assert!(extended_len.is_ok());
        let Ok(extended_len) = extended_len else {
            return Ok(());
        };

        // 1. Header declares extended length: postcard decoder must reject trailing bytes.
        let header_with_trailing = IpcFrameHeader::new(command, 0, correlation, extended_len);
        prop_assert_eq!(
            decode_frame_payload(&header_with_trailing, &extended),
            Err(IpcError::PayloadDecodeFailed),
        );

        let bounded_trailing = BoundedPayload::new(
            Bytes::copy_from_slice(&extended),
            MaxPayloadBytes::DEFAULT,
        );
        prop_assert!(bounded_trailing.is_ok());
        if let Ok(corrupted_payload) = bounded_trailing {
            prop_assert_eq!(
                decode_payload(&corrupted_payload),
                Err(IpcError::PayloadDecodeFailed),
            );
        }

        // 2. Header declares original length, but extra trailing bytes are supplied: length mismatch.
        let orig_header = IpcFrameHeader::new(command, 0, correlation, orig_len);
        prop_assert_eq!(
            decode_frame_payload(&orig_header, &extended),
            Err(IpcError::PayloadLengthMismatch {
                header: orig_bytes.len(),
                actual: extended.len(),
            }),
        );

        let orig_header_bytes = orig_header.encode();
        prop_assert!(orig_header_bytes.is_ok());
        if let Ok(hdr_bytes) = orig_header_bytes {
            prop_assert_eq!(
                decode_frame(&hdr_bytes, Bytes::from(extended), MaxPayloadBytes::DEFAULT),
                Err(IpcError::PayloadLengthMismatch {
                    header: orig_bytes.len(),
                    actual: orig_bytes.len().saturating_add(trailing.len()),
                }),
            );
        }
    }

    #[test]
    fn ipc_frame_rejects_truncated_buffers(
        command in arb_known_ipc_command(),
        raw_flags in any::<u16>(),
        correlation in any::<u64>(),
        payload_bytes in prop::collection::vec(any::<u8>(), 1..=256),
        cut_seed in any::<usize>(),
    ) {
        let flags = raw_flags & CommandFlags::valid_mask(command);
        let encoded = encode_frame(command, flags, correlation, &payload_bytes);
        prop_assert!(encoded.is_ok());
        let Ok(wire) = encoded else {
            return Ok(());
        };

        let Some(cut_len) = cut_seed.checked_rem(wire.len()) else {
            return Ok(());
        };
        let Some(truncated) = wire.get(..cut_len) else {
            return Ok(());
        };

        let mut cursor = Cursor::new(truncated);
        if cut_len < IPC_HEADER_LEN {
            prop_assert_eq!(
                read_frame_header(&mut cursor),
                Err(IpcError::HeaderDecodeFailed),
            );
        } else {
            let hdr_res = read_frame_header(&mut cursor);
            prop_assert!(hdr_res.is_ok());
            if let Ok(hdr) = hdr_res {
                prop_assert_eq!(
                    read_frame_payload(&mut cursor, &hdr),
                    Err(IpcError::PayloadDecodeFailed),
                );
            }

            if let Some((hdr_slice, partial_body)) = truncated.split_at_checked(IPC_HEADER_LEN) {
                if let Ok(hdr_arr) = <[u8; IPC_HEADER_LEN]>::try_from(hdr_slice) {
                    prop_assert_eq!(
                        decode_frame(
                            &hdr_arr,
                            Bytes::copy_from_slice(partial_body),
                            MaxPayloadBytes::DEFAULT,
                        ),
                        Err(IpcError::PayloadLengthMismatch {
                            header: payload_bytes.len(),
                            actual: partial_body.len(),
                        }),
                    );
                }
            }
        }
    }

    #[test]
    fn ipc_arbitrary_wire_bytes_never_panic(raw in prop::collection::vec(any::<u8>(), 0..=512)) {
        let mut cursor = Cursor::new(raw.as_slice());
        if let Ok(hdr) = read_frame_header(&mut cursor) {
            if let Ok(body) = read_frame_payload(&mut cursor, &hdr) {
                let payload_res = decode_frame_payload(&hdr, &body);
                prop_assert!(payload_res.is_ok() || payload_res.is_err());
            }
        }

        if let Some((hdr_slice, body_slice)) = raw.split_at_checked(IPC_HEADER_LEN) {
            if let Ok(hdr_arr) = <[u8; IPC_HEADER_LEN]>::try_from(hdr_slice) {
                let hdr_res = decode_frame_header(&hdr_arr);
                prop_assert!(hdr_res.is_ok() || hdr_res.is_err());

                let frame_res = decode_frame(
                    &hdr_arr,
                    Bytes::copy_from_slice(body_slice),
                    MaxPayloadBytes::DEFAULT,
                );
                prop_assert!(frame_res.is_ok() || frame_res.is_err());
            }
        }
    }
}

// ---------------------------------------------------------------------------
// 3. vb_yaml total-function safety
// ---------------------------------------------------------------------------

const YAML_ADVERSARIAL_TOKENS: &[&str] = &[
    "[",
    "]",
    "{",
    "}",
    ": ",
    "- ",
    "&a ",
    "*a ",
    "<<: *a\n",
    "---\n",
    "...\n",
    "!tag ",
    "yes",
    "no",
    "null",
    "\"\"",
    "''",
    "  ",
    "\n",
    "\u{FEFF}",
    "steps:\n",
    "version: 1\n",
];

fn tight_yaml_limits() -> YamlLimits {
    YamlLimits {
        max_source_bytes: 8_192,
        max_depth: 32,
        max_nodes: 2_048,
        max_sequence_len: 256,
        max_mapping_entries: 256,
        max_scalar_bytes: 2_048,
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn yaml_arbitrary_utf8_never_panics(input in any::<String>()) {
        let limits = tight_yaml_limits();
        let ast_limited = parse_workflow_source_with_limits(&input, &limits);
        prop_assert!(ast_limited.is_ok() || ast_limited.is_err());

        let events = parse_yaml_events(&input);
        prop_assert!(events.is_ok() || events.is_err());
    }

    #[test]
    fn yaml_adversarial_tokens_never_panic(
        tokens in prop::collection::vec(
            proptest::sample::select(YAML_ADVERSARIAL_TOKENS),
            0..=160,
        ),
    ) {
        let mut yaml = String::new();
        for token in tokens {
            yaml.push_str(token);
        }

        let limits = tight_yaml_limits();
        let ast_limited = parse_workflow_source_with_limits(&yaml, &limits);
        prop_assert!(ast_limited.is_ok() || ast_limited.is_err());

        let ast_default = parse_workflow_source(&yaml);
        prop_assert!(ast_default.is_ok() || ast_default.is_err());
    }

    #[test]
    fn yaml_deep_nesting_never_panics_and_enforces_limits(
        depth in 1u16..=80u16,
        limit_depth in 1u16..=16u16,
        use_braces in any::<bool>(),
    ) {
        let depth_usize = usize::from(depth);
        let (open, close) = if use_braces { ("{a:", "}") } else { ("[", "]") };
        let mut yaml = String::new();
        for _ in 0..depth_usize {
            yaml.push_str(open);
        }
        yaml.push('1');
        for _ in 0..depth_usize {
            yaml.push_str(close);
        }

        let limits = YamlLimits {
            max_depth: limit_depth,
            ..tight_yaml_limits()
        };
        let res = parse_workflow_source_with_limits(&yaml, &limits);
        if depth > limit_depth {
            prop_assert!(res.is_err());
        } else {
            prop_assert!(res.is_ok() || res.is_err());
        }
    }
}

// ---------------------------------------------------------------------------
// 4. vb_core::DiagnosticCode registry lookup consistency
// ---------------------------------------------------------------------------

proptest! {
    #![proptest_config(ProptestConfig::with_cases(1024))]

    #[test]
    fn diagnostic_code_registry_lookup_is_total_and_consistent(raw in any::<u16>()) {
        let code = DiagnosticCode::new(raw);
        prop_assert_eq!(code.code(), raw);

        let registered = is_registered_numeric(raw);
        let sym_opt = code.symbolic_code();
        let sym_str_opt = numeric_to_symbolic(raw);
        let sym_code_opt = numeric_to_symbolic_code(raw);
        let cat_opt = code.category();
        let rendered = format!("{code}");
        let parsed = rendered.parse::<DiagnosticCode>();

        prop_assert_eq!(sym_opt.is_some(), registered);
        prop_assert_eq!(sym_str_opt.is_some(), registered);
        prop_assert_eq!(sym_code_opt, sym_opt);
        prop_assert_eq!(cat_opt.is_some(), registered);

        let fallback_category = category_from_numeric(raw);
        prop_assert!(!fallback_category.name().is_empty());

        if registered {
            prop_assert_ne!(raw, 0);
            prop_assert_eq!(parsed, Ok(code));
            prop_assert_eq!(cat_opt, Some(fallback_category));

            if let Some(sym) = sym_opt {
                prop_assert_eq!(sym_str_opt, Some(sym.as_str()));
                prop_assert_eq!(symbolic_to_numeric(sym.as_str()), Some(raw));
                prop_assert_eq!(sym.numeric_code(), Some(raw));
                prop_assert_eq!(sym.as_diagnostic_code(), Some(code));
                prop_assert!(is_registered_symbolic(sym.as_str()));
                prop_assert_eq!(sym.category(), cat_opt);
            }
        } else {
            prop_assert_eq!(parsed, Err(DiagnosticCodeParseError::UnsupportedCode));
            prop_assert_eq!(sym_opt, None);
            prop_assert_eq!(cat_opt, None);
        }
    }

    #[test]
    fn diagnostic_code_registry_entries_roundtrip(
        entry in proptest::sample::select(CODE_REGISTRY),
    ) {
        let code = DiagnosticCode::new(entry.numeric);
        prop_assert_ne!(entry.numeric, 0);
        prop_assert!(is_registered_numeric(entry.numeric));
        prop_assert!(is_registered_symbolic(entry.symbolic));
        prop_assert_eq!(symbolic_to_numeric(entry.symbolic), Some(entry.numeric));
        prop_assert_eq!(numeric_to_symbolic(entry.numeric), Some(entry.symbolic));
        prop_assert_eq!(code.category(), Some(entry.category));
        prop_assert_eq!(category_from_numeric(entry.numeric), entry.category);

        let sym = SymbolicCode::from_static(entry.symbolic);
        prop_assert!(sym.is_some());
        if let Some(sym_code) = sym {
            prop_assert_eq!(code.symbolic_code(), Some(sym_code));
            prop_assert_eq!(sym_code.as_diagnostic_code(), Some(code));
            prop_assert_eq!(sym_code.category(), Some(entry.category));
        }

        let rendered = format!("{code}");
        prop_assert_eq!(rendered.parse::<DiagnosticCode>(), Ok(code));
    }
}
