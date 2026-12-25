use super::Check;
use std::{fs, path::Path};

fn tracker_method<'a>(
    file: &'a syn::File,
    name: &str,
) -> Result<&'a syn::ImplItemFn, Box<dyn std::error::Error>> {
    let mut methods = file
        .items
        .iter()
        .filter_map(|item| match item {
            syn::Item::Impl(block)
                if block.trait_.is_none()
                    && matches!(&*block.self_ty, syn::Type::Path(path)
                        if path.qself.is_none() && path.path.is_ident("ActionReplayTracker")) =>
            {
                Some(&block.items)
            }
            _ => None,
        })
        .flatten()
        .filter_map(|item| match item {
            syn::ImplItem::Fn(method) if method.sig.ident == name => Some(method),
            _ => None,
        });
    let method = methods
        .next()
        .ok_or_else(|| format!("ERROR: missing ActionReplayTracker::{name}"))?;
    if methods.next().is_some() {
        return Err(format!("ERROR: duplicate ActionReplayTracker::{name}").into());
    }
    Ok(method)
}

fn free_function<'a>(
    file: &'a syn::File,
    name: &str,
) -> Result<&'a syn::ItemFn, Box<dyn std::error::Error>> {
    let mut functions = file.items.iter().filter_map(|item| match item {
        syn::Item::Fn(function) if function.sig.ident == name => Some(function),
        _ => None,
    });
    let function = functions
        .next()
        .ok_or_else(|| format!("ERROR: missing {name}"))?;
    if functions.next().is_some() {
        return Err(format!("ERROR: duplicate {name}").into());
    }
    Ok(function)
}

/// Every function that decides whether a repeated action is a new invocation.
const INVOCATION_METHODS: [&str; 2] = ["observe_new_invocation", "is_settled"];
const INVOCATION_FUNCTIONS: [&str; 3] = ["continues_schedule", "dispatches", "crossed_loop"];

fn ast_parity(production: &str, mirror: &str) -> Check {
    let production = syn::parse_file(production)?;
    let mirror = syn::parse_file(mirror)?;
    for name in INVOCATION_METHODS {
        if tracker_method(&production, name)? != tracker_method(&mirror, name)? {
            return Err(
                format!("ERROR: AST parity mismatch for ActionReplayTracker::{name}").into(),
            );
        }
    }
    for name in INVOCATION_FUNCTIONS {
        if free_function(&production, name)? != free_function(&mirror, name)? {
            return Err(format!("ERROR: AST parity mismatch for {name}").into());
        }
    }
    Ok(())
}

