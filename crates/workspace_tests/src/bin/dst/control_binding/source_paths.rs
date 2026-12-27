use super::parse_source;
use std::collections::BTreeSet;
use std::fs;
use std::path::Path;
use syn::Item;

pub(super) fn check_source_paths(root: &Path) -> Result<(), String> {
    for (path, modules) in [
        (
            "crates/vb_core/src/lib.rs",
            &["frame", "workflow", "engine"][..],
        ),
        ("crates/vb_core/src/frame.rs", &["transition"][..]),
        (
            "crates/vb_core/src/workflow/mod.rs",
            &["lifecycle", "node_kind"][..],
        ),
        (
            "crates/vb_storage/src/lib.rs",
            &["events", "recovery", "codec", "records"][..],
        ),
        (
            "crates/vb_storage/src/events.rs",
            &["event", "wire", "validity"][..],
        ),
        (
            "crates/vb_storage/src/records.rs",
            &["kind", "kind_magic"][..],
        ),
        (
            "crates/vb_storage/src/codec/mod.rs",
            &["payload", "validation", "header", "kind_parity"][..],
        ),
        ("crates/vb_storage/src/recovery/mod.rs", &["replay"][..]),
        (
            "crates/vb_storage/src/recovery/replay/mod.rs",
            &["core"][..],
        ),
        ("crates/vb_http/src/lib.rs", &["transport", "limits"][..]),
        ("crates/vb_http/src/transport.rs", &["body"][..]),
        (
            "crates/vb_ipc/src/lib.rs",
            &["commands", "server", "ingress", "bounded"][..],
        ),
        (
            "crates/vb_ipc/src/server/mod.rs",
            &["dispatch", "connection_io", "handlers"][..],
        ),
        ("crates/vb_ipc/src/server/handlers/mod.rs", &["runs"][..]),
        (
            "crates/vb_runtime/src/lib.rs",
            &["shard", "engine", "primitives"][..],
        ),
        (
            "crates/vb_runtime/src/shard/mod.rs",
            &[
                "types",
                "impl_",
                "lifecycle",
                "transitions",
                "transitions_cleanup",
            ][..],
        ),
    ] {
        let file = parse_source(root, path)?;
        for name in modules {
            if !crate::writer::external_module(&file, name) {
                return Err(format!(
                    "control inventory: {path} must select production module {name}"
                ));
            }
        }
    }
    let frame = parse_source(root, "crates/vb_core/src/frame.rs")?;
    require_include(&frame, "frame/parts/impl_004_state_machines.rs")?;
    check_frame_operations(root, &frame)?;
    let file = parse_source(root, "crates/vb_runtime/src/shard/types.rs")?;
    require_include(&file, "types/runtime_state.rs")?;
    require_include(&file, "types/commands.rs")
}

fn check_frame_operations(root: &Path, frame: &syn::File) -> Result<(), String> {
    let core = root.join("crates/vb_core/src");
    for (part, fixture) in [
        ("impl_001_construct", "frame_reuse"),
        ("impl_002_accessors", "frame_accounting"),
        ("impl_003_slots_taints", "frame_slots"),
    ] {
        let path = format!("frame/parts/{part}.rs");
        require_include(frame, &path)?;
        let source = parse_source(&core, &path)?;
        let mut methods = BTreeSet::new();
        for item in &source.items {
            let Item::Impl(block) = item else { continue };
            if !block.attrs.is_empty()
                || block.trait_.is_some()
                || *block.self_ty != syn::parse_quote!(RunFrame)
            {
                return Err(format!("unbound frame implementation in {part}"));
            }
            for member in &block.items {
                let syn::ImplItem::Fn(method) = member else {
                    return Err(format!("unexpected frame item in {part}"));
                };
                let name = method.sig.ident.to_string();
                if let Some(receiver) = method.sig.receiver() {
                    if receiver.reference.is_none() || receiver.colon_token.is_some() {
                        return Err(format!("unsupported frame receiver: {name}"));
                    }
                    if receiver.mutability.is_none()
                        && !matches!(name.as_str(), "read_slot" | "read_taint")
                    {
                        continue;
                    }
                }
                if !method.attrs.is_empty() || !methods.insert(name.clone()) {
                    return Err(format!("ambiguous frame operation: {name}"));
                }
                if name == "set_pc_checked"
                    && method.block
                        != syn::parse_quote!({ assign_pc(&mut self.pc, self.step_count, pc) })
                {
                    return Err("PC assignment bypasses the verified bounds".into());
                }
            }
        }
        let rows = fs::read_to_string(core.join(format!("../tests/fixtures/{fixture}.txt")))
            .map_err(|e| e.to_string())?;
        let mut bound = BTreeSet::new();
        for row in rows.lines() {
            bound.insert(
                row.split('|')
                    .nth(2)
                    .ok_or("invalid frame operation row")?
                    .to_owned(),
            );
        }
        if methods.is_empty() || methods != bound {
            return Err(format!(
                "unbound {part} operations: {:?}",
                methods.symmetric_difference(&bound)
            ));
        }
    }
    Ok(())
}

pub(super) fn require_include(file: &syn::File, relative: &str) -> Result<(), String> {
    let mut includes = file
        .items
        .iter()
        .filter_map(|item| match item {
            Item::Macro(m) if m.mac.path.is_ident("include") => Some(m),
            _ => None,
        })
        .filter(|m| {
            m.mac
                .parse_body::<syn::LitStr>()
                .is_ok_and(|v| v.value() == relative)
        });
    if !includes.next().is_some_and(|m| m.attrs.is_empty()) || includes.next().is_some() {
        return Err(format!(
            "control inventory: expected one unconditional include of {relative}"
        ));
    }
    Ok(())
}
