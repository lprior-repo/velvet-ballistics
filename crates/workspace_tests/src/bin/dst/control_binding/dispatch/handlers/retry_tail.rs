use super::{BTreeMap, Method};
use syn::{ImplItemFn, Stmt, parse_quote};

const CALLER: &str = "handle_action_failure";
const TAIL: &str = "commit_retryable_action_failure";

// Only this exact tail call can be composed with its callee's controls.
// The graph still binds the separate methods, their edge and both digests.
pub(super) fn checked(method: &ImplItemFn) -> Result<Method, String> {
    if method.sig.ident == CALLER {
        let expected = Stmt::Expr(
            parse_quote!(self.commit_retryable_action_failure(run, &preflight, code)),
            None,
        );
        if method.block.stmts.last() != Some(&expected) {
            return Err("unbound retry tail delegation".into());
        }
    }
    if method.sig.ident == TAIL {
        let expected: syn::Signature = parse_quote!(fn commit_retryable_action_failure(
            &mut self, run: RunId, preflight: &ActionFailurePreflight,
            code: vb_core::ActionFailureCode,
        ) -> RuntimeResult<()>);
        if method.sig != expected {
            return Err("unbound retry tail inputs".into());
        }
    }
    Ok(Method::from_fn(method))
}

pub(super) fn link(methods: &mut BTreeMap<String, Method>) -> Result<(), String> {
    let tail = methods
        .get(TAIL)
        .ok_or("missing retry tail")?
        .controls
        .clone();
    let caller = methods
        .get_mut(CALLER)
        .ok_or("missing action failure handler")?;
    let prefix = caller
        .controls
        .strip_suffix(TAIL)
        .ok_or("missing retry tail call")?;
    if prefix.contains(TAIL) || !caller.calls.targets.contains(TAIL) {
        return Err("ambiguous retry tail call".into());
    }
    caller.controls = format!("{prefix}{tail}");
    Ok(())
}

#[test]
fn retry_tail_preserves_budget_capture_and_rejects_rebinding() -> Result<(), String> {
    let caller = "fn handle_action_failure(&mut self) {
        self.commit_retryable_action_failure(run, &preflight, code)
    }";
    let tail = "fn commit_retryable_action_failure(
        &mut self, run: RunId, preflight: &ActionFailurePreflight,
        code: vb_core::ActionFailureCode,
    ) -> RuntimeResult<()> {
        let budget_exceeded = self.append_retryable_action_failure(run, preflight, retry_timer.as_ref())?;
        if budget_exceeded { return self.fail_command_run_on_journal_budget(run); }
        self.finish_action_failure(run, retry_timer)
    }";
    let compose = |first: &str, second: &str| -> Result<String, String> {
        let parse = |s| syn::parse_str(s).map_err(|error| error.to_string());
        let mut methods = BTreeMap::from([
            (CALLER.to_owned(), checked(&parse(first)?)?),
            (TAIL.to_owned(), checked(&parse(second)?)?),
        ]);
        link(&mut methods)?;
        Ok(methods
            .get(CALLER)
            .ok_or("missing linked caller")?
            .controls
            .clone())
    };
    let expected = compose(caller, tail)?;
    if expected
        != "as_ref__append_retryable_action_failure__try__if__var_budget_exceeded__then__fail_command_run_on_journal_budget__return__end__finish_action_failure"
    {
        return Err(format!("unexpected retry controls: {expected}"));
    }
    let wrong_run = caller.replace("(run,", "(other,");
    let owned = tail.replace("&ActionFailurePreflight", "ActionFailurePreflight");
    let twice = caller.replace(
        "self.commit",
        "self.commit_retryable_action_failure(run, &preflight, code)?; self.commit",
    );
    for (actual, reason) in [
        (compose(&wrong_run, tail), "unbound retry tail delegation"),
        (compose(caller, &owned), "unbound retry tail inputs"),
        (compose(&twice, tail), "ambiguous retry tail call"),
    ] {
        if actual != Err(reason.into()) {
            return Err(format!("expected {reason}, got {actual:?}"));
        }
    }
    for changed in [
        tail.replace("run, preflight,", "run, &preflight,"),
        tail.replace("retry_timer.as_ref()", "other.as_ref()"),
        tail.replace("if budget_exceeded", "if false"),
    ] {
        if compose(caller, &changed)? == expected {
            return Err(format!("escaped retry mutation: {changed}"));
        }
    }
    Ok(())
}
