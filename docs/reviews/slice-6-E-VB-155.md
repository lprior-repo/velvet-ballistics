# VB-155: absent headers and negation

Historical issue reproduced, no current caller. Commit `66c1cd0f9` deleted
`vb_http`'s Hurl subsystem. `crates/vb_http/src/lib.rs:3-24` exposes response
observation, not predicate evaluation. No tracked Rust or Hurl assertions
remain to patch. Do not restore the parser for this check.

At the deletion parent, `hurl_headers.rs:134` returns false on missing input
and `hurl_evaluation.rs` negates that result. Removing the first assertion
therefore lets a missing required header pass. This tests the repository's
former evaluator, not the external Hurl CLI. Replay from the repository root
with Git history and rustc:

```bash
set -eu
d=$(mktemp -d ./vb155.XXXXXX)
trap 'rm -r "$d"' EXIT
rev=b8bccc7374982dbd10c9e63616b34a7675351daf
for file in hurl{,_evaluation,_headers,_integer,_syntax}.rs; do
    git show "$rev:crates/vb_http/src/$file" > "$d/$file"
done
rustc --edition=2024 --crate-type lib "$d/hurl.rs" -o "$d/libhurl.rlib"
rustc --edition=2024 --test --extern hurl="$d/libhurl.rlib" -o "$d/check" - <<'RS'
use hurl::*;
#[test]
fn required_header() -> Result<(), Box<dyn std::error::Error>> {
    let prefix = "GET /\nHTTP 200\n[Asserts]\n";
    let negative = "header \"X\" not contains \"bad\"";
    let source = format!("{prefix}header \"X\" exists\n{negative}");
    let mutant = format!("{prefix}{negative}");
    let check = |input: &str, headers: &[ResponseHeader<'_>]| {
        let plan = parse_hurl_with_header_predicates(input)?;
        Ok::<_, HurlParseError>(evaluate_hurl_with_headers(&plan, 200, headers, b""))
    };
    let failure = |index| Err(HurlEvalError::AssertionFailed { index });
    assert_eq!(check(&source, &[])?, failure(1));
    assert_eq!(check(&mutant, &[])?, Ok(()));
    let header = |value| ResponseHeader { name: "x", value };
    assert_eq!(check(&source, &[header("good")])?, Ok(()));
    assert_eq!(check(&source, &[header("badger")])?, failure(2));
    Ok(())
}
RS
"$d/check" --exact required_header
```
