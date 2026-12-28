//! Small source trees with a planted violation, or with test code that must not count as one.
use super::gate_fixture::{self, Case};
use super::scan;

const LIB: &str = "crates/a/src/lib.rs";

const CASES: &[Case] = &[
    Case {
        label: "every-panicking-macro",
        files: &[(
            LIB,
            "fn f() { todo!() }\nfn g() { panic!(\"x\") }\nfn h() { unimplemented!() }",
        )],
        findings: &[
            "crates/a/src/lib.rs:1:todo!",
            "crates/a/src/lib.rs:2:panic!",
            "crates/a/src/lib.rs:3:unimplemented!",
        ],
    },
    Case {
        label: "plain",
        files: &[(LIB, "fn f() { assert!(true); }")],
        findings: &["crates/a/src/lib.rs:1:assert!"],
    },
    Case {
        label: "after-test-field",
        files: &[(
            LIB,
            "struct S {\n #[cfg(test)]\n probe: u8,\n kept: u8,\n}\nfn f() {\n unreachable!()\n}",
        )],
        findings: &["crates/a/src/lib.rs:7:unreachable!"],
    },
    Case {
        label: "after-last-test-field",
        files: &[(
            LIB,
            "struct S { #[cfg(test)] pub(crate) probe: Vec<(u8, u8)> }\nfn f() { assert!(true); }",
        )],
        findings: &["crates/a/src/lib.rs:2:assert!"],
    },
    Case {
        label: "after-test-arm",
        files: &[(
            LIB,
            "fn f(x: u8) { match x { #[cfg(test)] 1 => { assert!(true); } _ => { unreachable!() } } }",
        )],
        findings: &["crates/a/src/lib.rs:1:unreachable!"],
    },
    Case {
        label: "after-test-module-declaration",
        files: &[
            (LIB, "#[cfg(test)]\nmod tests;\nfn f() { assert!(true); }"),
            ("crates/a/src/tests.rs", ""),
        ],
        findings: &["crates/a/src/lib.rs:3:assert!"],
    },
    Case {
        label: "test-only-module-with-a-plain-name",
        files: &[
            (LIB, "mod server;"),
            ("crates/a/src/server.rs", "#[cfg(test)]\nmod body_model;"),
            (
                "crates/a/src/server/body_model.rs",
                "mod part; fn f() { assert!(true); }",
            ),
            (
                "crates/a/src/server/body_model/part.rs",
                "fn f() { assert!(true); }",
            ),
        ],
        findings: &[],
    },
    Case {
        label: "production-module-with-a-test-name",
        files: &[
            (LIB, "mod load_tests;"),
            ("crates/a/src/load_tests.rs", "fn f() { assert!(true); }"),
        ],
        findings: &["crates/a/src/load_tests.rs:1:assert!"],
    },
    Case {
        label: "shared-by-test-and-production",
        files: &[
            (
                LIB,
                "#[cfg(test)] mod t { #[path = \"../shared.rs\"] mod shared; }\nmod shared;",
            ),
            ("crates/a/src/shared.rs", "fn f() { assert!(true); }"),
        ],
        findings: &["crates/a/src/shared.rs:1:assert!"],
    },
    Case {
        label: "file-under-an-inner-attribute",
        files: &[
            (LIB, "mod proof;"),
            (
                "crates/a/src/proof.rs",
                "#![forbid(unsafe_code)]\n#![cfg(kani)]\nfn f() { unreachable!() }",
            ),
        ],
        findings: &[],
    },
    Case {
        label: "any-test-or-feature",
        files: &[(
            LIB,
            "#[cfg(any(test, feature = \"x\"))]\nfn f() { assert!(true); }\n#[cfg(all(test, unix))]\nfn g() { assert!(true); }",
        )],
        findings: &["crates/a/src/lib.rs:2:assert!"],
    },
    Case {
        label: "pulled-in-from-outside-src",
        files: &[
            (
                LIB,
                "include!(\"../../../gen/x.rs\");\n#[path = \"../shared/y.rs\"]\nmod y;\n#[cfg(test)]\n#[path = \"../tests/helper.rs\"]\nmod helper;",
            ),
            ("gen/x.rs", "fn f() { panic!(\"x\") }"),
            ("crates/a/shared/y.rs", "mod inner;"),
            ("crates/a/shared/y/inner.rs", "\nfn f() { todo!() }"),
            ("crates/a/tests/helper.rs", "fn f() { panic!(\"x\") }"),
        ],
        findings: &["crates/a/shared/y/inner.rs:2:todo!", "gen/x.rs:1:panic!"],
    },
    Case {
        label: "test-tools-include-what-does-not-ship",
        files: &[
            (LIB, "fn f() {}"),
            (
                "crates/workspace_tests/src/lib.rs",
                "include!(\"../../a/tests/helper.rs\");",
            ),
            ("crates/a/tests/helper.rs", "fn f() { panic!(\"x\") }"),
        ],
        findings: &[],
    },
    Case {
        label: "build-script",
        files: &[
            (LIB, ""),
            ("crates/a/build.rs", "fn main() { panic!(\"x\") }"),
        ],
        findings: &["crates/a/build.rs:1:panic!"],
    },
    Case {
        label: "calls-and-renamed-macros",
        files: &[(
            LIB,
            "use core::unreachable as never;\nfn f() { std::panic::panic_any(1) }\nfn g() { std::process::abort() }\nfn h() { std::panic::resume_unwind(e) }\nuse std::process::{abort as stop, exit};\nfn i(task: Task) { task.abort(); }\nfn abort() {}\nuse std::panic::catch_unwind as caught;",
        )],
        findings: &[
            "crates/a/src/lib.rs:1:unreachable!",
            "crates/a/src/lib.rs:2:panic_any",
            "crates/a/src/lib.rs:3:abort",
            "crates/a/src/lib.rs:4:resume_unwind",
            "crates/a/src/lib.rs:5:abort",
        ],
    },
];

pub(crate) fn run() -> bool {
    gate_fixture::run("panic-surface", CASES, scan)
}
