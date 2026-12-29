use std::path::Path;
use syn::{Item, Stmt, parse_quote};

const ASK: &str = "src/shard/lifecycle/chunk_003_chunks/completion_taint_checks.rs";
pub(super) const ASK_INCLUDE: &str = "../../../verification/kani/kani_ask_answer_lifecycle.rs";

// Permit one parent-relative include only if its complete verifier-only module
// matches. The token scan still checks the rest of the file, including macros.
pub(super) fn ask_include(path: &Path, source: &str) -> Result<bool, String> {
    if path != Path::new(ASK) {
        return Ok(false);
    }
    let module: Item = parse_quote! {
        #[cfg(kani)]
        mod ask_answer_checks {
            include!("../../../verification/kani/kani_ask_answer_lifecycle.rs");
        }
    };
    let file = syn::parse_file(source).map_err(|error| error.to_string())?;
    Ok(file.items.contains(&module))
}

// Each reviewed site contributes at most one token. A second copy or a
// feature in a body, macro or unrelated item cannot consume the same credit.
pub(super) fn sites(path: &Path, file: &syn::File) -> usize {
    match path.to_str() {
        Some("src/queries/outcome.rs") => usize::from(file.items.contains(&parse_quote! {
            #[cfg(any(test, all(kani, feature = "kani-trace-ring")))]
            #[path = "outcome/checks.rs"]
            mod checks;
        })),
        Some("src/primitives/collect.rs") => usize::from(file.items.contains(&parse_quote! {
            #[cfg(any(test, feature = "test-util"))]
            use vb_core::time::DeterministicTimeSource;
        })),
        Some("src/primitives/collect/helpers.rs") => clock_functions(
            file,
            &[
                "install_deterministic_time_source_for_test",
                "restore_real_time_source_for_test",
            ],
        ),
        Some("src/shard/helpers/timer.rs") => timer_sites(file),
        _ => 0,
    }
}

fn clock_functions(file: &syn::File, names: &[&str]) -> usize {
    let guard: syn::Attribute = parse_quote!(#[cfg(any(test, feature = "test-util"))]);
    names
        .iter()
        .filter(|name| {
            file.items.iter().any(|item| {
        matches!(item, Item::Fn(f) if f.sig.ident == **name && f.attrs.contains(&guard))
    })
        })
        .count()
}

fn timer_sites(file: &syn::File) -> usize {
    let locals = [
        r#"
        #[cfg(any(test, feature = "test-util"))]
        thread_local! {
            static TEST_WALL_CLOCK_MILLIS: core::cell::Cell<Option<Option<u64>>> =
                const { core::cell::Cell::new(None) };
        }
    "#,
        r#"
        #[cfg(any(test, feature = "test-util"))]
        thread_local! {
            static TEST_INSTANT: core::cell::Cell<Option<std::time::Instant>> =
                const { core::cell::Cell::new(None) };
        }
    "#,
    ];
    let clocks = clock_functions(file, &["test_wall_clock_millis", "with_test_time"]);
    let cells = locals
        .iter()
        .filter(|text| syn::parse_str::<Item>(text).is_ok_and(|item| file.items.contains(&item)))
        .count();
    clocks
        .saturating_add(cells)
        .saturating_add(timer_reads(file))
}

fn timer_reads(file: &syn::File) -> usize {
    let reads: [(&str, Stmt); 2] = [
        (
            "wall_clock_millis_since_epoch",
            parse_quote! {
                #[cfg(any(test, feature = "test-util"))]
                if let Some(millis) = test_wall_clock_millis() { return millis; }
            },
        ),
        (
            "monotonic_now",
            parse_quote! {
                #[cfg(any(test, feature = "test-util"))]
                if let Some(now) = TEST_INSTANT.get() { return now; }
            },
        ),
    ];
    reads
        .iter()
        .filter(|(name, read)| {
            file.items.iter().any(|item| {
        matches!(item, Item::Fn(f) if f.sig.ident == *name && f.block.stmts.first() == Some(read))
    })
        })
        .count()
}
