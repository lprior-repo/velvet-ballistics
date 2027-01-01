# Velvet 1.5 conformance kit

Read the [specification](../velvet-language.md), [compiler guide](general/README.md) and [verification record](REVIEW.md).

Run `bash scripts/check-velvet-native.sh` from the repository root. The script checks the expanded fixtures against cases.json, runs the Rust tests, checks the policy module with Verus and cross-checks generated arithmetic with Z3. The dense directory holds earlier profile examples. The general directory contains the current programs and trusted contract fixtures.
