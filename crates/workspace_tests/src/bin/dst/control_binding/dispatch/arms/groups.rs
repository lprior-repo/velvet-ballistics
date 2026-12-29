use super::{Cases, arm_calls, bind};
use syn::{Expr, ImplItemFn, ItemEnum, Pat, Stmt, parse_quote};

// Both hops are total. Compose them before comparing against the unchanged TLC routes.
pub(super) fn routes(file: &syn::File, method: &ImplItemFn) -> Result<Cases, String> {
    let mut definitions = file.items.iter().filter_map(|item| match item {
        syn::Item::Enum(e) if e.ident == "CommandGroup" => Some(e),
        _ => None,
    });
    let groups = definitions.next().ok_or("missing CommandGroup")?;
    let mut classifiers = file
        .items
        .iter()
        .filter_map(|item| match item {
            syn::Item::Impl(block) => Some(&block.items),
            _ => None,
        })
        .flatten()
        .filter_map(|item| match item {
            syn::ImplItem::Fn(f) if f.sig.ident == "command_group" => Some(f),
            _ => None,
        });
    let classifier = classifiers.next().ok_or("missing command_group")?;
    if definitions.next().is_some() || classifiers.next().is_some() {
        return Err("ambiguous command grouping".into());
    }
    compose(groups, classifier, method)
}

