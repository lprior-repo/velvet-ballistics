const EXPLANATION_DEFAULT: &str =
    "Repair the workflow at the reported path so the compiler accepts it.";

pub(super) fn message_for_code(code: &str) -> &'static str {
    match code {
        "MISSING_REQUIRED_FIELD" => "Missing required field",
        "MISSING_STEP_PRIMITIVE" => "Missing step primitive",
        "MULTIPLE_STEP_PRIMITIVES" => "Conflicting step primitives",
        "IDEMPOTENCY_VIOLATION" => "External action requires idempotency",
        "DUPLICATE_ID" => "Duplicate identifier",
        "DUPLICATE_KEY" => "Duplicate YAML key",
        "TYPE_MISMATCH" => "Unexpected value type",
        "UNSUPPORTED_TRIGGER" => "Unsupported workflow trigger",
        "INVALID_VERSION" => "Unsupported workflow version",
        "FORBIDDEN_YAML_FEATURE" => "Unsupported YAML construct",
        "INVALID_THEN_TARGET" => "Invalid forward target",
        "INVALID_EXPRESSION" => "Invalid expression",
        "UNKNOWN_TOP_LEVEL_FIELD" | "UNKNOWN_INPUT_SCHEMA_FIELD" | "UNKNOWN_STEP_FIELD" => {
            "Unknown workflow field"
        }
        "SECRET_RESULT_LEAK" => "Secret value in public result",
        "PAYLOAD_TOO_LARGE" | "LIMIT_EXCEEDED" => "Workflow exceeds resource limits",
        "INVALID_ID" | "RESERVED_ID" => "Invalid workflow identifier",
        "UNKNOWN_REFERENCE" | "SECRET_NOT_DECLARED" => "Unresolved reference",
        "INVALID_FINISH" => "Invalid finish step",
        "UNREACHABLE_STEP" => "Unreachable workflow step",
        _ => explanation_for_code(code),
    }
}

pub(super) fn explanation_for_code(code: &str) -> &'static str {
    match code {
        "MISSING_REQUIRED_FIELD" => {
            "A required field is missing; add it at the reported path and recompile."
        }
        "MISSING_STEP_PRIMITIVE" => {
            "The step declares no primitive; add exactly one primitive field such as set, do, wait, or finish."
        }
        "IDEMPOTENCY_VIOLATION" => {
            "The action may be retried after crash recovery, so it needs a durable idempotency field."
        }
        "TYPE_MISMATCH" => {
            "A value has the wrong type or shape; replace it with the expected form in the repair value."
        }
        "UNSUPPORTED_TRIGGER" => {
            "The trigger kind is not supported; use a trigger kind the engine accepts."
        }
        "INVALID_VERSION" => {
            "The version must be the canonical workflow version; set the repair value."
        }
        "INVALID_ID" | "RESERVED_ID" => {
            "The name is not a valid Velvet v1 name; choose an identifier that satisfies the naming rules."
        }
        "DUPLICATE_KEY" => {
            "The mapping key appears more than once; keep exactly one entry for this key."
        }
        "DUPLICATE_ID" => "An identifier is used more than once; keep exactly one definition.",
        "UNKNOWN_TOP_LEVEL_FIELD" | "UNKNOWN_INPUT_SCHEMA_FIELD" | "UNKNOWN_STEP_FIELD" => {
            "The field is unknown; remove it or rename it to a supported field."
        }
        "UNSUPPORTED_TOP_LEVEL_DECLARATION" => {
            "The top-level declaration is not supported by the canonical compiler handoff; remove it."
        }
        "MULTIPLE_STEP_PRIMITIVES" => {
            "The step declares more than one primitive; keep exactly one."
        }
        "FORBIDDEN_YAML_FEATURE" => {
            "The strict YAML profile forbids this construct; remove the anchor, alias, tag, merge key, or ambiguous scalar."
        }
        "PAYLOAD_TOO_LARGE" | "LIMIT_EXCEEDED" => {
            "A bounded resource limit is exceeded; reduce the corresponding size or count."
        }
        "INVALID_THEN_TARGET" => {
            "A control-flow target does not resolve; point it at a declared forward step."
        }
        "UNKNOWN_REFERENCE" | "SECRET_NOT_DECLARED" => {
            "The reference does not resolve to a declared name; declare it or fix the reference."
        }
        "DIRECT_RUNTIME_REFERENCE" => {
            "The reference reaches runtime state directly; route it through a declared step output."
        }
        "UNSUPPORTED_ACCESSOR_REFERENCE" => {
            "The accessor path is not supported; use a supported accessor shape."
        }
        "POSSIBLY_SKIPPED_REFERENCE" => {
            "The referenced output may be skipped on some paths; guard the consumer or restructure."
        }
        "UNREACHABLE_STEP" => {
            "The step is unreachable from the workflow entry; restructure control flow so it can run."
        }
        "UNKNOWN_OUTPUT_NAME" => {
            "The finish result references an output that was never declared; reference a declared output name."
        }
        "SECRET_RESULT_LEAK" => {
            "A secret-tainted value reaches a public result field; use a non-secret value there."
        }
        "CONST_OUT_OF_BOUNDS" => {
            "A constant index is outside the compiled constant pool; correct the constant reference."
        }
        "INVALID_EXPRESSION" => {
            "An expression failed to lex, parse, or lower; correct the expression at the reported path."
        }
        "INVALID_FINISH" => {
            "The workflow finish shape is invalid; make the last step a canonical finish."
        }
        "INVALID_FOR_EACH" | "INVALID_TOGETHER" | "INVALID_COLLECT" | "INVALID_REDUCE"
        | "INVALID_REPEAT" | "INVALID_WAIT" | "INVALID_ASK" | "INVALID_RETRY"
        | "INVALID_ON_ERROR" | "INVALID_CHOOSE" => {
            "Primitive fields do not match the canonical shape for this primitive; correct the fields named in the repair."
        }
        "INVALID_COMPILED_WORKFLOW" => {
            "The compiled workflow IR failed validation; restructure the workflow so the IR is well-formed."
        }
        _ => EXPLANATION_DEFAULT,
    }
}
