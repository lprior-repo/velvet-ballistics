use super::{parse_source, source};
use std::{collections::BTreeSet, fs, path::Path};
use syn::{Item, parse_quote};

const REPLAY: &str = "transport::body_model::http_body_replays_tlc_completions";
const FIXTURES: &str = "crates/vb_http/tests/fixtures";

pub(super) fn check(root: &Path) -> Result<(), String> {
    let reviewed = fs::read_to_string(root.join(FIXTURES).join("http_body.tsv"))
        .map_err(|e| format!("HTTP body inventory: {e}"))?;
    if graph(root)?.iter().map(String::as_str).ne(reviewed.lines()) {
        return Err("unbound HttpBody source or action; review cargo dst body-graph".into());
    }
    Ok(())
}

pub(super) fn graph(root: &Path) -> Result<BTreeSet<String>, String> {
    if !include_str!("../required.txt")
        .lines()
        .any(|name| name == REPLAY)
    {
        return Err("HttpBody replay not mandatory".into());
    }
    let src = root.join("crates/vb_http/src");
    let transport = parse_source(&src, "transport.rs")?;
    let replay: Item = parse_quote! {
        #[cfg(test)]
        mod body_model;
    };
    if !transport.items.contains(&replay) {
        return Err("HttpBody replay missing or redirected".into());
    }
    let mut graph = BTreeSet::new();
    graph.insert(format!(
        "HttpBody\tExchange\ttransport.rs\t{}",
        source::digest(&transport.items)
    ));
    for (stage, path) in [
        ("Limits", "limits.rs"),
        ("Read", "transport/body.rs"),
        ("Replay", "transport/body_model.rs"),
    ] {
        let file = parse_source(&src, path)?;
        graph.insert(format!(
            "HttpBody\t{stage}\t{path}\t{}",
            source::digest(&file.items)
        ));
    }
    let rows = fs::read_to_string(root.join(FIXTURES).join("http_body.txt"))
        .map_err(|e| format!("HttpBody rows: {e}"))?;
    graph.insert(format!(
        "HttpFixture\thttp_body.txt\t{}",
        blake3::hash(rows.as_bytes())
    ));
    for row in rows.lines() {
        let mut fields = row.split('|');
        let [
            Some(_),
            Some(_),
            Some(_),
            Some(op),
            Some(_),
            Some(next),
            Some(_),
            None,
        ] = std::array::from_fn(|_| fields.next())
        else {
            return Err(format!("malformed HttpBody row: {row}"));
        };
        match (op, next) {
            ("Chunk", "Read" | "BodyLimit")
            | ("Eof", "Done" | "Transport")
            | ("TimedOut" | "WouldBlock", "Timeout")
            | ("Reset", "Transport") => {
                graph.insert(format!(
                    "HttpAction\tRead\tBody::request\t{op}\tBody::complete\t{next}\t{REPLAY}"
                ));
            }
            _ => return Err(format!("unbound HttpBody completion: {row}")),
        }
    }
    Ok(graph)
}
