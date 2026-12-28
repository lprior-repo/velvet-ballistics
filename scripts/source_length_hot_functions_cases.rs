use super::gate_fixture::{self, Case};
use super::{long_functions, production_graph, unreadable};
use std::path::Path;

const HOT: &str = "crates/a/src/lib.rs";
const LONG: &str = "struct S { #[cfg(test)] probe: u8 }\nfn long() {\n1;\n2;\n3;\n4;\n5;\n6;\n7;\n8;\n9;\n10;\n11;\n12;\n13;\n14;\n15;\n16;\n17;\n18;\n19;\n20;\n21;\n22;\n23;\n24;\n25;\n}";
const SHORT: &str = "fn short() {\n1;\n}\n#[cfg(test)]\nmod tests;\nfn also_short() {\n2;\n}";

const CASES: &[Case] = &[
    Case {
        label: "long-after-test-field",
        files: &[(HOT, LONG)],
        findings: &["crates/a/src/lib.rs|long|2|28|26"],
    },
    Case {
        label: "short",
        files: &[(HOT, SHORT), ("crates/a/src/tests.rs", LONG)],
        findings: &[],
    },
];

fn scan(root: &Path) -> Result<Vec<String>, String> {
    let graph = production_graph::load(root)?;
    let found = long_functions(&graph, &[HOT, "crates/a/src/tests.rs"]);
    Ok(found.iter().map(|long| long.row()).collect())
}

pub(crate) fn run() -> bool {
    let here = Path::new(".");
    let refused =
        unreadable(here, &[]).is_some() && unreadable(here, &["crates/none.rs"]).is_some();
    if !refused {
        eprintln!("SelfTest: an empty or wrong list of hot files was accepted");
    }
    gate_fixture::run("hot-functions", CASES, scan) && refused
}
