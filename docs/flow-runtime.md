# Running a Flow

One command checks a Flow file, lowers it to the runtime's own plan and runs it on the same shards and the same Fjall journal that execute YAML workflows.

```sh
cargo build --locked -p velvet-ballistics
target/debug/velvet-ballistics run-flow examples/flow/ratio.vl \
  --contract examples/flow/ratio.json \
  --input examples/flow/ratio.input.json \
  --db /tmp/flow-journal
```

```text
run 1798847524268211523 completed, steps=6
result {"quotient":-3,"rest":2}
```

The input is `{"by":3,"value":-7}`. Flow division rounds so that the remainder is never negative. `--emit yaml` and `--emit postcard` print the run id, plan digest, step count and result as one record.

| Argument | What it holds |
| --- | --- |
| `<workflow.vl>` | The workflow in the spelled-out `wf v=1` form |
| `--contract` | The host's `vl-proof-1` contract. It names the types and limits and holds the exact approved bytes of the workflow |
| `--input` | One JSON value of the contract's input type |
| `--db` | The journal directory. It is created if it is missing |

The exit code is 0 for a result, 1 for a failed run, 2 for an input or a file that does not fit, 3 for a workflow that was refused and 5 for a storage error. Nothing is stored for a run that ends with 2 or 3.

## The authored form

[`triage.vl`](../examples/flow/triage.vl) reads

```text
wf v=1 name=triage to=5s max_bytes=4096 root=main
const floor=80
graph main input=review result=decision start=rate
node rate kind=pass uses=[in.score,in.tries] sets=[points]
  pass set=[points=in.tries==0?in.score:in.score-in.tries*5] next=decide
node decide kind=choice uses=[in.blocked,points] sets=[label]
  when cond=(!in.blocked&&v.points>=c.floor) set=[label="ship"] next=done
  else set=[label="hold"] next=done
node done kind=succeed uses=[in.owner,label,points] sets=[]
  succeed out={label=v.label,owner=in.owner,points=v.points}
```

The checker folds this form to the dense form, checks that one and requires the two to expand to the same bytes. A dense file is also accepted. Its bytes, meaning and identity are unchanged.

## What happens to a run

1. The checker compares the file with the contract. A changed byte gives `E_POLICY`.
2. The checker proves types, ranges, exits and budgets. A failed proof stops here.
3. The graph is lowered to runtime nodes. `&&`, `||` and `?:` become branches, so an operand that is not needed is never evaluated.
4. The runtime's own validation and artifact verification run on the plan, as they do for YAML.
5. The source, the plan, the input and the admission are stored with strict durability.
6. The runtime activates the stored run, journals each step and hands over the result.

The plan digest covers the source, the contract, the checker version and the lowering rules. A stored run can't move to another contract.

`inspect`, `events`, `trace` and `replay` read the run from the same journal. `retry <run_id> --from-start` stores it again with the same input and time limit, and `resume` drives it. A run that stopped between two steps goes on from the journal.

## What runs

| Part | Runs | Refused for now |
| --- | --- | --- |
| Nodes | `pass`, `choice`, `succeed` | `fail`, `wait`, `task`, `http`, `map`, `loop`, `parallel`, `observe`, `report` and child graphs |
| Exits | `next`, `succeed` | `fail`, error handlers, `retry` and `rate` |
| Integers | `+ - * / %`, negation and every comparison | |
| Booleans | `! && \|\| ?: ifelse` and equality | Ordering |
| Texts and labels | Literals, equality, members of records and lists | Ordering and text functions |
| Floats | Literals, comparisons and results | Input values |
| Lists and records | Building, reading a field, `len` of a list, results | Equality and the other list functions |
| Names | `in`, `v` and `c` with their fields | `ctx`, `err` and `res` |
| Types | `int`, `bool`, `float`, `unit`, `null`, `text`, `labels`, `list`, `record` | `bytes`, `instant`, `variant`, `tuple`, `option`, `result` |
| Profiles | `vl-proof-1` Flow | The plan profile |

Everything in the last column gives `not supported by this runtime yet`, with the part and its place, or a checker code. Nothing is skipped or approximated.

## Points to know

- **Lazy operands are still proved.** The checker asks for a proof that every operand is safe, also one that might not be evaluated. It refuses `in.by!=0&&in.value/in.by>1` with `E_DIV_ZERO`. Put the division behind a `choice`, as [`ratio.vl`](../examples/flow/ratio.vl) does. The runtime does short-circuit. The tests in `crates/vb_compile/src/flow/tests.rs` show this on plans that skip the checker.
- **`to` is a deadline.** It counts from the accepted start and survives a restart. The Flow window excludes its end. The runtime still allows the last millisecond. A limit above 30 days is refused.
- **`unit` and `null` both print as `null`.**
- **A text holds at most 4,096 bytes**, the limit of the runtime's text store.
- **The journal is always strict.** No option weakens it.
