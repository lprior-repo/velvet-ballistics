#![forbid(unsafe_code)]

use crate::YamlError;
use vb_core::diagnostic::is_registered_symbolic;

#[kani::proof]
// The last YAML code is UNSUPPORTED_TRIGGER, entry 36 of CODE_REGISTRY.
// Allow all 36 iterations and the exit check. A missing code cannot pass
// silently because Kani checks unwinding assertions as well.
#[kani::unwind(37)]
fn kani_yaml_error_code_registered() {
    // The production match dispatches only on the discriminant. Choose a
    // representative of each of the 25 variants without an outer array loop.
    let (error, expected) = match kani::any::<u8>() {
        0 => (
            YamlError::DuplicateKey {
                key: Box::from("k"),
            },
            "DUPLICATE_KEY",
        ),
        1 => (
            YamlError::DuplicateKeyAt {
                key: Box::from("k"),
                line: 1,
                column: 1,
            },
            "DUPLICATE_KEY",
        ),
        2 => (
            YamlError::ForbiddenFeature { detail: "x" },
            "FORBIDDEN_YAML_FEATURE",
        ),
        3 => (YamlError::AnchorAliasMerge, "FORBIDDEN_YAML_FEATURE"),
        4 => (
            YamlError::CustomTag {
                tag: Box::from("!x"),
            },
            "FORBIDDEN_YAML_FEATURE",
        ),
        5 => (YamlError::BinaryScalar, "FORBIDDEN_YAML_FEATURE"),
        6 => (
            YamlError::MultipleDocuments { count: 2 },
            "FORBIDDEN_YAML_FEATURE",
        ),
        7 => (
            YamlError::AmbiguousScalar {
                scalar: Box::from("yes"),
            },
            "FORBIDDEN_YAML_FEATURE",
        ),
        8 => (
            YamlError::SourceTooLarge { size: 2, max: 1 },
            "PAYLOAD_TOO_LARGE",
        ),
        9 => (
            YamlError::NestingTooDeep { depth: 2, max: 1 },
            "LIMIT_EXCEEDED",
        ),
        10 => (
            YamlError::NodeLimitExceeded { count: 2, max: 1 },
            "LIMIT_EXCEEDED",
        ),
        11 => (
            YamlError::ScalarTooLong { len: 2, max: 1 },
            "LIMIT_EXCEEDED",
        ),
        12 => (
            YamlError::SequenceTooLong { len: 2, max: 1 },
            "LIMIT_EXCEEDED",
        ),
        13 => (
            YamlError::MappingTooLarge { count: 2, max: 1 },
            "LIMIT_EXCEEDED",
        ),
        14 => (
            YamlError::UnknownField {
                field: Box::from("x"),
            },
            "UNKNOWN_TOP_LEVEL_FIELD",
        ),
        15 => (YamlError::EmptySource, "MISSING_REQUIRED_FIELD"),
        16 => (
            YamlError::MissingField { field: "id" },
            "MISSING_REQUIRED_FIELD",
        ),
        17 => (
            YamlError::FieldShape {
                field: "id",
                expected: "str",
            },
            "TYPE_MISMATCH",
        ),
        18 => (
            YamlError::ParseError {
                line: 1,
                reason: Box::from("x"),
            },
            "FORBIDDEN_YAML_FEATURE",
        ),
        19 => (
            YamlError::UnsupportedFeature { feature: "x" },
            "FORBIDDEN_YAML_FEATURE",
        ),
        20 => (
            YamlError::UnsupportedTrigger { trigger: "x" },
            "UNSUPPORTED_TRIGGER",
        ),
        21 => (
            YamlError::MergeKeyForbidden { line: 1, column: 1 },
            "FORBIDDEN_YAML_FEATURE",
        ),
        22 => (YamlError::UnsupportedEncoding, "FORBIDDEN_YAML_FEATURE"),
        23 => (
            YamlError::NonCanonicalScalar {
                scalar: Box::from("True"),
                accepted: Box::from("true"),
            },
            "FORBIDDEN_YAML_FEATURE",
        ),
        _ => (
            YamlError::LegacyPrimitive {
                primitive: "parallel",
                canonical: "together",
            },
            "FORBIDDEN_YAML_FEATURE",
        ),
    };
    let name = error.code().as_str();
    // The fallback INTERNAL_INVARIANT is also registered. Require the actual
    // public diagnostic for this variant as well as a registered nonempty name.
    assert_eq!(name, expected);
    assert_eq!(error.symbolic_code_name(), expected);
    assert!(!name.is_empty());
    assert!(is_registered_symbolic(name));
}
