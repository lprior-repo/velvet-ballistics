mod header;

use super::{parse_source, reject_conditional_attrs};
use std::{collections::BTreeMap, fs, path::Path};
use syn::{Block, Expr, ImplItem, Item, Pat, Stmt, parse_quote};

fn function<'a>(file: &'a syn::File, name: &str) -> Result<&'a Block, String> {
    let mut bodies = file.items.iter().filter_map(|item| match item {
        Item::Fn(f) if f.sig.ident == name && f.attrs.is_empty() => Some(f.block.as_ref()),
        _ => None,
    });
    let body = bodies
        .next()
        .ok_or_else(|| format!("missing IPC function {name}"))?;
    if bodies.next().is_some() {
        return Err(format!("ambiguous IPC function {name}"));
    }
    Ok(body)
}

fn commands(root: &Path) -> Result<BTreeMap<String, u16>, String> {
    let path = "crates/vb_ipc/src/commands.rs";
    let file = parse_source(root, path)?;
    let mut enums = file.items.iter().filter_map(|item| match item {
        Item::Enum(item) if item.ident == "IpcCommand" => Some(item),
        _ => None,
    });
    let command = enums.next().ok_or("missing IpcCommand")?;
    if enums.next().is_some() {
        return Err("conditional IpcCommand".into());
    }
    reject_conditional_attrs(&command.attrs, "IpcCommand", &root.join(path))?;
    let mut tags = BTreeMap::new();
    for variant in &command.variants {
        let name = variant.ident.to_string();
        let Some((
            _,
            Expr::Lit(syn::ExprLit {
                lit: syn::Lit::Int(tag),
                ..
            }),
        )) = &variant.discriminant
        else {
            return Err(format!("nonliteral wire tag for {name}"));
        };
        let mut tag = tag.base10_parse::<u16>().map_err(|e| e.to_string())?;
        if !variant.attrs.is_empty() {
            return Err(format!("conditional IPC command {name}"));
        }
        if name == "UnknownCommand" {
            if *variant != parse_quote!(UnknownCommand(u16) = 12) {
                return Err("unknown-command payload contract changed".into());
            }
            tag = u16::MAX;
        } else if !matches!(variant.fields, syn::Fields::Unit) {
            return Err(format!("unbound IPC command payload {name}"));
        }
        if tags.insert(name.clone(), tag).is_some() {
            return Err(format!("repeated IPC command {name}"));
        }
    }
    Ok(tags)
}

fn routes<'a>(
    fixture: &'a str,
    tags: &BTreeMap<String, u16>,
) -> Result<BTreeMap<&'a str, &'a str>, String> {
    let mut handlers = BTreeMap::new();
    for row in fixture.lines() {
        let mut fields = row.split('|');
        let (Some(name), Some(handler), Some(_)) = (fields.next(), fields.next(), fields.next())
        else {
            return Err(format!("malformed IPC dispatch binding: {row}"));
        };
        if !tags.contains_key(name)
            || handlers
                .insert(name, handler)
                .is_some_and(|old| old != handler)
        {
            return Err(format!("unbound IPC route {name} -> {handler}"));
        }
    }
    if handlers.len() != tags.len() {
        return Err("incomplete IPC dispatch domain".into());
    }
    Ok(handlers)
}

