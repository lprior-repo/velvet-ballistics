#![forbid(unsafe_code)]

use crate::args::VerifyProfile;
use crate::exit_code::CliExitCode;

pub(crate) struct VerifyOk {
    pub digest_hex: String,
    pub node_count: u16,
    pub checks: Vec<&'static str>,
    pub warnings: Vec<String>,
    pub replay: ReplayVerification,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ReplayVerification {
    NotPerformed,
}

pub(crate) enum VerifyError {
    YamlParse(String),
    Compile(Vec<String>),
    IrValidation(String),
    BudgetPolicy(String),
    #[cfg_attr(not(test), allow(dead_code))]
    StorageError(String),
    #[cfg_attr(not(test), allow(dead_code))]
    ReplayDivergence(String),
}

pub(crate) fn run_verification(
    text: &str,
    bytes: &[u8],
    profile: VerifyProfile,
    diagnostics: &mut Vec<vb_compile::source_diagnostics::SourceDiagnostic>,
) -> Result<VerifyOk, VerifyError> {
    if let Err(e) = vb_compile::parse_workflow_source(text) {
        diagnostics.push(vb_compile::source_diagnostics::diagnose_yaml(bytes, &e));
        return Err(VerifyError::YamlParse(format!("YAML parse error: {e}")));
    }

    let compiled = match vb_compile::compile_workflow(bytes) {
        Ok(c) => c,
        Err(errors) => {
            *diagnostics = vb_compile::source_diagnostics::diagnose(bytes, &errors.0);
            let error_msgs: Vec<String> = errors.0.iter().map(|err| err.to_string()).collect();
            return Err(VerifyError::Compile(error_msgs));
        }
    };
    if let Some(id) = crate::action_specs::unknown_action_id(&compiled) {
        return Err(VerifyError::Compile(vec![format!(
            "unknown action id: {id} (not in the CLI action registry)"
        )]));
    }

    let digest = compiled.digest();
    let digest_hex: String = digest
        .as_bytes()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    let mut checks: Vec<&'static str> = Vec::new();
    let mut warnings: Vec<String> = Vec::new();

    checks.push("yaml_parse");
    checks.push("compilation");

    let parts = compiled.to_parts();
    match vb_validate::shared::validate(&parts) {
        Ok(()) => {
            checks.push("ir_validation");
        }
        Err(e) => {
            return Err(VerifyError::IrValidation(format!(
                "IR validation failed: {e}"
            )));
        }
    }

    if profile == VerifyProfile::Standard || profile == VerifyProfile::Full {
        let entry = compiled.entry();
        let nodes: Vec<vb_core::CompiledNode> = {
            let mut result = Vec::new();
            for i in 0..compiled.node_count() {
                let step = vb_core::StepIdx::new(i);
                if let Some(node) = compiled.node(step) {
                    result.push(node.clone());
                }
            }
            result
        };
        let contract = compiled.resource_contract();
        let budget_result = vb_core::budget::WholeWorkflowBudget::compute(&nodes, entry, &contract);
        record_budget_result(profile, budget_result, &mut checks, &mut warnings)?;
    }

    let source = vb_compile::parse_workflow_source(text)
        .map_err(|error| VerifyError::YamlParse(error.to_string()))?;
    if !source.examples().is_empty() {
        crate::workflow_examples::verify(&source, &compiled)
            .map_err(|error| VerifyError::Compile(vec![error]))?;
        checks.push("examples");
    }

    Ok(VerifyOk {
        digest_hex,
        node_count: compiled.node_count(),
        checks,
        warnings,
        replay: ReplayVerification::NotPerformed,
    })
}

fn record_budget_result(
    profile: VerifyProfile,
    result: Result<vb_core::budget::WholeWorkflowBudget, vb_core::WorkflowError>,
    checks: &mut Vec<&'static str>,
    warnings: &mut Vec<String>,
) -> Result<(), VerifyError> {
    match result {
        Ok(budget) => {
            checks.push("budget_computation");
            let policy = vb_core::budget::BoundednessPolicy::DEFAULT;
            match policy.validate(&budget) {
                Ok(()) => {
                    checks.push("boundedness_policy");
                }
                Err(e) => {
                    if profile == VerifyProfile::Full {
                        return Err(VerifyError::BudgetPolicy(format!(
                            "budget policy violation: {e}"
                        )));
                    }
                    warnings.push(format!("budget policy warning: {e}"));
                    checks.push("boundedness_policy_check");
                }
            }
        }
        Err(e) => {
            if profile == VerifyProfile::Full {
                return Err(VerifyError::BudgetPolicy(format!(
                    "budget computation failed: {e}"
                )));
            }
            warnings.push(format!("budget computation note: {e}"));
        }
    }
    Ok(())
}

pub(crate) fn exit_code_for_error(err: &VerifyError) -> CliExitCode {
    match err {
        VerifyError::YamlParse(_) => CliExitCode::ValidationFailed,
        VerifyError::Compile(_) => CliExitCode::ValidationFailed,
        VerifyError::IrValidation(_) => CliExitCode::VerificationFailed,
        VerifyError::BudgetPolicy(_) => CliExitCode::VerificationFailed,
        VerifyError::StorageError(_) => CliExitCode::StorageError,
        VerifyError::ReplayDivergence(_) => CliExitCode::ReplayDivergence,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exit_code_for_yaml_parse_is_validation_failed() {
        let err = VerifyError::YamlParse("bad yaml".into());
        assert_eq!(exit_code_for_error(&err), CliExitCode::ValidationFailed);
    }

    #[test]
    fn exit_code_for_compile_is_validation_failed() {
        let err = VerifyError::Compile(vec!["err1".into()]);
        assert_eq!(exit_code_for_error(&err), CliExitCode::ValidationFailed);
    }

    #[test]
    fn exit_code_for_ir_validation_is_verification_failed() {
        let err = VerifyError::IrValidation("bad ir".into());
        assert_eq!(exit_code_for_error(&err), CliExitCode::VerificationFailed);
    }

    #[test]
    fn exit_code_for_budget_policy_is_verification_failed() {
        let err = VerifyError::BudgetPolicy("over budget".into());
        assert_eq!(exit_code_for_error(&err), CliExitCode::VerificationFailed);
    }

    #[test]
    fn exit_code_for_storage_error_is_storage_error() {
        let err = VerifyError::StorageError("disk full".into());
        assert_eq!(exit_code_for_error(&err), CliExitCode::StorageError);
    }

    #[test]
    fn exit_code_for_replay_divergence_is_replay_divergence() {
        let err = VerifyError::ReplayDivergence("diverged".into());
        assert_eq!(exit_code_for_error(&err), CliExitCode::ReplayDivergence);
    }

    #[test]
    fn verify_ok_holds_all_fields() {
        let ok = VerifyOk {
            digest_hex: "abcdef".into(),
            node_count: 5,
            checks: vec!["yaml_parse", "compilation"],
            warnings: vec!["note: old format".into()],
            replay: ReplayVerification::NotPerformed,
        };
        assert_eq!(ok.replay, ReplayVerification::NotPerformed);
        assert_eq!(ok.digest_hex, "abcdef");
        assert_eq!(ok.node_count, 5);
        assert_eq!(ok.checks.len(), 2);
        assert_eq!(ok.warnings.len(), 1);
    }

    #[test]
    fn verify_ok_empty_checks_and_warnings() {
        let ok = VerifyOk {
            digest_hex: "00".into(),
            node_count: 0,
            checks: vec![],
            warnings: vec![],
            replay: ReplayVerification::NotPerformed,
        };
        assert_eq!(ok.replay, ReplayVerification::NotPerformed);
        assert!(ok.checks.is_empty());
        assert!(ok.warnings.is_empty());
        assert_eq!(ok.node_count, 0);
    }

    #[test]
    fn full_verification_does_not_claim_replay() -> Result<(), String> {
        let source = include_str!("../../../examples/minimal.yaml");
        let mut diagnostics = Vec::new();
        let ok = run_verification(
            source,
            source.as_bytes(),
            VerifyProfile::Full,
            &mut diagnostics,
        )
        .map_err(|error| format!("verification failed: {:?}", exit_code_for_error(&error)))?;
        check_condition!(ok.checks.contains(&"boundedness_policy"));
        check_assert_eq!(ok.replay, ReplayVerification::NotPerformed);
        Ok(())
    }
}

#[cfg(test)]
#[path = "commands_verify_budget_tests.rs"]
mod budget_tests;
