//! Closures that get the shard as their argument. The body of each one belongs to the
//! method that wrote it, so its calls are read there and not where it is called.
use super::{Calls, Method};
use std::collections::BTreeMap;
use syn::{Expr, FnArg, Pat, Type, parse_quote};

/// The methods that take such a closure: the last argument, whose first parameter is the shard.
const TAKERS: [&str; 3] = ["commit_failure_plan", "fail_gate_run", "settle_delivery"];

pub(super) fn takes(method: &str) -> bool {
    TAKERS.contains(&method)
}

/// Every method with a closure parameter over the shard must be in `TAKERS`: a closure
/// given to any other method would not be read.
pub(super) fn check(methods: &BTreeMap<String, Method>) -> Result<(), String> {
    let found: Vec<&str> = methods
        .iter()
        .filter(|(_, method)| method.calls.callbacks.iter().any(|c| c.parameter))
        .map(|(name, _)| name.as_str())
        .collect();
    if found == TAKERS {
        Ok(())
    } else {
        Err(format!("unbound shard callback in one of {found:?}"))
    }
}

pub(super) struct Callback {
    name: String,
    parameter: bool,
}

/// The parameters of `sig` that are closures over the shard.
pub(super) fn parameters(sig: &syn::Signature) -> Vec<Callback> {
    sig.inputs
        .iter()
        .filter_map(|arg| match arg {
            FnArg::Typed(arg) => Some(arg),
            FnArg::Receiver(_) => None,
        })
        .filter(|arg| is_shard_closure(&arg.ty))
        .map(|arg| Callback {
            name: match &*arg.pat {
                Pat::Ident(name) => name.ident.to_string(),
                _ => String::new(),
            },
            parameter: true,
        })
        .collect()
}

fn is_shard_closure(ty: &Type) -> bool {
    let Type::ImplTrait(bounds) = ty else {
        return false;
    };
    bounds.bounds.iter().any(|bound| {
        let syn::TypeParamBound::Trait(bound) = bound else {
            return false;
        };
        bound.path.segments.last().is_some_and(|last| {
            matches!(&last.arguments, syn::PathArguments::Parenthesized(args)
                if args.inputs.iter().any(is_shard))
        })
    })
}

fn is_shard(ty: &Type) -> bool {
    [
        parse_quote!(&mut Self),
        parse_quote!(&mut Shard),
        parse_quote!(&Self),
        parse_quote!(&Shard),
    ]
    .contains(ty)
}

impl Calls {
    pub(super) fn calls_back(&self, name: &str) -> bool {
        self.callbacks.iter().any(|known| known.name == name)
    }

    /// The closure parameters typed as the shard stand for it inside the closure.
    pub(super) fn closure_aliases(&mut self, closure: &syn::ExprClosure) {
        for input in &closure.inputs {
            if let Pat::Type(typed) = input
                && is_shard(&typed.ty)
            {
                self.alias(&typed.pat);
            }
        }
    }

    pub(super) fn callback_argument(&mut self, argument: Option<&Expr>) {
        match argument {
            Some(Expr::Closure(closure)) => match closure.inputs.first() {
                Some(Pat::Type(_)) => {}
                Some(input) => self.alias(input),
                None => self.opaque = Some("unbound shard callback".into()),
            },
            Some(Expr::Path(path))
                if path
                    .path
                    .get_ident()
                    .is_some_and(|name| self.calls_back(&name.to_string())) => {}
            _ => self.opaque = Some("unbound shard callback".into()),
        }
    }

    pub(super) fn local_closure(&mut self, local: &syn::Local) {
        if let Some(init) = &local.init
            && let Expr::Closure(closure) = &*init.expr
            && closure
                .inputs
                .iter()
                .any(|input| matches!(input, Pat::Type(typed) if is_shard(&typed.ty)))
        {
            match &local.pat {
                Pat::Ident(name) => self.callbacks.push(Callback {
                    name: name.ident.to_string(),
                    parameter: false,
                }),
                _ => self.opaque = Some("unnamed shard closure".into()),
            }
        }
    }

    fn alias(&mut self, pattern: &Pat) {
        match pattern {
            Pat::Ident(name) => self.aliases.push(name.ident.to_string()),
            _ => self.opaque = Some("destructured shard callback".into()),
        }
    }
}

#[test]
fn closures_over_the_shard_are_read_where_they_are_written() {
    let read = |method: syn::ImplItemFn| Method::from_fn(&method).calls;
    let typed = read(parse_quote!(
        fn deliver(&mut self) {
            let decide = |shard: &mut Self| shard.submit();
            match trust {
                Socket => self.settle_delivery(run, decide),
                Caller => decide(self),
            }
        }
    ));
    assert!(typed.targets.contains("submit") && typed.targets.contains("settle_delivery"));
    assert!(typed.handoffs.is_empty() && typed.opaque.is_none());
    let untyped = read(parse_quote!(
        fn deliver(&mut self) {
            self.settle_delivery(run, |shard| shard.handle_cancel(run, None))
        }
    ));
    assert!(untyped.targets.contains("handle_cancel") && untyped.opaque.is_none());
    let foreign = read(parse_quote!(
        fn deliver(&mut self) {
            self.settle_delivery(run, Self::hidden())
        }
    ));
    assert!(foreign.opaque.is_some());
    let unknown = read(parse_quote!(
        fn deliver(&mut self) {
            hidden(self)
        }
    ));
    assert!(unknown.handoffs.contains("hidden"));
}
