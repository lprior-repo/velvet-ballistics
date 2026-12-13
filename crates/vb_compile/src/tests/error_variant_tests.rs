use crate::{CompileError, CompileErrors, YamlCompiler};

fn parse_error(source: &[u8]) -> Result<CompileError, String> {
    match YamlCompiler::default().parse_ast(source) {
        Ok(ast) => Err(format!("parse_ast unexpectedly succeeded: {ast:?}")),
        Err(CompileErrors(errors)) => errors
            .into_iter()
            .next()
            .ok_or_else(|| "parse_ast failed with no errors".to_string()),
    }
}

const LAST_STEP_SAVE_SOURCE: &[u8] = br#"version: velvet-ballistics/v1
name: test
when:
  manual: {}
steps:
  - id: done
    save:
      value: 1
"#;

const UNKNOWN_STEP_FIELD_SOURCE: &[u8] = br#"version: velvet-ballistics/v1
name: test
when:
  manual: {}
steps:
  - id: done
    unknown_field: true
    finish:
      result: 0
"#;

include!("error_variant_tests/error_variants.rs");
include!("error_variant_tests/compile_errors_api.rs");
include!("error_variant_tests/expression_helpers.rs");
include!("error_variant_tests/integration_digest.rs");
include!("error_variant_tests/together_digest.rs");
include!("error_variant_tests/together_digest_more.rs");
