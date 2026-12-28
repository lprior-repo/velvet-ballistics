//! Fixtures that lost rows, files that are no test code, and assertions that moved to a helper.
use super::check_test_integrity_weaker_cases::{Case, Files, OTHER, SUITE, case};

const INLINE: &str = "crates/vb_runtime/src/shard/lease.rs";
const ROWS: &str = "crates/vb_runtime/tests/fixtures/delayed_retry.txt";
const PAIR: Files = &[
    (
        SUITE,
        "#[test]\nfn behavior() { assert!(done()); assert_eq!(state(), 4); }\n",
    ),
    (OTHER, "#[test]\nfn other() { assert_eq!(depth(), 1); }\n"),
];
pub(crate) const CASES: &[Case] = &[
    case(
        "fixture-cut",
        &[(ROWS, "a 1\nb 2\nc 3\n")],
        &[(ROWS, "a 1\nb 2\nb 2\n")],
        &[("ShrunkFixture", ROWS)],
    ),
    case(
        "fixture-grown",
        &[(ROWS, "a 1\nb 2\n")],
        &[(ROWS, "a 2\nb 2\nc 3\n")],
        &[],
    ),
    case(
        "range-in-production",
        &[(
            INLINE,
            "fn f() { for n in 0..4 { g(n); } }\n#[cfg(test)]\nmod checks { #[test] fn t() { assert!(ok()); } }\n",
        )],
        &[(
            INLINE,
            "fn f() -> R { if done() { return Ok(()); } for n in 0..2 { g(n); } Ok(()) }\n#[cfg(test)]\nmod checks { #[test] fn t() { assert!(ok()); } }\n",
        )],
        &[],
    ),
    case(
        "moved-to-a-dead-helper",
        PAIR,
        &[
            (
                SUITE,
                "#[test]\nfn behavior() { assert_eq!(state(), 4); }\n",
            ),
            (
                OTHER,
                "#[test]\nfn other() { assert_eq!(depth(), 1); }\nfn unused() { deeper(); }\nfn deeper() { assert!(done()); }\n",
            ),
        ],
        &[("RemovedAssertion", SUITE)],
    ),
    case(
        "moved-to-a-dead-helper-beside-it",
        PAIR,
        &[(
            SUITE,
            "use helpers::unused;\n#[test]\nfn behavior() { assert_eq!(state(), 4); }\nfn unused() { assert!(done()); }\n",
        )],
        &[("RemovedAssertion", SUITE)],
    ),
    case(
        "moved-to-a-helper-that-a-test-calls",
        PAIR,
        &[
            (
                SUITE,
                "#[test]\nfn behavior() { helpers::settled(); assert_eq!(state(), 4); }\n",
            ),
            (
                "crates/workspace_tests/tests/support/helpers.rs",
                "pub fn settled() { deeper(); }\nfn deeper() { assert!(done()); }\n",
            ),
        ],
        &[],
    ),
    case(
        "a-review-that-quotes-tests",
        &[("docs/reviews/one.tsv", "path\n")],
        &[(
            "docs/reviews/one.tsv",
            "path\na `return;` in front of #[test] is #[ignore]d\n",
        )],
        &[],
    ),
    case(
        "a-test-under-another-ending",
        &[("crates/a/tests/old.pending", "")],
        &[(
            "crates/a/tests/old.pending",
            "#[test]\n#[ignore]\nfn f() { assert_eq!(1, 1); }\n",
        )],
        &[("IgnoredOrSkippedTest", "crates/a/tests/old.pending")],
    ),
];
