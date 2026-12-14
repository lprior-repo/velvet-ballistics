#![forbid(unsafe_code)]

pub mod yaml_ast;
pub mod yaml_error;
pub mod yaml_events;
pub mod yaml_limits;
pub mod yaml_profile;
pub mod yaml_source_map;

#[cfg(kani)]
#[path = "verification/kani/yaml_kani/mod.rs"]
pub mod yaml_kani;

#[cfg(test)]
#[path = "yaml_proptest.rs"]
mod yaml_proptest;

#[cfg(test)]
#[path = "quality_repro_lib_fixture.rs"]
mod quality_repro_lib_fixture;

pub use yaml_error::{YamlError, YamlResult};
pub use yaml_events::{EventSpan, ScalarStyle, YamlEvent, collect_events, convert_event};
pub use yaml_profile::{
    reject_anchors_aliases_merges, reject_duplicate_keys, reject_forbidden_features,
    reject_multiple_documents, reject_yaml_1_1_ambiguous_scalars, validate_yaml_profile,
};
pub use yaml_source_map::{
    SemanticSourceMap, SourceMap, SourceSpan, build_semantic_source_map, build_source_map,
    span_for_node,
};

pub use yaml_ast::types::WorkflowSourceParts;
pub use yaml_ast::types::{
    AuthorEntry, AuthorValue, ChooseBranch, ErrorHandlerAst, ExampleAst, InputField, ResultMapping,
    RetryPolicy, ScalarValue, SecretField, StepAst, StepPrimitive, TogetherBranch, TriggerAst,
    VarField, WorkflowSource,
};

pub fn parse_yaml_events(text: &str) -> YamlResult<Vec<YamlEvent>> {
    yaml_profile::validate_yaml_profile(text)?;
    let text = yaml_profile::strip_bom(text);
    yaml_events::collect_events(text)
}

pub fn parse_workflow_source(text: &str) -> YamlResult<yaml_ast::WorkflowSource> {
    parse_workflow_source_with_limits(text, &yaml_limits::YamlLimits::default())
}

pub fn parse_workflow_source_with_limits(
    text: &str,
    limits: &yaml_limits::YamlLimits,
) -> YamlResult<yaml_ast::WorkflowSource> {
    yaml_profile::validate_yaml_profile_with_limits(text, limits)?;
    let text = yaml_profile::strip_bom(text);
    yaml_ast::parse_workflow_ast(text)
}

pub fn load_fixture_source(text: &str) -> YamlResult<yaml_ast::WorkflowSource> {
    parse_workflow_source(text)
}

pub fn reject_forbidden_yaml_features(events: &[YamlEvent]) -> YamlResult<()> {
    yaml_profile::reject_forbidden_features(events)
}
