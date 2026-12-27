use super::source::{excluded, scan_lenient};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use syn::{FnArg, ImplItem, Item, Pat, Type};

const CRATES: [&str; 10] = [
    "vb_core",
    "vb_runtime",
    "vb_storage",
    "vb_ipc",
    "vb_http",
    "vb_compile",
    "vb_expr",
    "vb_yaml",
    "vb_validate",
    "velvet_ballistics",
];

pub(super) struct Function {
    pub(super) id: String,
    pub(super) name: String,
    pub(super) mutator: bool,
}

fn mutating(sig: &syn::Signature) -> bool {
    sig.inputs.iter().any(|input| match input {
        FnArg::Receiver(receiver) => receiver.reference.is_some() && receiver.mutability.is_some(),
        FnArg::Typed(typed) => {
            matches!(&*typed.ty, Type::Reference(reference) if reference.mutability.is_some())
                && !matches!(&*typed.pat, Pat::Wild(_))
        }
    })
}

fn record(
    functions: &mut Vec<Function>,
    prefix: &str,
    owner: &str,
    attrs: &[syn::Attribute],
    sig: &syn::Signature,
) {
    if excluded(attrs) || attrs.iter().any(|attr| attr.path().is_ident("test")) {
        return;
    }
    let name = sig.ident.to_string();
    functions.push(Function {
        id: format!("{prefix}::{owner}{name}"),
        name,
        mutator: mutating(sig),
    });
}

fn macro_mutates(mac: &syn::Macro) -> bool {
    mac.tokens
        .to_string()
        .split(|c: char| !(c.is_alphanumeric() || c == '_'))
        .any(|word| word == "mut")
}

fn refuse_macro(prefix: &str, attrs: &[syn::Attribute], mac: &syn::Macro) -> Result<(), String> {
    if excluded(attrs) || !macro_mutates(mac) {
        return Ok(());
    }
    Err(format!(
        "census cannot see through macro {}! in {prefix} that mentions mut",
        quote::ToTokens::to_token_stream(&mac.path)
    ))
}

fn items(
    functions: &mut Vec<Function>,
    prefix: &str,
    scope: &str,
    list: &[Item],
) -> Result<(), String> {
    for item in list {
        match item {
            Item::Fn(item) => record(functions, prefix, scope, &item.attrs, &item.sig),
            Item::Impl(item) if !excluded(&item.attrs) => {
                let owner = format!(
                    "{scope}{}::",
                    quote::ToTokens::to_token_stream(&item.self_ty)
                );
                for member in &item.items {
                    match member {
                        ImplItem::Fn(method) => {
                            record(functions, prefix, &owner, &method.attrs, &method.sig);
                        }
                        ImplItem::Macro(mac) => refuse_macro(prefix, &mac.attrs, &mac.mac)?,
                        _ => {}
                    }
                }
            }
            Item::Trait(item) if !excluded(&item.attrs) => {
                let owner = format!("{scope}{}::", item.ident);
                for member in &item.items {
                    match member {
                        syn::TraitItem::Fn(method) if method.default.is_some() => {
                            record(functions, prefix, &owner, &method.attrs, &method.sig);
                        }
                        syn::TraitItem::Macro(mac) => refuse_macro(prefix, &mac.attrs, &mac.mac)?,
                        _ => {}
                    }
                }
            }
            Item::Mod(m) if !excluded(&m.attrs) => {
                if let Some((_, children)) = &m.content {
                    let inner = format!("{scope}{}::", m.ident);
                    items(functions, prefix, &inner, children)?;
                }
            }
            Item::Macro(item) => refuse_macro(prefix, &item.attrs, &item.mac)?,
            _ => {}
        }
    }
    Ok(())
}

pub(super) fn functions(root: &Path) -> Result<Vec<Function>, String> {
    let mut found = Vec::new();
    for name in CRATES {
        let base = root.join("crates").join(name).join("src");
        let mut seen = BTreeSet::new();
        for entry in ["lib.rs", "main.rs"] {
            if !base.join(entry).is_file() {
                continue;
            }
            scan_lenient(
                &base,
                entry,
                &mut |path: &std::path::Path, list: &[Item]| {
                    if !seen.insert(path.to_path_buf()) {
                        return Ok(());
                    }
                    let relative = path.strip_prefix(&base).map_err(|e| e.to_string())?;
                    let prefix = format!("{name}/{}", relative.display());
                    items(&mut found, &prefix, "", list)
                },
            )?;
        }
    }
    Ok(found)
}

