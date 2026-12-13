#![forbid(unsafe_code)]

//! Deep compiler, validation, and expression property-test suite.
//!
//! Verifies four core invariant families across `vb_compile`, `vb_validate`,
//! `vb_expr`, and `vb_core`:
//!
//! 1. **Compilation determinism:** arbitrary generated valid YAML workflows
//!    compiled twice yield bit-for-bit identical `WorkflowDigest`,
//!    `semantic_source_identity`, `node_count`, `slot_count`, `symbols_count`,
//!    `WorkflowParts`, and serialized postcard artifacts.
//! 2. **Adversarial compiler totality:** arbitrary UTF-8 strings, YAML-like
//!    adversarial inputs (anchors, aliases, merges, multi-doc, deep nesting,
//!    duplicate keys, control chars), raw byte sequences, and tight byte-limit
//!    payloads fed into `compile_workflow` and `YamlCompiler::parse_ast` never
//!    panic and always return a typed `Ok` or `Err`.
//! 3. **`vb_expr` lexer/parser/compiler totality & bounds:** arbitrary UTF-8
//!    strings and structured expression token soups (nested parens, operators,
//!    comparisons, identifiers, helpers, references, numbers, strings) never
//!    panic and strictly enforce source-byte, token-count, and parse-depth
//!    bounds.
//! 4. **Cross-crate idempotency contract parity:** all 45
//!    `(SideEffect, RetrySafety, Idempotency)` combinations — both individually
//!    and in arbitrary contract batches — agree identically between
//!    `vb_compile` and `vb_validate`.

use proptest::prelude::*;
use vb_compile::{
    CompileError, CompileErrors, YamlCompiler, YamlLimits, check_idempotency_gates,
    compile_workflow, compute_compiled_digest, emit_compiled_artifact,
    is_compile_idempotency_gate_accepted,
};
use vb_core::action::{
    ActionContract, ActionName, ActionNameError, Idempotency, RetrySafety, SideEffect,
};
use vb_core::{ActionId, SlotIdx};
use vb_expr::lexer::{Token, lex_expr, lex_expr_spanned};
use vb_expr::parser::parse_expr;
use vb_expr::{ExprError, compile_expr, compile_expr_to_bytecode};
use vb_validate::idempotency_contract::{
    IdempotencyContractViolation, collect_idempotency_contract_violations,
    is_statically_idempotent_contract, validate_action_idempotency_contract,
};

// ---------------------------------------------------------------------------
// 1. Compilation determinism on generated valid YAML workflows
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy)]
enum InputTypeKind {
    Number,
    Text,
    Boolean,
    Any,
}

impl InputTypeKind {
    const fn as_yaml(self) -> &'static str {
        match self {
            Self::Number => "number",
            Self::Text => "text",
            Self::Boolean => "boolean",
            Self::Any => "any",
        }
    }
}

#[derive(Debug, Clone, Copy)]
enum ExtraStepKind {
    None,
    DoAction,
    WaitEvent,
    AskPrompt,
    ChooseBranch { branch_val: i16 },
    RepeatDo { max_attempts: u8 },
}

#[derive(Debug, Clone)]
struct ValidWorkflowSpec {
    name_suffix: u32,
    inputs: Vec<InputTypeKind>,
    set_values: Vec<i32>,
    extra_step: ExtraStepKind,
    finish_uses_seed: bool,
}

fn arb_input_type() -> impl Strategy<Value = InputTypeKind> {
    prop_oneof![
        Just(InputTypeKind::Number),
        Just(InputTypeKind::Text),
        Just(InputTypeKind::Boolean),
        Just(InputTypeKind::Any),
    ]
}

