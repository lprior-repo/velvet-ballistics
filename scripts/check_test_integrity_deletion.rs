use super::Finding;
use super::check_test_integrity_paths::{has_exact_assertion, has_test_decl};

fn count_signals(text: &str) -> (usize, usize) {
    let mut decls = 0usize;
    let mut exact = 0usize;
    for line in text.lines() {
        if has_test_decl(line) {
            decls += 1;
        }
        if has_exact_assertion(line) {
            exact += 1;
        }
    }
    (decls, exact)
}

pub(crate) fn deletion_findings(path: &str, base_bytes: Option<&[u8]>) -> Vec<Finding> {
    let mut findings = vec![Finding {
        kind: "DeletedTestFile",
        path: path.to_owned(),
        detail: "deleted file contained tests or test assertions".to_owned(),
        notes: Vec::new(),
    }];
    if let Some(bytes) = base_bytes {
        if let Ok(text) = std::str::from_utf8(bytes) {
            let (decls, exact) = count_signals(text);
            if decls > 0 {
                findings.push(Finding {
                    kind: "DeletedTestDeclaration",
                    path: path.to_owned(),
                    detail: format!("removed_declarations={decls} added_declarations=0"),
                    notes: Vec::new(),
                });
            }
            if exact > 0 {
                findings.push(Finding {
                    kind: "WeakenedAssertion",
                    path: path.to_owned(),
                    detail: format!("removed_exact={exact} added_exact=0 added_weak=0"),
                    notes: Vec::new(),
                });
            }
        }
    }
    findings
}
