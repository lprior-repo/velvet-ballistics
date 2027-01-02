# Velvet 1.5 conformance kit

This kit covers edition 1.5 and the forms before it. Read [Legacy forms](legacy-forms.md), the [compiler guide](general/README.md) and [verification record](REVIEW.md).

Run `bash scripts/check-velvet-native.sh` from the repository root. The script checks the spelled-out fixtures against cases.json, runs the Rust tests, checks the policy module with Verus and cross-checks generated arithmetic with Z3.

| Directory | Holds |
| --- | --- |
| `valid`, `invalid` | Flow in the spelled-out `wf v=1` form, as edition 1.5 defines it. Only grammar and graph checks read it today. |
| `general` | Legacy dense Flow and frozen plans, each with its host contract. The proof commands read these. |
| `dense` | Two earlier legacy grammars for `velvet-proof`. |
| `evidence` | The worked C7 files. |

Nothing here runs a workflow. [Flowlang status](../flowlang-status.md) says what each tool does. [The Flowlang Specification](../velvet-language.md) defines edition 1.6, the language for new workflows.