fn dispatch(body: &Block, mut handlers: BTreeMap<&str, &str>) -> Result<(), String> {
    let [Stmt::Expr(Expr::Match(m), None)] = body.stmts.as_slice() else {
        return Err("unbound IPC dispatch control flow".into());
    };
    if *m.expr != parse_quote!(header.command) || !m.attrs.is_empty() {
        return Err("IPC dispatch must select the received command".into());
    }
    for arm in &m.arms {
        let unknown: Pat = parse_quote!(IpcCommand::UnknownCommand(_));
        let name = match &arm.pat {
            Pat::Path(p) => match p.path.segments.iter().collect::<Vec<_>>().as_slice() {
                [first, second] if first.ident == "IpcCommand" => second.ident.to_string(),
                _ => return Err("unbound IPC command pattern".into()),
            },
            pat if *pat == unknown => "UnknownCommand".into(),
            _ => return Err("unbound IPC command pattern".into()),
        };
        let handler = handlers
            .remove(name.as_str())
            .ok_or_else(|| format!("missing IPC route {name}"))?;
        let target = syn::parse_str::<syn::Ident>(handler).map_err(|e| e.to_string())?;
        let expected: Expr = match name.as_str() {
            "UnknownCommand" => parse_quote!(IpcResponse::#target),
            "Health" => parse_quote!(#target()),
            "Shutdown" => parse_quote!(#target(runtime)),
            "SubmitRun" => parse_quote!(#target(header, payload, runtime, resolver)),
            "SubmitRunInline" => parse_quote!(#target(payload, runtime, resolver)),
            _ => parse_quote!(#target(payload, runtime)),
        };
        if !arm.attrs.is_empty() || arm.guard.is_some() || *arm.body != expected {
            return Err(format!("unbound IPC delivery {name} -> {handler}"));
        }
    }
    if !handlers.is_empty() {
        return Err(format!("missing IPC deliveries: {handlers:?}"));
    }
    Ok(())
}

fn socket(root: &Path) -> Result<(), String> {
    let io = parse_source(root, "crates/vb_ipc/src/server/connection_io.rs")?;
    let mut methods = io
        .items
        .iter()
        .filter_map(|item| match item {
            Item::Impl(block)
                if *block.self_ty == parse_quote!(IpcServer)
                    && block.trait_.is_none()
                    && block.attrs.is_empty() =>
            {
                Some(block)
            }
            _ => None,
        })
        .flat_map(|block| block.items.iter())
        .filter_map(|item| match item {
            ImplItem::Fn(f) if f.sig.ident == "dispatch_request" && f.attrs.is_empty() => {
                Some(&f.block)
            }
            _ => None,
        });
    let block = methods.next().ok_or("missing socket dispatch")?;
    let expected: Block = parse_quote!({
        let Some(client) = self.clients.get_mut(&request.token) else {
            return Ok(true);
        };
        let payload = super::extract_payload(
            &mut client.read_buffer,
            super::frame_total_len(&request.header)?,
        )?;
        let response = dispatch_external_command(&request.header, &payload, runtime, resolver)?;
        let close = queue_response(
            client,
            self.poll.registry(),
            request.token,
            &request.header,
            &response,
        )?;
        self.shutdown_requested |= matches!(response, IpcResponse::ShuttingDown);
        Ok(close)
    });
    if methods.next().is_some() || *block != expected {
        return Err("unbound socket delivery or response order".into());
    }
    let runs = parse_source(root, "crates/vb_ipc/src/server/handlers/runs.rs")?;
    let submit: Block = parse_quote!({
        let submit = match decode_submit(command, payload) {
            Ok(submit) => submit,
            Err(response) => return Ok(response),
        };
        let run = submit.run_id;
        let response = admit_submission(submit, runtime, resolver)?;
        if matches!(response, IpcResponse::AcceptedRun { .. }) {
            runtime
                .persist_admitted_run(run)
                .map_err(|source| IpcServerError::SubmissionFailed { source })?;
        }
        Ok(response)
    });
    if *function(&runs, "handle_socket_submit")? != submit {
        return Err("unbound socket admission persistence before acknowledgement".into());
    }
    Ok(())
}

pub(super) fn check(root: &Path) -> Result<(), String> {
    let tags = commands(root)?;
    let read = |name| {
        fs::read_to_string(root.join(format!("crates/vb_ipc/tests/fixtures/{name}.txt")))
            .map_err(|e| e.to_string())
    };
    let headers = read("ipc_header")?;
    header::check(&headers, &tags)?;
    header::controls(&headers, &tags)?;
    let inputs = read("ipc_dispatch")?;
    let handlers = routes(&inputs, &tags)?;
    let file = parse_source(root, "crates/vb_ipc/src/server/dispatch.rs")?;
    let external: Block = parse_quote!({
        match header.command {
            command @ (IpcCommand::SubmitRun | IpcCommand::SubmitRunInline) => {
                handle_socket_submit(command, payload, runtime, resolver)
            }
            _ => Ok(dispatch_command_with_resolver(
                header, payload, runtime, resolver,
            )),
        }
    });
    if *function(&file, "dispatch_external_command")? != external {
        return Err("unbound external IPC durability route".into());
    }
    let ticketed: Block = parse_quote!({
        if matches!(
            header.command,
            IpcCommand::CancelRun
                | IpcCommand::CompleteAction
                | IpcCommand::FailAction
                | IpcCommand::AnswerAsk
                | IpcCommand::SubmitBoundGateDecision
        ) {
            let reply = runtime.with_delivery_ticket(header.correlation, |rt| {
                dispatch_payload(header, payload, rt, resolver)
            });
            if let IpcResponse::AcceptedRun { run_id } = &reply {
                runtime.record_acceptance(
                    vb_core::RunId::new(*run_id),
                    header.correlation,
                    header.command == IpcCommand::CancelRun,
                );
            }
            return reply;
        }
        dispatch_payload(header, payload, runtime, resolver)
    });
    if *function(&file, "dispatch_command_with_resolver")? != ticketed {
        return Err("unbound IPC delivery ticket or acceptance order".into());
    }
    let body = function(&file, "dispatch_payload")?;
    dispatch(body, handlers.clone())?;
    let mut missing = handlers.clone();
    missing.remove("AnswerAsk").ok_or("no Ask route")?;
    let mut swapped = handlers;
    swapped.insert("CompleteAction", "handle_fail_action");
    if dispatch(body, missing).is_ok() || dispatch(body, swapped).is_ok() {
        return Err("unbound or misdirected IPC command escaped detection".into());
    }
    socket(root)
}