fn arb_extra_step() -> impl Strategy<Value = ExtraStepKind> {
    prop_oneof![
        Just(ExtraStepKind::None),
        Just(ExtraStepKind::DoAction),
        Just(ExtraStepKind::WaitEvent),
        Just(ExtraStepKind::AskPrompt),
        any::<i16>().prop_map(|branch_val| ExtraStepKind::ChooseBranch { branch_val }),
        (1u8..=4u8).prop_map(|max_attempts| ExtraStepKind::RepeatDo { max_attempts }),
    ]
}

fn arb_valid_workflow_spec() -> impl Strategy<Value = ValidWorkflowSpec> {
    (
        any::<u32>(),
        prop::collection::vec(arb_input_type(), 0..=3),
        prop::collection::vec(-10_000i32..=10_000i32, 1..=5),
        arb_extra_step(),
        any::<bool>(),
    )
        .prop_map(
            |(name_suffix, inputs, set_values, extra_step, finish_uses_seed)| ValidWorkflowSpec {
                name_suffix,
                inputs,
                set_values,
                extra_step,
                finish_uses_seed,
            },
        )
}

fn push_line(buf: &mut String, line: &str) {
    buf.push_str(line);
    buf.push('\n');
}

fn render_valid_workflow_yaml(spec: &ValidWorkflowSpec) -> String {
    let mut out = String::with_capacity(512);
    push_line(&mut out, "version: velvet-ballistics/v1");
    let name_line = format!("name: wf_{}", spec.name_suffix);
    push_line(&mut out, &name_line);
    push_line(&mut out, "when:");
    push_line(&mut out, "  manual: {}");

    if !spec.inputs.is_empty() {
        push_line(&mut out, "inputs:");
        for (idx, kind) in spec.inputs.iter().enumerate() {
            let input_line = format!("  in_{idx}: {{ is: {} }}", kind.as_yaml());
            push_line(&mut out, &input_line);
        }
    }

    push_line(&mut out, "steps:");
    for (idx, val) in spec.set_values.iter().enumerate() {
        let id_line = format!("  - id: s{idx}");
        let set_line = format!("    set: {{ output: o{idx}, value: \"{val}\" }}");
        push_line(&mut out, &id_line);
        push_line(&mut out, &set_line);
    }

    match spec.extra_step {
        ExtraStepKind::None => {}
        ExtraStepKind::DoAction => {
            push_line(&mut out, "  - id: act_step");
            push_line(&mut out, "    do: { action: \"1\", input: \"$s0\" }");
        }
        ExtraStepKind::WaitEvent => {
            push_line(&mut out, "  - id: wait_step");
            push_line(&mut out, "    wait: { event: \"1\" }");
        }
        ExtraStepKind::AskPrompt => {
            push_line(&mut out, "  - id: ask_step");
            push_line(&mut out, "    ask: { prompt: \"1\" }");
        }
        ExtraStepKind::ChooseBranch { branch_val } => {
            push_line(&mut out, "  - id: route_step");
            push_line(&mut out, "    choose:");
            push_line(&mut out, "      branches:");
            push_line(&mut out, "        - when: \"1 == 1\"");
            push_line(&mut out, "          steps:");
            push_line(&mut out, "            - id: branch_set");
            push_line(&mut out, "              set:");
            push_line(&mut out, "                output: branch_out");
            let val_line = format!("                value: \"{branch_val}\"");
            push_line(&mut out, &val_line);
            push_line(&mut out, "      otherwise: done");
        }
        ExtraStepKind::RepeatDo { max_attempts } => {
            push_line(&mut out, "  - id: repeat_step");
            push_line(&mut out, "    repeat:");
            let attempts_line = format!("      max_attempts: {max_attempts}");
            push_line(&mut out, &attempts_line);
            push_line(&mut out, "      steps:");
            push_line(&mut out, "        - id: inner_do");
            push_line(&mut out, "          do: { action: \"1\", input: \"$s0\" }");
        }
    }

    push_line(&mut out, "  - id: done");
    if spec.finish_uses_seed {
        push_line(&mut out, "    finish: { result: \"$s0\" }");
    } else {
        push_line(&mut out, "    finish: { result: 0 }");
    }

    out
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]

    #[test]
    fn compile_workflow_is_deterministic_for_valid_yaml(spec in arb_valid_workflow_spec()) {
        let yaml = render_valid_workflow_yaml(&spec);
        let bytes = yaml.as_bytes();

        let first = compile_workflow(bytes);
        let second = compile_workflow(bytes);

        let wf_a = match first {
            Ok(wf) => wf,
            Err(err) => {
                prop_assert!(false, "generated valid YAML failed first compile: {err}\n{yaml}");
                return Ok(());
            }
        };
        let wf_b = match second {
            Ok(wf) => wf,
            Err(err) => {
                prop_assert!(false, "generated valid YAML failed second compile: {err}\n{yaml}");
                return Ok(());
            }
        };

        prop_assert_eq!(wf_a.digest(), wf_b.digest());
        prop_assert_eq!(wf_a.digest().as_bytes(), wf_b.digest().as_bytes());
        prop_assert_eq!(wf_a.semantic_source_identity(), wf_b.semantic_source_identity());
        prop_assert_eq!(wf_a.node_count(), wf_b.node_count());
        prop_assert_eq!(wf_a.slot_count(), wf_b.slot_count());
        prop_assert_eq!(wf_a.symbols_count(), wf_b.symbols_count());
        prop_assert_eq!(wf_a.entry(), wf_b.entry());
        prop_assert_eq!(wf_a.name(), wf_b.name());
        prop_assert_eq!(wf_a.to_parts(), wf_b.to_parts());

        let artifact_a = emit_compiled_artifact(&wf_a);
        let artifact_b = emit_compiled_artifact(&wf_b);
        prop_assert!(artifact_a.is_ok(), "emit_compiled_artifact failed: {artifact_a:?}");
        prop_assert_eq!(artifact_a, artifact_b);
    }

    #[test]
    fn compute_compiled_digest_is_deterministic_and_matches_blake3(
        bytes in prop::collection::vec(any::<u8>(), 0..=256),
    ) {
        let d1 = compute_compiled_digest(&bytes);
        let d2 = compute_compiled_digest(&bytes);
        let expected: [u8; 32] = blake3::hash(&bytes).into();

        prop_assert_eq!(d1, d2);
        prop_assert_eq!(d1.as_bytes(), expected);
    }
}