fn compose(
    groups: &ItemEnum,
    classifier: &ImplItemFn,
    method: &ImplItemFn,
) -> Result<Cases, String> {
    let names = groups.variants.iter().map(|variant| &variant.ident);
    if *groups != parse_quote!(enum CommandGroup { #(#names,)* }) {
        return Err("unmodeled CommandGroup definition".into());
    }
    let [_, Stmt::Expr(Expr::Match(m), None)] = method.block.stmts.as_slice() else {
        return Err("missing command forwarding".into());
    };
    let arms = &m.arms;
    if *method
        != parse_quote! {
            fn dispatch_command(&mut self, cmd: ShardCommand) -> RuntimeResult<bool> {
                use CommandGroup::*;
                match Self::command_group(&cmd) { #(#arms)* }
            }
        }
    {
        return Err("unmodeled command forwarding".into());
    }
    let mut handlers = Cases::new();
    for arm in arms {
        let Pat::Ident(p) = &arm.pat else {
            return Err("missing group name".into());
        };
        let id = &p.ident;
        let calls = arm_calls(&arm.body, "dispatch_command")?;
        let Expr::MethodCall(call) = &*arm.body else {
            return Err("indirect group call".into());
        };
        let target = &call.method;
        if !target.to_string().starts_with("dispatch_")
            || *arm != parse_quote!(#id => self.#target(cmd),)
        {
            return Err("altered group forwarding".into());
        }
        bind(&mut handlers, id.to_string(), &calls)?;
    }
    if groups.variants.len() != handlers.len()
        || groups
            .variants
            .iter()
            .any(|v| !handlers.contains_key(&v.ident.to_string()))
    {
        return Err("incomplete group forwarding".into());
    }
    classify(classifier, handlers)
}

fn group_name(body: &Expr) -> Result<String, String> {
    let value = match body {
        Expr::Block(block) => match block.block.stmts.as_slice() {
            [Stmt::Expr(value, None)] => value,
            _ => return Err("unmodeled classification block".into()),
        },
        value => value,
    };
    let Expr::Path(path) = value else {
        return Err("missing group value".into());
    };
    let id = path.path.get_ident().ok_or("qualified group value")?;
    if *body != parse_quote!(#id) && *body != parse_quote!({ #id }) {
        return Err("altered group value".into());
    }
    Ok(id.to_string())
}

fn classify(classifier: &ImplItemFn, mut handlers: Cases) -> Result<Cases, String> {
    let [_, Stmt::Expr(Expr::Match(m), None)] = classifier.block.stmts.as_slice() else {
        return Err("missing command classification".into());
    };
    let arms = &m.arms;
    if *classifier
        != parse_quote! {
            fn command_group(cmd: &ShardCommand) -> CommandGroup {
                use {CommandGroup::*, ShardCommand::*};
                match cmd { #(#arms)* }
            }
        }
    {
        return Err("unmodeled command classification".into());
    }
    let mut cases = Cases::new();
    for arm in arms {
        if arm.guard.is_some() || !arm.attrs.is_empty() {
            return Err("conditional classification".into());
        }
        let group = group_name(&arm.body)?;
        let calls = handlers.remove(&group).ok_or("unknown or repeated group")?;
        let patterns = match &arm.pat {
            Pat::Or(p) if p.attrs.is_empty() => p.cases.iter().collect(),
            pat => vec![pat],
        };
        for pat in patterns {
            let name = match pat {
                Pat::Struct(p) if p.path.get_ident().is_some() => {
                    let path = &p.path;
                    if *pat != parse_quote!(#path { .. }) {
                        return Err("filtered command".into());
                    }
                    path.get_ident().ok_or("unknown command")?.to_string()
                }
                _ if *pat == parse_quote!(Shutdown) => "Shutdown".into(),
                _ => return Err("unmodeled command variant".into()),
            };
            bind(&mut cases, name, &calls)?;
        }
    }
    if !handlers.is_empty() {
        return Err("unused command group".into());
    }
    Ok(cases)
}

#[cfg(test)]
mod tests {
    use super::*;

    // Parse and lookup failures must not count as rejected route mutations.
    fn checked(source: &str) -> Result<Result<Cases, String>, String> {
        let file =
            syn::parse_file(source).map_err(|error| format!("invalid mutant syntax: {error}"))?;
        for item in &file.items {
            let syn::Item::Impl(block) = item else {
                continue;
            };
            for item in &block.items {
                if let syn::ImplItem::Fn(method) = item
                    && method.sig.ident == "dispatch_command"
                {
                    return Ok(super::super::cases(&file, method, "dispatch_command"));
                }
            }
        }
        Err("missing dispatch_command".into())
    }

    #[test]
    fn helper_output_and_branch_aliases_fail_closed() -> Result<(), String> {
        let path = "crates/vb_runtime/src/shard/impl_parts/chunk_001/dispatch.rs";
        let source = std::fs::read_to_string(crate::runner::root().join(path))
            .map_err(|error| format!("{path}: {error}"))?;
        checked(&source)??;
        // A route mismatch alone is not enough: reject the unmodeled syntax
        // before comparing route names, even when the names are unchanged.
        for (from, to, reason) in [
            (
                "=> IpcDelivery,",
                "=> { let group = Activation; group },",
                "unmodeled classification block",
            ),
            (
                "IpcDelivery =>",
                "alias @ IpcDelivery =>",
                "altered group forwarding",
            ),
            (
                "IpcCancel { .. } =>",
                "IpcCancel { .. } | IpcCancel { .. } =>",
                "empty or duplicate ShardCommand::IpcCancel arm",
            ),
            (
                "self.dispatch_ipc_delivery(cmd)",
                "self.dispatch_ipc_delivery(cmd).map(|done| !done)",
                "unmodeled receiver or argument",
            ),
            (
                "match Self::command_group(&cmd)",
                "match { let _ = Self::command_group(&cmd); Activation }",
                "unmodeled command forwarding",
            ),
        ] {
            let mutant = source.replacen(from, to, 1);
            if mutant == source {
                return Err(format!("stale mutation {from}"));
            }
            let actual = checked(&mutant)?;
            if actual != Err(reason.into()) {
                return Err(format!("{to}: expected {reason}, got {actual:?}"));
            }
        }
        Ok(())
    }

    #[test]
    fn both_hops_preserve_routes_and_payloads() -> Result<(), String> {
        let root = crate::runner::root().join("crates/vb_runtime");
        let source =
            std::fs::read_to_string(root.join("src/shard/impl_parts/chunk_001/dispatch.rs"))
                .map_err(|error| format!("production dispatch: {error}"))?;
        let fixture = std::fs::read_to_string(root.join("tests/fixtures/shard_dispatch.tsv"))
            .map_err(|error| format!("TLC routes: {error}"))?;
        let expected: Cases = fixture
            .lines()
            .filter_map(|line| {
                let mut fields = line.strip_prefix("ShardDispatch\t")?.split('\t');
                Some((fields.next()?.into(), vec![fields.next()?.into()]))
            })
            .collect();
        let actual = checked(&source)??;
        if actual != expected {
            return Err(format!(
                "production routes {actual:?} differ from TLC {expected:?}"
            ));
        }
        for (from, to) in [
            ("IpcCancel { .. } =>", "IpcCancel { .. } if true =>"),
            ("IpcCancel { .. } =>", "_ =>"),
            ("=> IpcDelivery,", "=> Activation,"),
            (
                "command_group(&cmd)",
                "command_group(&ShardCommand::Shutdown)",
            ),
            ("IpcDelivery =>", "IpcDelivery if true =>"),
            (
                "dispatch_ipc_delivery(cmd)",
                "dispatch_ipc_delivery(ShardCommand::Shutdown)",
            ),
            (
                "dispatch_ipc_delivery(cmd)",
                "dispatch_ipc_delivery(cmd.clone())",
            ),
            ("dispatch_ipc_delivery(cmd)", "dispatch_activation(cmd)"),
        ] {
            let mutant = source.replacen(from, to, 1);
            if mutant == source {
                return Err(format!("stale mutation {from}"));
            }
            if checked(&mutant)?.as_ref().ok() == Some(&expected) {
                return Err(format!("escaped {to}"));
            }
        }
        Ok(())
    }
}
