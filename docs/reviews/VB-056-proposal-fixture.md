# VB-056: duplicate proposal regression

The five findings in scripts/test-integrity-propose.sh are fixture text, not
changes to the execution of project tests. The shell script creates a temporary
Git repository below target, commits three synthetic Rust tests as its base,
and changes only that temporary source. It never runs or modifies the workspace
suite. No project test is marked ignored.

- The first and third sed insertions deliberately cause two identical findings.
  The regression requires both to remain visible before and after justification.
- The second insertion carries a distinct reason. Its review identity must not
  collapse into the first, even though the source path and finding kind match.
- The key assignment matches the two identical diagnostics; the final grep for
  the distinct reason checks the third diagnostic separately. Both are expected
  output strings, not test attributes.

The gate must fail on the original findings, accept its own generated proposal,
then reject the doubled ledger explicitly for a duplicate record. Deduplication
applies only to proposal rows, not to detected findings or to ledger validation.
The standalone CLI test passed with all these checks enabled.