// ---------------------------------------------------------------------------
// 2. Adversarial compiler totality
// ---------------------------------------------------------------------------

const YAML_ADVERSARIAL_FRAGMENTS: &[&str] = &[
    "version: velvet-ballistics/v1\n",
    "name: test\n",
    "when:\n  manual: {}\n",
    "steps:\n",
    "  - id: a\n",
    "    set: { output: x, value: \"1\" }\n",
    "    finish: { result: 0 }\n",
    "&anchor ",
    "*alias ",
    "<<: *alias\n",
    "---\n",
    "...\n",
    "%YAML 1.2\n",
    "!custom ",
    "!!binary R0lGODlh\n",
    "yes",
    "no",
    "on",
    "off",
    "null",
    "~",
    "[[[[",
    "]]]]",
    "{{{{",
    "}}}}",
    ": ",
    "\n",
    "\r\n",
    "\t",
    "\0",
    "\u{FEFF}",
    "\"",
    "'",
    "# comment\n",
    "123: 456\n",
    "$input.x",
    "(((",
    ")))",
];

fn arb_adversarial_yaml() -> impl Strategy<Value = String> {
    prop::collection::vec(prop::sample::select(YAML_ADVERSARIAL_FRAGMENTS), 0..=24).prop_map(
        |parts| {
            let mut s = String::new();
            for part in parts {
                s.push_str(part);
            }
            s
        },
    )
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]

    #[test]
    fn compile_workflow_arbitrary_utf8_never_panics_and_is_deterministic(input in any::<String>()) {
        let bytes = input.as_bytes();
        let first = compile_workflow(bytes);
        let second = compile_workflow(bytes);

        prop_assert_eq!(first.is_ok(), second.is_ok());
        if let (Ok(wf_a), Ok(wf_b)) = (first, second) {
            prop_assert_eq!(wf_a.digest(), wf_b.digest());
            prop_assert_eq!(wf_a.node_count(), wf_b.node_count());
            prop_assert_eq!(wf_a.slot_count(), wf_b.slot_count());
        }

        let ast_result = YamlCompiler::default().parse_ast(bytes);
        prop_assert!(ast_result.is_ok() || ast_result.is_err());
    }

    #[test]
    fn compile_workflow_adversarial_yaml_like_never_panics(input in arb_adversarial_yaml()) {
        let bytes = input.as_bytes();
        let compile_res = compile_workflow(bytes);
        let parse_res = YamlCompiler::default().parse_ast(bytes);

        prop_assert!(compile_res.is_ok() || compile_res.is_err());
        prop_assert!(parse_res.is_ok() || parse_res.is_err());
    }

    #[test]
    fn compile_workflow_arbitrary_raw_bytes_never_panics(
        bytes in prop::collection::vec(any::<u8>(), 0..=256),
    ) {
        let compile_res = compile_workflow(&bytes);
        if std::str::from_utf8(&bytes).is_err() {
            prop_assert!(
                compile_res.is_err(),
                "invalid UTF-8 bytes must be rejected by compile_workflow"
            );
        } else {
            prop_assert!(compile_res.is_ok() || compile_res.is_err());
        }
    }

    #[test]
    fn compile_workflow_enforces_max_source_bytes_limit(
        max_bytes in 1usize..=64usize,
        extra in 1usize..=64usize,
    ) {
        let total = max_bytes.saturating_add(extra);
        let payload = vec![b'a'; total];
        let compiler = YamlCompiler::new(YamlLimits {
            max_source_bytes: max_bytes,
            ..YamlLimits::default()
        });

        let compile_res = compiler.compile(&payload);
        let parse_res = compiler.parse_ast(&payload);
        prop_assert!(compile_res.is_err(), "payload exceeding max_source_bytes must fail compile");
        prop_assert!(parse_res.is_err(), "payload exceeding max_source_bytes must fail parse_ast");
    }
}

