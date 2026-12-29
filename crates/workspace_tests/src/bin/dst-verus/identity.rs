use super::{Check, writer};
use std::{fs, path::Path};
use syn::{Item, parse_quote};

pub(super) fn check(caller: &Path, proof: &str) -> Check {
    let full = caller.parent().ok_or("missing full recovery directory")?;
    let src = full.ancestors().nth(2).ok_or("missing runtime source")?;
    let parent = syn::parse_file(&fs::read_to_string(full.with_extension("rs"))?)?;
    let adapter = syn::parse_file(&fs::read_to_string(caller)?)?;
    let projection = syn::parse_file(&fs::read_to_string(src.join("ipc_refinement.rs"))?)?;
    let binding = parse_quote! {
        #[path = "../../crates/vb_runtime/src/recovery/full/admission/identity.rs"]
        mod identity;
    };
    if !writer::external_module(&parent, "admission")
        || !writer::external_module(&adapter, "identity")
        || !syn::parse_file(proof)?.items.contains(&binding)
    {
        return Err("ERROR: admission identity module mismatch".into());
    }
    let accessors: Item = parse_quote! {
        #[must_use]
        pub fn strict_admission_refinement(
            admission: &RunAdmission,
            expected_digest: WorkflowDigest,
            expected_run: RunId,
            expected_policy: RuntimePolicy,
        ) -> StrictAdmissionRefinement {
            StrictAdmissionRefinement {
                artifact_digest_matches: admission.artifact_digest() == expected_digest,
                run_id_matches: admission.run_id() == expected_run,
                policy_matches: admission.policy() == expected_policy,
            }
        }
    };
    let validator: Item = parse_quote! {
        pub(crate) fn validate_recovered_admission_evidence(
            evidence: RecoveredAdmissionEvidence<'_>,
        ) -> RuntimeResult<()> {
            validate_current_admission(evidence.admission)?;
            let binding = crate::ipc_refinement::strict_admission_refinement(
                evidence.admission,
                evidence.artifact.digest,
                evidence.context.run,
                evidence.context.runtime_policy,
            );
            identity::validate(
                binding.run_id_matches,
                binding.policy_matches,
                binding.artifact_digest_matches,
                evidence.artifact.source_digest == evidence.context.expected_workflow,
                evidence.workflow.digest() == evidence.context.expected_workflow,
            )
            .map_err(admission_identity_error)?;
            validate_recovered_policy_digest(evidence.artifact, evidence.workflow)?;
            validate_recovered_policy_pin(evidence.admission, evidence.artifact)?;
            validate_recovered_capabilities(evidence.admission.granted_capabilities(), evidence.artifact)?;
            validate_recovered_budget(evidence.admission, evidence.workflow)
        }
    };
    let refusal: Item = parse_quote! {
        fn admission_identity_error(mismatch: identity::Mismatch) -> RuntimeError {
            cannot_resume_error(match mismatch {
                identity::Mismatch::Run => "admission_run_mismatch",
                identity::Mismatch::Policy => "admission_policy_mismatch",
                identity::Mismatch::Artifact => "artifact_digest_mismatch",
                identity::Mismatch::Workflow => "workflow_digest_mismatch",
            })
        }
    };
    if !unique_function(&adapter, &validator)
        || !unique_function(&adapter, &refusal)
        || !unique_function(&projection, &accessors)
    {
        return Err("ERROR: admission identity wiring mismatch".into());
    }
    Ok(())
}

fn unique_function(file: &syn::File, expected: &Item) -> bool {
    let Item::Fn(f) = expected else { return false };
    let mut definitions = file
        .items
        .iter()
        .filter(|item| matches!(item, Item::Fn(actual) if actual.sig.ident == f.sig.ident));
    definitions.next() == Some(expected) && definitions.next().is_none()
}

#[test]
fn admission_guard_binds_the_adapter_and_each_refusal() -> Check {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let source = root.join("crates/vb_runtime/src");
    let proof = fs::read_to_string(root.join("verification/verus/ipc_strict_admission.rs"))?;
    let scratch = tempfile::tempdir()?;
    let full = scratch.path().join("recovery/full");
    fs::create_dir_all(&full)?;
    for file in ["ipc_refinement.rs", "recovery/full.rs"] {
        fs::copy(source.join(file), scratch.path().join(file))?;
    }
    let caller = full.join("admission.rs");
    let original = fs::read_to_string(source.join("recovery/full/admission.rs"))?;
    fs::write(&caller, &original)?;
    check(&caller, &proof)?;
    for target in [
        "map_err(admission_identity_error)",
        "admission_run_mismatch",
        "admission_policy_mismatch",
        "artifact_digest_mismatch",
        "workflow_digest_mismatch",
    ] {
        let wrong = original.replacen(target, "misrouted", 1);
        if original == wrong {
            return Err(format!("mutation site missing: {target}").into());
        }
        fs::write(&caller, wrong)?;
        let error = check(&caller, &proof)
            .err()
            .ok_or("accepted a changed admission binding")?;
        if error.to_string() != "ERROR: admission identity wiring mismatch" {
            return Err(format!("unexpected rejection for {target}: {error}").into());
        }
    }
    Ok(())
}