pub(super) struct Row {
    pub(super) key: String,
    pub(super) bound: bool,
    pub(super) tla: String,
    pub(super) test: String,
    pub(super) reason: String,
    pub(super) count: usize,
    pub(super) digest: String,
}

pub(super) struct Binding {
    pub(super) source_id: String,
    pub(super) census_key: String,
    pub(super) model: String,
    pub(super) verification: String,
}

pub(super) fn parse(text: &str) -> Result<Vec<Row>, String> {
    let mut rows = Vec::new();
    let mut keys = BTreeSet::new();
    for (number, line) in (1_usize..).zip(text.lines()) {
        let fields: Vec<&str> = line.split('\t').collect();
        let [key, class, tla, test, reason, count, digest] = fields[..] else {
            return Err(format!("census row {} needs seven fields", number));
        };
        let bound = match class {
            "bound" => true,
            "excluded" => false,
            other => return Err(format!("census row {key} has unknown class {other}")),
        };
        if !keys.insert(key.to_owned()) {
            return Err(format!("census row {key} is repeated"));
        }
        rows.push(Row {
            key: key.to_owned(),
            bound,
            tla: tla.to_owned(),
            test: test.to_owned(),
            reason: reason.to_owned(),
            count: count
                .parse()
                .map_err(|_| format!("census row {key} has a bad count"))?,
            digest: digest.to_owned(),
        });
    }
    Ok(rows)
}

pub(super) fn validate(root: &Path, rows: &[Row], required: &str) -> Result<(), String> {
    for row in rows {
        if row.bound {
            let known = ["specs/tla", "specs"]
                .iter()
                .any(|dir| root.join(dir).join(format!("{}.tla", row.tla)).is_file());
            if !known {
                return Err(format!(
                    "census row {} names unknown model {}",
                    row.key, row.tla
                ));
            }
            if !required.lines().any(|name| name == row.test) {
                return Err(format!(
                    "census row {} names {} which is not a required replay",
                    row.key, row.test
                ));
            }
        } else if row.reason == "-" || row.reason.is_empty() || row.tla != "-" || row.test != "-" {
            return Err(format!("census exclusion {} needs only a reason", row.key));
        }
    }
    Ok(())
}

fn covers(key: &str, id: &str, name: &str) -> bool {
    if let Some(named) = key.strip_prefix("name:") {
        named == name
    } else if key.ends_with(".rs") {
        id.strip_prefix(key)
            .is_some_and(|rest| rest.starts_with("::"))
    } else {
        id.starts_with(key)
    }
}

pub(super) fn assign<'a>(
    rows: &[Row],
    ids: &'a [(String, String)],
) -> Result<Vec<Vec<&'a str>>, String> {
    let mut assigned: Vec<Vec<&str>> = vec![Vec::new(); rows.len()];
    let mut unbound = Vec::new();
    for (id, name) in ids {
        let named = rows
            .iter()
            .position(|row| row.key.starts_with("name:") && covers(&row.key, id, name));
        let owner = named.or_else(|| {
            rows.iter()
                .enumerate()
                .filter(|(_, row)| !row.key.starts_with("name:") && covers(&row.key, id, name))
                .max_by_key(|(_, row)| row.key.len())
                .map(|(index, _)| index)
        });
        match owner.and_then(|index| assigned.get_mut(index)) {
            Some(row) => row.push(id),
            None => unbound.push(id.as_str()),
        }
    }
    if unbound.is_empty() {
        Ok(assigned)
    } else {
        Err(format!(
            "{} production state mutators have no census binding; first: {}",
            unbound.len(),
            unbound.join(", ")
        ))
    }
}

pub(super) fn fingerprint(ids: &[&str]) -> String {
    let mut hash = blake3::Hasher::new();
    for id in ids {
        hash.update(id.as_bytes()).update(&[0]);
    }
    hash.finalize().to_hex().chars().take(16).collect()
}

pub(super) fn verify(rows: &[Row], assigned: &[Vec<&str>]) -> Result<(), String> {
    for (row, ids) in rows.iter().zip(assigned) {
        if ids.is_empty() {
            return Err(format!(
                "census row {} matches no production mutator",
                row.key
            ));
        }
        if ids.len() != row.count || fingerprint(ids) != row.digest {
            return Err(format!(
                "census row {} drifted: manifest has {} mutators {}, production has {} mutators {}",
                row.key,
                row.count,
                row.digest,
                ids.len(),
                fingerprint(ids)
            ));
        }
    }
    Ok(())
}