// ---------------------------------------------------------------------------
// 3. vb_expr lexer, parser, and bytecode compiler totality & bounds
// ---------------------------------------------------------------------------

const EXPR_MAX_SOURCE_BYTES: usize = 4096;
const EXPR_MAX_TOKENS: usize = 256;
const EXPR_MAX_PARSE_DEPTH: usize = 64;

const EXPR_TOKEN_FRAGMENTS: &[&str] = &[
    "(",
    ")",
    ",",
    "+",
    "-",
    "*",
    "/",
    "==",
    "!=",
    "<=",
    ">=",
    "<",
    ">",
    "and",
    "or",
    "not",
    "true",
    "false",
    "null",
    "0",
    "1",
    "42",
    "9223372036854775807",
    "99999999999999999999999",
    "3.14",
    "1e309",
    "\"hello\"",
    "\"\"",
    "\"unterminated",
    "$x",
    "$input.a.b",
    "$",
    "foo",
    "contains",
    "starts_with",
    "ends_with",
    "has",
    "exists",
    "length",
    "empty",
    "append",
    "append_if",
    "merge",
    "sum",
    "count",
    "unique",
    " ",
    "\t",
    "\n",
];

fn arb_expr_soup() -> impl Strategy<Value = String> {
    prop::collection::vec(prop::sample::select(EXPR_TOKEN_FRAGMENTS), 0..=48).prop_map(|parts| {
        let mut s = String::new();
        for part in parts {
            s.push_str(part);
        }
        s
    })
}

