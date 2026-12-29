# VB-056: fallible test comparisons against e1c2ebb62

The scanner reports syntactic differences, including assertions rewritten as
error returns. This review covers the specific blobs in the accompanying rows.
It does not approve other revisions of these tests or change any scanner rule.

## Core and expression cases

- In old_analysis_tests/plans.rs, hurt returns for an empty node list. The old
  modulo-one computation followed by get_mut(0) also returned for that case.
  For nonempty lists the same divisor and same damage indices apply. This is
  a mutation helper, not an early successful return from the property test.
- The secrets test still compares the entire validation result with Err(invalid()).
  The diagnostic-code test compares each entry with the same prior entries via
  take(index). Both now return errors rather than panic on mismatch.
- In budgets_and_proptests, body = start + 1 maps 0..depth bijectively to
  1..=depth, including the empty range. Descending control IDs are last - body,
  and done is control + 1. TotalSteps and NestingDepth still call the exact
  detail checker; fixture construction errors now propagate first.
- metrics, small_linear, action_pass_properties and the small graph retries
  still calculate sums, products, caps and the independent batch byte count.
  Strict or checked operations reject overflow rather than wrap the oracle.
  deep_size compares both conversion paths to the same widened length.
  The expression successor uses overflowing_add: None exactly at usize::MAX,
  otherwise Some(i + 1). First-element comparisons in edge_tests still require
  the element, and -314.0 / 100.0 has the same f64 value as -3.14.
- Section 36: VB-144 replaced an integer overflow string with IntegerOverflow.
  The malformed Copy now must fail admission with UnfinishableNode at zero;
  the defensive execution test still requires MissingOutputSlot at zero.
  A validated Copy with missing input additionally requires SlotUninitialized.
  Both paths check the failed transition. The 21 previously failing cases and
  all 108 tests in the target passed in the focused Rust run.

## HTTP

The local conformance cases still compare the independent source fingerprint,
field separation cases and all ordered receipts. The fixtures propagate setup
errors. Both cleanup tests require a specific CustodyUnwind payload, not merely
any panic. The local header probe checks the exact unwind message. The read
adapter records every request length; comparing that vector against the complete
trace checks both number and size, outside error translation. Byte ranges use
checked end positions. The 130 body rows remain unchanged. The real all-feature
HTTP library suite passed all 118 tests, including the loopback transport.

## Validation and YAML

The fact table checks entire slot arrays including untouched None entries.
Schema tests match Some slices of exact length with the same manual trigger,
string and ordered s1/s2 IDs. Duplicate capability expectations explicitly
supply a, a, b, a for the four first occurrences instead of indexing names.
Source map construction fails the test on error; nonempty map, node zero,
positive line, span membership, source text and exact coordinates remain checked.

The locked all-feature library run on 543c67943 passed 3,341 core, 1,053
expression, 118 HTTP, 801 validation and 225 YAML tests. These are test
results, not a claim that every workspace proof or transition has been measured.