pub(super) fn check(caller: &Path, proof: &Path, body: &Path) -> Check {
    let recovery = caller.parent().ok_or("missing recovery directory")?;
    if fs::canonicalize(caller)? != fs::canonicalize(recovery.join("retry_authority.rs"))? {
        return Err("ERROR: retry-authority checker caller is not the bound module".into());
    }
    let replay = syn::parse_file(&fs::read_to_string(recovery.join("types/replay.rs"))?)?;
    let retry_module: syn::Item = syn::parse_quote! {
        #[path = "../retry_authority.rs"]
        mod retry_authority;
    };
    if !replay.items.contains(&retry_module) {
        return Err("ERROR: retry-authority module binding mismatch".into());
    }

    let proof_dir = proof.parent().ok_or("missing Verus proof directory")?;
    let proof_file = syn::parse_file(&fs::read_to_string(proof)?)?;
    let production_module: syn::Item = syn::parse_quote! {
        #[path = "extern_idempotency_replay_tracker.rs"]
        mod production;
    };
    let journal_import: syn::Item = syn::parse_quote!(
        pub use vb_storage::JournalEvent;
    );
    if !proof_file.items.contains(&production_module) || !proof_file.items.contains(&journal_import)
    {
        return Err("ERROR: replay tracker proof binding mismatch".into());
    }

    let wrapper_path = proof_dir.join("extern_idempotency_replay_tracker.rs");
    let wrapper = syn::parse_file(&fs::read_to_string(&wrapper_path)?)?;
    let Some((syn::Item::Macro(verus), imports)) = wrapper.items.split_last() else {
        return Err("ERROR: replay tracker mirror wrapper mismatch".into());
    };
    let expected_attributes = [
        syn::parse_quote!(#![forbid(unsafe_code)]),
        syn::parse_quote!(#![allow(dead_code)]),
        syn::parse_quote!(#![allow(non_snake_case)]),
    ];
    let expected_import: syn::Item = syn::parse_quote!(
        use vstd::prelude::*;
    );
    if wrapper.attrs != expected_attributes
        || imports != [expected_import]
        || !verus.attrs.is_empty()
        || !verus.mac.path.is_ident("verus")
    {
        return Err("ERROR: replay tracker mirror wrapper mismatch".into());
    }
    let wrapped = syn::parse2::<syn::File>(verus.mac.tokens.clone())?;
    let mirror_module: syn::Item = syn::parse_quote! {
        #[verifier::external]
        #[path = "production_inner/action_replay_tracker_production.rs"]
        pub mod prod_src;
    };
    let mirror_export: syn::Item = syn::parse_quote! {
        pub use prod_src::ActionReplayTracker;
    };
    if !wrapped.items.contains(&mirror_module) || !wrapped.items.contains(&mirror_export) {
        return Err("ERROR: replay tracker mirror path mismatch".into());
    }

    let bound_body = proof_dir.join("production_inner/action_replay_tracker_production.rs");
    if fs::canonicalize(body)? != fs::canonicalize(bound_body)? {
        return Err("ERROR: replay tracker checker body is not the Verus mirror".into());
    }
    ast_parity(&fs::read_to_string(caller)?, &fs::read_to_string(body)?)
}

#[cfg(test)]
mod tests {
    use super::check;
    use std::{
        fs,
        path::{Path, PathBuf},
    };

    struct ScratchBinding {
        _directory: tempfile::TempDir,
        caller: PathBuf,
        proof: PathBuf,
        body: PathBuf,
    }

    fn workspace_root() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .canonicalize()
            .expect("workspace root")
    }

    fn scratch_binding(mutation: impl FnOnce(String) -> String) -> ScratchBinding {
        let root = workspace_root();
        let directory = tempfile::tempdir().expect("scratch directory");
        let caller = directory
            .path()
            .join("crates/vb_storage/src/recovery/retry_authority.rs");
        let replay = directory
            .path()
            .join("crates/vb_storage/src/recovery/types/replay.rs");
        let proof = directory
            .path()
            .join("verification/verus/idempotency_replay_tracker.rs");
        let wrapper = directory
            .path()
            .join("verification/verus/extern_idempotency_replay_tracker.rs");
        let body = directory
            .path()
            .join("verification/verus/production_inner/action_replay_tracker_production.rs");
        for path in [&caller, &replay, &proof, &wrapper, &body] {
            fs::create_dir_all(path.parent().expect("scratch parent"))
                .expect("create scratch tree");
        }
        fs::copy(
            root.join("crates/vb_storage/src/recovery/retry_authority.rs"),
            &caller,
        )
        .expect("copy production authority");
        fs::write(
            replay,
            "#[path = \"../retry_authority.rs\"]\nmod retry_authority;\n",
        )
        .expect("write scratch replay binding");
        fs::copy(
            root.join("verification/verus/idempotency_replay_tracker.rs"),
            &proof,
        )
        .expect("copy proof binding");
        fs::copy(
            root.join("verification/verus/extern_idempotency_replay_tracker.rs"),
            &wrapper,
        )
        .expect("copy mirror wrapper");
        let mirror = fs::read_to_string(
            root.join("verification/verus/production_inner/action_replay_tracker_production.rs"),
        )
        .expect("read production mirror");
        fs::write(&body, mutation(mirror)).expect("write scratch mirror");
        ScratchBinding {
            _directory: directory,
            caller,
            proof,
            body,
        }
    }

    #[test]
    fn production_retry_authority_mirror_has_matching_ast() {
        let root = workspace_root();
        let caller = root.join("crates/vb_storage/src/recovery/retry_authority.rs");
        let proof = root.join("verification/verus/idempotency_replay_tracker.rs");
        let body =
            root.join("verification/verus/production_inner/action_replay_tracker_production.rs");
        check(&caller, &proof, &body).expect("retry-authority AST parity");
    }

    #[test]
    fn scratch_checker_rejects_invocation_body_divergence() {
        let binding = scratch_binding(|mirror| {
            let original = "self.completed.remove(&key);";
            assert_eq!(mirror.matches(original).count(), 1);
            mirror.replacen(original, "self.failed.remove(&key);", 1)
        });
        let error = check(&binding.caller, &binding.proof, &binding.body)
            .expect_err("divergence must fail");
        assert!(
            error
                .to_string()
                .contains("ActionReplayTracker::observe_new_invocation")
        );
    }

    #[test]
    fn scratch_checker_rejects_divergence_in_every_invocation_rule() {
        for (original, changed, name) in [
            (
                "crossed |= next_start == Some((region.body(), previous.run_attempt))",
                "crossed = next_start == Some((region.body(), previous.run_attempt))",
                "crossed_loop",
            ),
            (
                "ticket.seq > old.ticket.seq",
                "ticket.seq >= old.ticket.seq",
                "continues_schedule",
            ),
            (
                "action == ticket.action && input == old.input",
                "action == ticket.action || input == old.input",
                "dispatches",
            ),
            (
                "end.ticket == old)",
                "end.ticket != old)",
                "ActionReplayTracker::is_settled",
            ),
        ] {
            let binding = scratch_binding(|mirror| {
                assert_eq!(mirror.matches(original).count(), 1, "{name}");
                mirror.replacen(original, changed, 1)
            });
            let error = check(&binding.caller, &binding.proof, &binding.body)
                .expect_err("divergence must fail");
            assert!(error.to_string().ends_with(name), "{error}");
        }
    }
}