fn fixed_slot_resolver(reference: &str) -> Option<SlotIdx> {
    if reference.starts_with('$') {
        Some(SlotIdx::new(0))
    } else {
        None
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]

    #[test]
    fn vb_expr_arbitrary_utf8_totality_and_bounds(input in any::<String>()) {
        let spanned_res = lex_expr_spanned(&input);
        let tokens_res = lex_expr(&input);

        prop_assert_eq!(spanned_res.is_ok(), tokens_res.is_ok());

        if let (Ok(spanned), Ok(tokens)) = (spanned_res, tokens_res) {
            prop_assert!(input.len() <= EXPR_MAX_SOURCE_BYTES);
            // At most EXPR_MAX_TOKENS non-End tokens plus the trailing Token::End.
            prop_assert!(spanned.len() <= EXPR_MAX_TOKENS.saturating_add(1));
            prop_assert_eq!(spanned.len(), tokens.len());

            for (st, tok) in spanned.iter().zip(tokens.iter()) {
                prop_assert_eq!(&st.token, tok);
                prop_assert!(st.span.start <= st.span.end);
                prop_assert!(st.span.end <= input.len());
            }

            prop_assert_eq!(tokens.last(), Some(&Token::End));

            let parse_res = parse_expr(&tokens);
            if let Ok(ast) = parse_res {
                let bytecode_res = compile_expr_to_bytecode(&ast);
                prop_assert!(bytecode_res.is_ok() || bytecode_res.is_err());
            }
        }

        let full_res = compile_expr(&input, &fixed_slot_resolver);
        prop_assert!(full_res.is_ok() || full_res.is_err());
    }

    #[test]
    fn vb_expr_token_soup_totality_and_determinism(expr in arb_expr_soup()) {
        let first = lex_expr(&expr);
        let second = lex_expr(&expr);
        prop_assert_eq!(&first, &second);

        if let Ok(tokens) = first {
            prop_assert!(tokens.len() <= EXPR_MAX_TOKENS.saturating_add(1));
            let ast_first = parse_expr(&tokens);
            let ast_second = parse_expr(&tokens);
            prop_assert_eq!(&ast_first, &ast_second);

            if let Ok(ast) = ast_first {
                let compiled_first = compile_expr_to_bytecode(&ast);
                let compiled_second = compile_expr_to_bytecode(&ast);
                prop_assert_eq!(compiled_first, compiled_second);
            }
        }

        let direct_first = compile_expr(&expr, &fixed_slot_resolver);
        let direct_second = compile_expr(&expr, &fixed_slot_resolver);
        prop_assert_eq!(direct_first, direct_second);
    }

    #[test]
    fn vb_expr_respects_parse_depth_bound(depth in 1usize..=96usize) {
        let mut expr = String::with_capacity(depth.saturating_mul(2).saturating_add(1));
        for _ in 0..depth {
            expr.push('(');
        }
        expr.push('1');
        for _ in 0..depth {
            expr.push(')');
        }

        let lex_res = lex_expr(&expr);
        // depth <= 96 => at most 193 non-End tokens <= 256, so lexing always succeeds.
        let tokens = match lex_res {
            Ok(t) => t,
            Err(err) => {
                prop_assert!(false, "nested parens depth {depth} failed lexing: {err}");
                return Ok(());
            }
        };

        let parse_res = parse_expr(&tokens);
        if depth > EXPR_MAX_PARSE_DEPTH {
            prop_assert_eq!(
                parse_res,
                Err(ExprError::ParseDepthExceeded {
                    max: EXPR_MAX_PARSE_DEPTH,
                }),
            );
        } else {
            prop_assert!(
                parse_res.is_ok(),
                "nested parens within max depth {depth} should parse: {parse_res:?}"
            );
        }
    }

    #[test]
    fn vb_expr_respects_source_byte_limit(extra in 1usize..=256usize) {
        let len = EXPR_MAX_SOURCE_BYTES.saturating_add(extra);
        let oversized = " ".repeat(len);
        let res = lex_expr(&oversized);
        prop_assert_eq!(
            res,
            Err(ExprError::ExpressionTooLong {
                len,
                max: EXPR_MAX_SOURCE_BYTES,
            }),
        );
    }

    #[test]
    fn vb_expr_respects_token_count_limit(extra in 1usize..=32usize) {
        let count = EXPR_MAX_TOKENS.saturating_add(extra);
        let mut expr = String::with_capacity(count.saturating_mul(2));
        for idx in 0..count {
            if idx > 0 {
                expr.push(' ');
            }
            expr.push('1');
        }
        let res = lex_expr(&expr);
        prop_assert!(
            matches!(
                res,
                Err(ExprError::ExpressionTooLong {
                    max: EXPR_MAX_TOKENS,
                    ..
                })
            ),
            "expression with {count} tokens must fail with ExpressionTooLong, got: {res:?}"
        );
    }
}