pub(super) fn mutators(root: &Path) -> Result<Vec<(String, String)>, String> {
    let mut ids: Vec<(String, String)> = functions(root)?
        .into_iter()
        .filter(|function| function.mutator)
        .map(|function| (function.id, function.name))
        .collect();
    ids.sort();
    let mut seen: std::collections::BTreeMap<String, usize> = std::collections::BTreeMap::new();
    for (id, _) in &mut ids {
        let count = seen.entry(id.clone()).or_insert(0);
        *count = count.saturating_add(1);
        if *count > 1 {
            id.push_str(&format!("#{count}"));
        }
    }
    Ok(ids)
}

pub(super) fn render(rows: &[Row], assigned: &[Vec<&str>]) -> String {
    let mut text = String::new();
    for (row, ids) in rows.iter().zip(assigned) {
        let (class, tla, test, reason) = if row.bound {
            ("bound", row.tla.as_str(), row.test.as_str(), "-")
        } else {
            ("excluded", "-", "-", row.reason.as_str())
        };
        text.push_str(&format!(
            "{}\t{class}\t{tla}\t{test}\t{reason}\t{}\t{}\n",
            row.key,
            ids.len(),
            fingerprint(ids)
        ));
    }
    text
}

pub(super) fn bindings(root: &Path) -> Result<Vec<Binding>, String> {
    let rows = parse(include_str!("../census.tsv"))?;
    validate(root, &rows, include_str!("../required.txt"))?;
    let ids = mutators(root)?;
    let assigned = assign(&rows, &ids)?;
    verify(&rows, &assigned)?;
    let names: BTreeMap<&str, &str> = ids
        .iter()
        .map(|(id, name)| (id.as_str(), name.as_str()))
        .collect();
    let mut bindings = Vec::new();
    for (row, row_ids) in rows.iter().zip(assigned) {
        if !row.bound {
            continue;
        }
        for source_id in row_ids {
            if !names.contains_key(source_id) {
                return Err(format!(
                    "census row {} assigned unknown mutator {source_id}",
                    row.key
                ));
            }
            bindings.push(Binding {
                source_id: source_id.to_owned(),
                census_key: row.key.clone(),
                model: row.tla.clone(),
                verification: row.test.clone(),
            });
        }
    }
    Ok(bindings)
}

