//! Run `real_effect_differential --nocapture` with VB_EFFECT_SITES=1 to
//! print candidates. Never write a manifest or interpret sites as hits.
use super::super::super::scan;
use super::{TestResult, check, observations};
use std::collections::{BTreeMap, BTreeSet};
use syn::visit::Visit;

// Match the existing scanner's owner by file, declaration line and name.
// Never guess between definitions, including excluded ones sharing a line.
#[derive(Default)]
struct Bodies<'a> {
    bodies: BTreeMap<usize, Vec<(&'a syn::Signature, &'a syn::Block)>>,
}

impl<'a> Bodies<'a> {
    fn add(&mut self, sig: &'a syn::Signature, body: &'a syn::Block) {
        self.bodies
            .entry(sig.fn_token.span.start().line)
            .or_default()
            .push((sig, body));
    }

    fn lookup(&self, line: usize, name: &str) -> Option<Vec<String>> {
        let [(sig, body)] = self.bodies.get(&line)?.as_slice() else {
            return None;
        };
        (sig.ident == name).then(|| observations(sig, body))
    }
}

impl<'a> Visit<'a> for Bodies<'a> {
    fn visit_item_fn(&mut self, f: &'a syn::ItemFn) {
        self.add(&f.sig, &f.block);
        self.visit_block(&f.block);
    }
    fn visit_impl_item_fn(&mut self, f: &'a syn::ImplItemFn) {
        self.add(&f.sig, &f.block);
        self.visit_block(&f.block);
    }
    fn visit_trait_item_fn(&mut self, f: &'a syn::TraitItemFn) {
        if let Some(body) = &f.default {
            self.add(&f.sig, body);
            self.visit_block(body);
        }
    }
}

#[test]
fn ambiguous_or_wrong_source_is_not_attributed() -> TestResult {
    let file = syn::parse_file("fn a() {} fn b() { batch.commit(); }\nfn c() {}")?;
    let mut index = Bodies::default();
    index.visit_file(&file);
    check(index.lookup(1, "a").is_none(), "ambiguous line attributed")?;
    check(index.lookup(2, "b").is_none(), "wrong function attributed")?;
    check(
        index.lookup(2, "c") == Some(Vec::new()),
        "read-only function not resolved",
    )
}

#[test]
fn real_effect_differential() -> TestResult {
    let root = crate::runner::root();
    let verbose = std::env::var("VB_EFFECT_SITES").as_deref() == Ok("1");
    let mut files = BTreeMap::<String, Vec<scan::Function>>::new();
    for function in scan::functions(root)? {
        let (file, _) = function
            .id
            .split_once("::")
            .ok_or("missing source family")?;
        files.entry(file.to_owned()).or_default().push(function);
    }
    let mut counts = BTreeMap::<(bool, usize), usize>::new();
    let mut controls = BTreeSet::new();
    let mut unresolved = 0usize;
    for (file, functions) in files {
        let (krate, path) = file.split_once('/').ok_or("missing crate")?;
        let text = std::fs::read_to_string(root.join("crates").join(krate).join("src").join(path))?;
        let parsed = syn::parse_file(&text)?;
        let mut index = Bodies::default();
        index.visit_file(&parsed);
        for f in functions {
            let Some(sites) = index.lookup(f.line, &f.name) else {
                unresolved = unresolved.checked_add(1).ok_or("unresolved overflow")?;
                if verbose {
                    println!("unresolved\t{}:{}", f.id, f.line);
                }
                continue;
            };
            let count = counts.entry((f.mutator, sites.len().min(2))).or_default();
            *count = count.checked_add(1).ok_or("function count overflow")?;
            if matches!(
                f.id.as_str(),
                "vb_storage/queue/writer.rs::JournalWriterQueue::enqueue"
                    | "vb_runtime/quota.rs::SharedQuotaLedger::reserve"
                    | "vb_ipc/ingress.rs::submit_to_sender"
            ) {
                controls.insert((f.id.clone(), f.mutator, sites.len()));
            }
            if verbose {
                println!(
                    "candidate\t{}:{}\tmutator={}\t{:?}",
                    f.id, f.line, f.mutator, sites
                );
            }
        }
    }
    println!("syntax only (mutator, 0/1/2+ sites): {counts:?}; unresolved={unresolved}");
    let expected = BTreeSet::from([
        (
            "vb_storage/queue/writer.rs::JournalWriterQueue::enqueue".into(),
            true,
            2,
        ),
        (
            "vb_runtime/quota.rs::SharedQuotaLedger::reserve".into(),
            true,
            3,
        ),
        ("vb_ipc/ingress.rs::submit_to_sender".into(), true, 1),
    ]);
    check(
        controls == expected,
        &format!("unexpected real controls: {controls:?}"),
    )
}