// ---------------------------------------------------------------------------
// 4. Cross-crate idempotency contract parity (all 45 combinations)
// ---------------------------------------------------------------------------

const ALL_SIDE_EFFECTS: &[SideEffect] = &[
    SideEffect::None,
    SideEffect::Writes,
    SideEffect::Sends,
    SideEffect::Creates,
    SideEffect::Destroys,
];

const ALL_RETRY_SAFETIES: &[RetrySafety] = &[
    RetrySafety::Safe,
    RetrySafety::KeyRequired,
    RetrySafety::Unsafe,
];

const ALL_IDEMPOTENCIES: &[Idempotency] = &[
    Idempotency::DeterministicPure,
    Idempotency::IdempotentExternal,
    Idempotency::AtLeastOnceExternal,
];

fn arb_side_effect() -> impl Strategy<Value = SideEffect> {
    prop::sample::select(ALL_SIDE_EFFECTS)
}

fn arb_retry_safety() -> impl Strategy<Value = RetrySafety> {
    prop::sample::select(ALL_RETRY_SAFETIES)
}

fn arb_idempotency() -> impl Strategy<Value = Idempotency> {
    prop::sample::select(ALL_IDEMPOTENCIES)
}

fn build_contract(
    id: u32,
    side_effect: SideEffect,
    retry_safety: RetrySafety,
    idempotency: Idempotency,
) -> Result<ActionContract, ActionNameError> {
    Ok(ActionContract {
        id: ActionId::new(u16::try_from(id).unwrap_or(0)),
        name: ActionName::new("parity-action")?,
        input_slot_count: 1,
        output_slot_count: 1,
        max_input_bytes: 1_024,
        max_output_bytes: 1_024,
        timeout_ms: 1_000,
        idempotency,
        side_effect,
        retry_safety,
        required_capabilities: Box::new([]),
    })
}

