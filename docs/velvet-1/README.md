# Velvet 1.5 conformance kit

Read the [specification](../velvet-language.md), [compiler guide](general/README.md) and [verification record](REVIEW.md).

Run `bash scripts/check-velvet-native.sh` from the repository root. The script checks the spelled-out fixtures against cases.json, runs the Rust tests, checks the policy module with Verus and cross-checks generated arithmetic with Z3.

| Directory | Holds |
| --- | --- |
| `valid`, `invalid` | Flow in the spelled-out `wf v=1` form, the format for new workflows. Only grammar and graph checks read it today. |
| `general` | Legacy dense Flow and frozen plans, each with its host contract. The proof commands read these. |
| `dense` | Two earlier legacy grammars for `velvet-proof`. |
| `evidence` | The worked C7 files. |

Nothing here runs a workflow. The specification's [status table](../velvet-language.md#what-runs-today) says what each tool does.
