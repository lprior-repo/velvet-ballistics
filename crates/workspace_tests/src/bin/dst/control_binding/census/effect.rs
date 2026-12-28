//! Functions that change shared state without `&mut` in their signature: they
//! commit a batch, take a lock, write an atomic, send on a queue, or write a
//! store behind `&self`.
use syn::{FnArg, Signature, Type, TypePath};

/// Calls that change something whoever holds the value.
const SHARED_WRITES: [&str; 17] = [
    ". lock (",
    ". try_lock (",
    ". commit (",
    ". commit_locked (",
    ". commit_synced (",
    "disk . sync (",
    ". persist (",
    ". store (",
    ". swap (",
    ". fetch_add (",
    ". fetch_sub (",
    ". fetch_max (",
    ". compare_exchange (",
    ". compare_exchange_weak (",
    ". fetch_update (",
    ". try_send (",
    ". send (",
];

/// Calls that change a store when the receiver is only borrowed as shared: an
/// ordinary map cannot be written through `&self`.
const STORE_WRITES: [&str; 5] = [
    ". insert (",
    ". remove (",
    ". clear (",
    ". delete (",
    ". truncate (",
];

fn is_shared_receiver(signature: &Signature) -> bool {
    matches!(signature.inputs.first(), Some(FnArg::Receiver(receiver))
        if receiver.reference.is_some() && receiver.mutability.is_none())
}

fn takes_a_batch(signature: &Signature) -> bool {
    signature.inputs.iter().any(|input| {
        matches!(input, FnArg::Typed(typed) if matches!(&*typed.ty, Type::Path(TypePath { path, .. })
            if path.segments.last().is_some_and(|last| last.ident.to_string().ends_with("Batch"))))
    })
}

/// `self . field . insert (`: one field of the borrowed value is written.
fn writes_own_store(body: &str) -> bool {
    STORE_WRITES.iter().any(|call| {
        body.match_indices(call).any(|(at, _)| {
            let before = body.get(..at).unwrap_or_default();
            let mut words = before.trim_end().rsplit(' ');
            let field = words.next().unwrap_or_default();
            !field.is_empty() && words.next() == Some(".") && words.next() == Some("self")
        })
    })
}

pub(super) fn writes_shared_state(signature: &Signature, body: &syn::Block) -> bool {
    let body = quote::ToTokens::to_token_stream(body).to_string();
    takes_a_batch(signature)
        || SHARED_WRITES.iter().any(|call| body.contains(call))
        || (is_shared_receiver(signature) && writes_own_store(&body))
}