fn arb_action_contract() -> impl Strategy<Value = (u32, SideEffect, RetrySafety, Idempotency)> {
    (
        any::<u32>(),
        arb_side_effect(),
        arb_retry_safety(),
        arb_idempotency(),
    )
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]

    #[test]
    fn idempotency_contract_single_parity_between_compile_and_validate(
        (id, side_effect, retry_safety, idempotency) in arb_action_contract(),
    ) {
        let contract = match build_contract(id, side_effect, retry_safety, idempotency) {
            Ok(c) => c,
            Err(err) => {
                prop_assert!(false, "static valid ActionName failed: {err}");
                return Ok(());
            }
        };

        let compile_bool = is_compile_idempotency_gate_accepted(&contract);
        let compile_gate = check_idempotency_gates(std::slice::from_ref(&contract));
        let validate_single = validate_action_idempotency_contract(&contract);
        let validate_static = is_statically_idempotent_contract(&contract);

        prop_assert_eq!(compile_bool, compile_gate.is_ok());
        prop_assert_eq!(&validate_single, &validate_static);
        prop_assert_eq!(compile_bool, validate_single.is_ok());

        if let (Err(CompileErrors(compile_errs)), Err(violation)) = (compile_gate, validate_single) {
            prop_assert_eq!(compile_errs.len(), 1);
            let Some(CompileError::IdempotencyViolation {
                action,
                side_effect: err_se,
                reason,
            }) = compile_errs.first()
            else {
                prop_assert!(false, "expected CompileError::IdempotencyViolation, got {compile_errs:?}");
                return Ok(());
            };

            prop_assert_eq!(*action, contract.id);
            prop_assert_eq!(*err_se, contract.side_effect);

            match violation {
                IdempotencyContractViolation::SideEffectingRetryUnsafe { .. } => {
                    prop_assert!(reason.contains("RetrySafety::Unsafe"));
                }
                IdempotencyContractViolation::SideEffectingAtLeastOnceExternal { .. } => {
                    prop_assert!(reason.contains("AtLeastOnceExternal"));
                }
                IdempotencyContractViolation::SideEffectingDeterministicPure { .. } => {
                    prop_assert!(reason.contains("DeterministicPure"));
                }
                other => {
                    prop_assert!(false, "unexpected violation variant for known enums: {other:?}");
                }
            }
        }
    }

    #[test]
    fn idempotency_contract_batch_parity_between_compile_and_validate(
        specs in prop::collection::vec(arb_action_contract(), 0..=16),
    ) {
        let mut contracts = Vec::with_capacity(specs.len());
        for (id, side_effect, retry_safety, idempotency) in specs {
            match build_contract(id, side_effect, retry_safety, idempotency) {
                Ok(c) => contracts.push(c),
                Err(err) => {
                    prop_assert!(false, "static valid ActionName failed: {err}");
                    return Ok(());
                }
            }
        }

        let compile_res = check_idempotency_gates(&contracts);
        let validate_res = collect_idempotency_contract_violations(&contracts);

        prop_assert_eq!(compile_res.is_ok(), validate_res.is_ok());
        if let (Err(CompileErrors(c_errs)), Err(v_errs)) = (compile_res, validate_res) {
            prop_assert_eq!(c_errs.len(), v_errs.0.len());
        }
    }
}

#[test]
fn exhaustive_all_45_idempotency_combinations_agree_between_compile_and_validate()
-> Result<(), ActionNameError> {
    let mut total: usize = 0;
    let mut accepted: usize = 0;
    let mut rejected: usize = 0;

    for &side_effect in ALL_SIDE_EFFECTS {
        for &retry_safety in ALL_RETRY_SAFETIES {
            for &idempotency in ALL_IDEMPOTENCIES {
                let id_u32 = u32::try_from(total).unwrap_or(u32::MAX);
                let contract = build_contract(id_u32, side_effect, retry_safety, idempotency)?;

                let compile_ok = is_compile_idempotency_gate_accepted(&contract);
                let compile_gate_ok =
                    check_idempotency_gates(std::slice::from_ref(&contract)).is_ok();
                let validate_ok = validate_action_idempotency_contract(&contract).is_ok();
                let validate_static_ok = is_statically_idempotent_contract(&contract).is_ok();

                assert_eq!(compile_ok, compile_gate_ok);
                assert_eq!(validate_ok, validate_static_ok);
                assert_eq!(
                    compile_ok, validate_ok,
                    "parity mismatch for ({side_effect:?}, {retry_safety:?}, {idempotency:?})"
                );

                if compile_ok {
                    accepted = accepted.saturating_add(1);
                } else {
                    rejected = rejected.saturating_add(1);
                }
                total = total.saturating_add(1);
            }
        }
    }

    assert_eq!(total, 45);
    assert_eq!(accepted, 17);
    assert_eq!(rejected, 28);
    Ok(())
}
