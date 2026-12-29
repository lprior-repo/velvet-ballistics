use super::{Check, proof_body, writer};
use quote::quote;

fn wired(file: &syn::File, expected: &str) -> Result<bool, syn::Error> {
    let function: syn::ItemFn = syn::parse_str(expected)?;
    let mut items = file.items.iter().filter_map(|item| match item {
        syn::Item::Fn(f) if f.sig.ident == function.sig.ident => Some(f),
        _ => None,
    });
    Ok(items.next() == Some(&function) && items.next().is_none())
}

pub(super) fn queue(source: &str, proof: &str) -> Check {
    let file = syn::parse_file(source)?;
    if !writer::external_module(&file, "selection") {
        return Err("ERROR: queue writer path override".into());
    }
    if !file.items.contains(&syn::parse_quote!(
        use self::selection::{Selection, select_group};
    )) {
        return Err("ERROR: queue selection import mismatch".into());
    }
    let expected = "
pub(super) fn selected_flush_len(
    state: &JournalWriterQueueState,
    batch_size: usize,
) -> Result<usize, JournalError> {
    let mut selected = 0usize;
    while selected < batch_size {
        let Some(item) = state.pending.get(selected) else {
            break;
        };
        let span = queued_event_span(item)?;
        match select_group(selected, span, state.pending.len(), batch_size) {
            Selection::Overflow => return Err(JournalError::QueueCapacity),
            Selection::Invalid => return Err(JournalError::WriteLockPoisoned),
            Selection::Stop => break,
            Selection::Advance(candidate) => selected = candidate,
        }
    }
    Ok(selected)
}
";
    if !wired(&file, expected)? {
        return Err("ERROR: queue selection wiring mismatch".into());
    }
    let target = syn::parse_quote! {
        #[path = "../../crates/vb_storage/src/queue/writer/group/selection.rs"]
        mod selection;
    };
    let body = proof_body(proof, target, "queue")?;
    let call = quote!(let result = selection::select_group(0, span, pending, 1););
    if body.matches(&call.to_string()).count() != 1 {
        return Err("ERROR: queue proof call mismatch".into());
    }
    Ok(())
}

pub(super) fn reservation(source: &str, proof: &str) -> Check {
    let file = syn::parse_file(source)?;
    if !writer::external_module(&file, "dimension") {
        return Err("ERROR: reservation production path mismatch".into());
    }
    for (name, error) in [("add_dim", "Overflow"), ("sub_dim", "Underflow")] {
        let expected = format!(
            "
        pub(super) fn {name}(
            current: u64,
            requested: u64,
            resource: &'static str,
        ) -> Result<u64, AggregateBudgetError> {{
            dimension::{name}(
                current,
                requested,
                AggregateBudgetError::{error} {{ resource }},
            )
        }}
"
        );
        if !wired(&file, &expected)? {
            return Err("ERROR: reservation wiring mismatch".into());
        }
    }
    let capacity = "
    pub(super) fn check_capacity(
        resource: &'static str,
        requested: u64,
        available: u64,
    ) -> Result<(), AggregateBudgetError> {
        if !dimension::fits(requested, available) {
            Err(AggregateBudgetError::CapacityExceeded {
                resource,
                requested,
                available,
            })
        } else {
            Ok(())
        }
    }
";
    if !wired(&file, capacity)? {
        return Err("ERROR: reservation wiring mismatch".into());
    }
    let target = syn::parse_quote! {
        #[path = "../../crates/vb_core/src/budget/dimension.rs"]
        mod dimension;
    };
    let body = proof_body(proof, target, "reservation")?;
    let calls = [
        quote!(match dimension::add_dim(current, requested, ())),
        quote!(Ok(total) if dimension::fits(total, limit) => (true, total)),
        quote!(let (accepted, total) = reserve(current, requested, limit);),
        quote!(dimension::sub_dim(total, requested, ())),
    ];
    if calls
        .iter()
        .any(|call| body.matches(&call.to_string()).count() != 1)
    {
        return Err("ERROR: reservation proof call mismatch".into());
    }
    Ok(())
}
