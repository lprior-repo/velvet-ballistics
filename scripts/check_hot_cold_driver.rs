use std::path::Path;

use super::gate_fixture::{self, Case};
use super::{HOT_CRATES, scan};

const EMPTY: &str = "fn f() {}";
const CORE: (&str, &str) = ("crates/vb_core/src/lib.rs", EMPTY);
const STORAGE: (&str, &str) = ("crates/vb_storage/src/lib.rs", EMPTY);
const IPC: (&str, &str) = ("crates/vb_ipc/src/lib.rs", EMPTY);
const ENGINE: &str = "crates/vb_runtime/src/engine.rs";

const fn case(
    label: &'static str,
    files: &'static [(&'static str, &'static str)],
    findings: &'static [&'static str],
) -> Case {
    Case {
        label,
        files,
        findings,
    }
}

const CASES: &[Case] = &[
    case(
        "one-line",
        &[
            CORE,
            STORAGE,
            IPC,
            (
                ENGINE,
                "pub fn bad() { println!(\"x\"); let _m: HashMap<String, u8> = HashMap::new(); let _c = std::sync::mpsc::channel(); }\n",
            ),
        ],
        &[
            "CHANNEL-UNBOUNDED-001:1",
            "FORMAT-PRINT-001:1",
            "MAP-STRING-001:1",
        ],
    ),
    case(
        "after-test-module-declaration",
        &[
            CORE,
            STORAGE,
            IPC,
            (
                ENGINE,
                "#[cfg(test)]\nmod tests;\nfn bad() {\n println!();\n}",
            ),
            (
                "crates/vb_runtime/src/engine/tests.rs",
                "fn f() { println!(); }",
            ),
        ],
        &["FORMAT-PRINT-001:4"],
    ),
    case(
        "typed-channel",
        &[
            CORE,
            STORAGE,
            IPC,
            (
                ENGINE,
                "fn bad() {\n let _c = std::sync::mpsc::channel::<u8>();\n}",
            ),
        ],
        &["CHANNEL-UNBOUNDED-001:2"],
    ),
    case(
        "imported-channel",
        &[
            CORE,
            STORAGE,
            IPC,
            (
                ENGINE,
                "use std::sync::mpsc::{\n Sender, channel,\n};\nfn bad() { let _c = channel(); }",
            ),
        ],
        &["CHANNEL-UNBOUNDED-001:2"],
    ),
    case(
        "map-over-two-lines",
        &[
            CORE,
            STORAGE,
            IPC,
            (
                ENGINE,
                "struct M<'a> {\n m: HashMap<\n  &'a str,\n  u8>,\n}",
            ),
        ],
        &["MAP-STRING-001:2"],
    ),
    case(
        "bounded-and-cold",
        &[
            CORE,
            STORAGE,
            IPC,
            (
                ENGINE,
                "// println!()\nfn ok() { let _c = std::sync::mpsc::sync_channel::<u8>(1); let _m: HashMap<u64, String> = HashMap::new(); }",
            ),
            (
                "crates/vb_runtime/src/diagnostic.rs",
                "pub fn ok() { println!(\"diagnostic only\"); }\n",
            ),
        ],
        &[],
    ),
    case(
        "included-from-outside-src",
        &[
            CORE,
            STORAGE,
            IPC,
            (ENGINE, "include!(\"../../../gen/trace.rs\");"),
            ("gen/trace.rs", "\nfn bad() { println!(); }"),
            (
                "crates/vb_runtime/build.rs",
                "fn main() { println!(\"cargo:rerun-if-changed=x\"); }",
            ),
        ],
        &["FORMAT-PRINT-001:2"],
    ),
    case(
        "other-spellings",
        &[
            CORE,
            STORAGE,
            IPC,
            (
                ENGINE,
                "use std::sync::mpsc::*;\nuse std::sync::mpsc as pipe;\nfn a() { flume::unbounded() }\ntype B = HashMap<std::string::String, u8>;\ntype C = BTreeMap<Arc<str>, u8>;\ntype D = HashMap<Box<str>, u8>;\nfn e() { writeln!(std::io::stdout(), \"x\"); }\ntype F = HashMap<Key<String>, u8>;\ntype G = HashMap<ids::RunId, Arc<str>>;",
            ),
        ],
        &[
            "CHANNEL-UNBOUNDED-001:1",
            "CHANNEL-UNBOUNDED-001:2",
            "CHANNEL-UNBOUNDED-001:3",
            "MAP-STRING-001:4",
            "MAP-STRING-001:5",
            "MAP-STRING-001:6",
            "FORMAT-PRINT-001:7",
        ],
    ),
];

fn classes(root: &Path) -> Result<Vec<String>, String> {
    let found = scan(root)?.violations.into_iter();
    Ok(found
        .map(|finding| format!("{}:{}", finding.class_id, finding.line_no))
        .collect())
}

fn self_test() -> i32 {
    if gate_fixture::run("hot-cold", CASES, classes) {
        println!("FixturePass: hot/cold forbidden API scanner");
        return 0;
    }
    1
}

pub(crate) fn run() -> i32 {
    if std::env::args().any(|arg| arg == "--self-test") {
        return self_test();
    }
    let scan = match scan(Path::new(".")) {
        Ok(scan) => scan,
        Err(error) => {
            eprintln!("{error}");
            return 3;
        }
    };
    scan.classified.iter().for_each(|line| println!("{line}"));
    for finding in &scan.justified {
        println!(
            "JustifiedException|{}|{}|line={}",
            finding.class_id, finding.rel_path, finding.line_no
        );
    }
    for finding in &scan.violations {
        println!(
            "ViolationFound|{}|{}|line={}|{}",
            finding.class_id, finding.rel_path, finding.line_no, finding.text
        );
    }
    println!(
        "ScanSummary|hot_crates={}|classified={}|violations={}|justified={}",
        HOT_CRATES.join(","),
        scan.classified.len(),
        scan.violations.len(),
        scan.justified.len()
    );
    if scan.violations.is_empty() { 0 } else { 2 }
}