pub(super) fn sync(root: &Path) -> Result<String, String> {
    let rows = parse(include_str!("../census.tsv"))?;
    validate(root, &rows, include_str!("../required.txt"))?;
    let ids = mutators(root)?;
    let assigned = assign(&rows, &ids)?;
    Ok(render(&rows, &assigned))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn macro_refusal_pins_mut_detection() {
        let with_mut: syn::Macro = syn::parse_str("m!(fn f(x: &mut u8) {})").expect("macro");
        assert!(refuse_macro("p", &[], &with_mut).is_err());
        let without_mut: syn::Macro = syn::parse_str("m!(fn f(x: &u8) {})").expect("macro");
        assert!(refuse_macro("p", &[], &without_mut).is_ok());
        let mutate_word: syn::Macro = syn::parse_str("m!(fn mutate(x: &u8) {})").expect("macro");
        assert!(refuse_macro("p", &[], &mutate_word).is_ok());
    }

    fn ids(list: &[(&str, &str)]) -> Vec<(String, String)> {
        list.iter()
            .map(|(id, name)| ((*id).to_owned(), (*name).to_owned()))
            .collect()
    }

    fn rows(text: &str) -> Vec<Row> {
        parse(text).expect("rows")
    }

    #[test]
    fn production_mutator_without_a_row_fails_closed() {
        let rows = rows("a/\tbound\tDriveBudget\tt\t-\t1\t-\n");
        let ids = ids(&[("a/x.rs::f", "f"), ("b/y.rs::g", "g")]);
        let error = assign(&rows, &ids).expect_err("unbound");
        assert!(error.contains("b/y.rs::g"), "{error}");
        assert!(!error.contains("a/x.rs::f"), "{error}");
    }

    #[test]
    fn named_rows_beat_paths_and_longest_path_beats_shorter() {
        let rows = rows(
            "a/\tbound\tM\tt\t-\t0\t-\na/deep/\tbound\tM\tt\t-\t0\t-\nname:fmt\texcluded\t-\t-\tr\t0\t-\n",
        );
        let ids = ids(&[
            ("a/deep/x.rs::T::fmt", "fmt"),
            ("a/deep/x.rs::run", "run"),
            ("a/y.rs::run", "run"),
        ]);
        let assigned = assign(&rows, &ids).expect("assigned");
        assert_eq!(assigned[0], ["a/y.rs::run"]);
        assert_eq!(assigned[1], ["a/deep/x.rs::run"]);
        assert_eq!(assigned[2], ["a/deep/x.rs::T::fmt"]);
    }

    #[test]
    fn file_rows_do_not_cover_sibling_files_with_the_same_prefix() {
        let rows = rows("a/x.rs\tbound\tM\tt\t-\t0\t-\n");
        let ids = ids(&[
            ("a/x.rs::f", "f"),
            ("a/x.rs.bak::f", "f"),
            ("a/xy.rs::f", "f"),
        ]);
        let error = assign(&rows, &ids).expect_err("siblings are unbound");
        assert!(error.starts_with("2 production state mutators"), "{error}");
    }

    #[test]
    fn added_removed_or_renamed_mutators_change_the_fingerprint() {
        let original = fingerprint(&["a/x.rs::f", "a/x.rs::g"]);
        assert_ne!(original, fingerprint(&["a/x.rs::f"]));
        assert_ne!(original, fingerprint(&["a/x.rs::f", "a/x.rs::h"]));
        assert_ne!(
            original,
            fingerprint(&["a/x.rs::f", "a/x.rs::g", "a/x.rs::i"])
        );
        assert_eq!(original, fingerprint(&["a/x.rs::f", "a/x.rs::g"]));
    }

    #[test]
    fn manifest_drift_and_stale_rows_are_rejected() {
        let ids = ids(&[("a/x.rs::f", "f"), ("a/x.rs::g", "g")]);
        let current = fingerprint(&["a/x.rs::f", "a/x.rs::g"]);
        let exact = rows(&format!("a/\tbound\tM\tt\t-\t2\t{current}\n"));
        let assigned = assign(&exact, &ids).expect("assigned");
        verify(&exact, &assigned).expect("exact");

        let grown = rows(&format!("a/\tbound\tM\tt\t-\t1\t{current}\n"));
        let assigned = assign(&grown, &ids).expect("assigned");
        assert!(
            verify(&grown, &assigned)
                .expect_err("count")
                .contains("drifted")
        );

        let swapped = rows("a/\tbound\tM\tt\t-\t2\t0000000000000000\n");
        let assigned = assign(&swapped, &ids).expect("assigned");
        assert!(verify(&swapped, &assigned).is_err());

        let stale = rows(&format!(
            "a/\tbound\tM\tt\t-\t2\t{current}\nz/\tbound\tM\tt\t-\t0\t{}\n",
            fingerprint(&[])
        ));
        let assigned = assign(&stale, &ids).expect("assigned");
        assert!(
            verify(&stale, &assigned)
                .expect_err("stale")
                .contains("matches no production")
        );
    }

    #[test]
    fn rows_must_name_a_real_model_and_a_required_replay() {
        let root = crate::runner::root();
        let known = rows("a/\tbound\tDriveBudget\treplay\t-\t1\t-\n");
        validate(root, &known, "replay\n").expect("valid");
        let missing_test = validate(root, &known, "other\n").expect_err("test");
        assert!(
            missing_test.contains("not a required replay"),
            "{missing_test}"
        );
        let ghost = rows("a/\tbound\tNoSuchModel\treplay\t-\t1\t-\n");
        assert!(
            validate(root, &ghost, "replay\n")
                .expect_err("model")
                .contains("unknown model")
        );
        let unexplained = rows("a/\texcluded\t-\t-\t-\t1\t-\n");
        assert!(validate(root, &unexplained, "").is_err());
        let hybrid = rows("a/\texcluded\tDriveBudget\t-\treason\t1\t-\n");
        assert!(validate(root, &hybrid, "").is_err());
    }

    #[test]
    fn mutating_signatures_include_receivers_and_named_mutable_borrows() {
        let parse = |source: &str| -> bool {
            let item: syn::ItemFn = syn::parse_str(source).expect("fn");
            mutating(&item.sig)
        };
        assert!(parse("fn f(state: &mut State) {}"));
        assert!(!parse("fn f(state: &State) {}"));
        assert!(!parse("fn f(state: State) {}"));
        assert!(!parse("fn f(_: &mut State) {}"));
        let method: syn::ImplItemFn = syn::parse_str("fn f(&mut self) {}").expect("method");
        assert!(mutating(&method.sig));
        let shared: syn::ImplItemFn = syn::parse_str("fn f(&self) {}").expect("method");
        assert!(!mutating(&shared.sig));
    }
}
