use super::{parse_source, source};
use std::{collections::BTreeSet, fs, path::Path};
use syn::{ImplItem, Item, Stmt, parse_quote};

const REPLAY: &str = "codec::decode_model::journal_decode_replays_tlc_fault_pairs";
const FIXTURES: &str = "crates/vb_storage/tests/fixtures";

pub(super) fn check(root: &Path) -> Result<(), String> {
    let graph = graph(root)?;
    let reviewed = fs::read_to_string(root.join(FIXTURES).join("journal_decode.tsv"))
        .map_err(|e| format!("journal decoder inventory: {e}"))?;
    if graph.iter().map(String::as_str).ne(reviewed.lines()) {
        return Err("unbound JournalDecode source or edge; review cargo dst decoder-graph".into());
    }
    Ok(())
}

pub(super) fn graph(root: &Path) -> Result<BTreeSet<String>, String> {
    if !include_str!("../required.txt")
        .lines()
        .any(|name| name == REPLAY)
    {
        return Err("JournalDecode replay not mandatory".into());
    }
    let storage = root.join("crates/vb_storage/src");
    let codec = parse_source(&storage, "codec/mod.rs")?;
    let payload = parse_source(&storage, "codec/payload.rs")?;
    let mut records = codec.items.iter().filter_map(|item| match item {
        Item::Fn(f) if f.sig.ident == "decode_record" => Some(f),
        _ => None,
    });
    let record = records.next().ok_or("missing decode_record")?;
    if records.next().is_some() || !record.attrs.is_empty() || !ordered(&record.block.stmts) {
        return Err("JournalDecode: Postcard must only receive the checked payload".into());
    }
    let mut checked = payload.items.iter().filter_map(|item| match item {
        Item::Impl(block)
            if block.trait_.is_none()
                && block.attrs.is_empty()
                && *block.self_ty == parse_quote!(CheckedHeader<'a>) =>
        {
            Some(block)
        }
        _ => None,
    });
    let block = checked.next().ok_or("missing CheckedHeader")?;
    let mut bodies = block.items.iter().filter_map(|item| match item {
        ImplItem::Fn(method) if method.sig.ident == "into_payload" => Some(method),
        _ => None,
    });
    let body = bodies.next().ok_or("missing payload admission")?;
    if checked.next().is_some()
        || bodies.next().is_some()
        || !body.attrs.is_empty()
        || !bound(&body.block.stmts)
    {
        return Err("JournalDecode: production body, length or digest is unbound".into());
    }
    let mut graph = BTreeSet::new();
    let mut replay_modules = codec
        .items
        .iter()
        .filter(|item| matches!(item, Item::Mod(module) if module.ident == "decode_model"));
    let replay_module: Item = parse_quote! {
        #[cfg(test)]
        mod decode_model;
    };
    if replay_modules.next() != Some(&replay_module) || replay_modules.next().is_some() {
        return Err("JournalDecode replay module missing or redirected".into());
    }
    for (stage, path) in [
        ("Replay", "codec/decode_model.rs"),
        ("Header", "codec/header.rs"),
        ("Header", "codec/validation.rs"),
        ("Kind", "records/kind.rs"),
        ("Kind", "records/kind_magic.rs"),
        ("Record", "codec/kind_parity.rs"),
        ("Record", "events/wire.rs"),
        ("Record", "events/wire_deserialize.rs"),
        ("Event", "events/validity.rs"),
    ] {
        let file = parse_source(&storage, path)?;
        graph.insert(format!(
            "JournalDecode\t{stage}\t{path}\t{}",
            source::digest(&file.items)
        ));
    }
    graph.insert(format!(
        "JournalDecode\tPayload\tcodec/payload.rs\t{}",
        source::digest(&payload.items)
    ));
    graph.insert(format!(
        "JournalDecode\tKind,Record,Event\tcodec/mod.rs\t{}",
        source::digest(&codec.items)
    ));
    let fixture = fs::read_to_string(root.join(FIXTURES).join("journal_decode.txt"))
        .map_err(|e| format!("JournalDecode rows: {e}"))?;
    graph.insert(format!(
        "JournalFixture\tjournal_decode.txt\t{}",
        blake3::hash(fixture.as_bytes())
    ));
    for row in fixture.lines() {
        let mut fields = row.split('|');
        let [
            Some(_),
            Some(_),
            Some(stage),
            Some(disposition),
            Some(next),
            None,
        ] = std::array::from_fn(|_| fields.next())
        else {
            return Err(format!("bad JournalDecode row: {row}"));
        };
        let handler = match stage {
            "Header" => "CheckedHeader::parse",
            "Kind" => "decode_record",
            "Payload" => "CheckedHeader::into_payload",
            "Record" => "decode_record::<JournalEvent>",
            "Event" => "decode_journal_event",
            _ => return Err(format!("unbound JournalDecode stage: {stage}")),
        };
        graph.insert(format!(
            "JournalAction\t{stage}\t{handler}\t{disposition}\t{next}\t{REPLAY}"
        ));
    }
    Ok(graph)
}

fn ordered(statements: &[Stmt]) -> bool {
    let prefix: syn::Block = parse_quote!({
        let checked = self::payload::CheckedHeader::parse(bytes, expected_magic, max_payload_len)?;
        if checked.header().record_kind == RecordKind::RunContinuation.id() {
            return Err(JournalError::InvalidEvent);
        }
        let (envelope, payload) = checked.into_payload()?;
        let (value, remainder) = T::decode_payload(&envelope, payload)?;
    });
    statements.starts_with(&prefix.stmts)
}

fn bound(statements: &[Stmt]) -> bool {
    let [header, Stmt::Local(binding), Stmt::Expr(result, None)] = statements else {
        return false;
    };
    if *header != parse_quote!(let header = self.header;)
        || binding.pat != parse_quote!(body)
        || !binding.attrs.is_empty()
        || *result
            != parse_quote!(Ok((
                RecordEnvelope {
                    magic: header.magic,
                    schema_version: header.schema_version,
                    record_kind: header.record_kind,
                    sequence: header.sequence,
                },
                body,
            )))
    {
        return false;
    }
    let Some(init) = &binding.init else {
        return false;
    };
    let syn::Expr::Try(call) = &*init.expr else {
        return false;
    };
    let syn::Expr::MethodCall(map) = &*call.expr else {
        return false;
    };
    map.method == "map_err"
        && *map.receiver
            == parse_quote!(admit(
                self.body,
                header.payload_len,
                &header.payload_digest,
                blake3::hash,
            ))
}
