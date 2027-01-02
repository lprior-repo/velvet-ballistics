# Proving dense Flow and plans

The files here are legacy dense Flow and frozen plans. They are the only sources that the proof commands read today. Write new workflows in the spelled-out `wf v=1` form, which [the specification](../../velvet-language.md#write-this) shows first. `expand` prints that form for a dense file. No command turns it back into the dense form.

See [Part L](../../velvet-language.md#part-l--legacy-dense-flow) for dense Flow, [Part P](../../velvet-language.md#part-p--plans) for plans and [Part D](../../velvet-language.md#part-d--symbolic-proofs) for the proof rules. From the repository root run

```sh
d=docs/velvet-1/general
f="$d/examples/impact.vl"
m="$d/contracts/impact.json"
tmp=$(mktemp -d)
cargo run --locked -q -p velvet-compiler -- plan "$f" "$m"
cargo run --locked -q -p velvet-compiler -- explain "$f" "$m"
cargo run --locked -q -p velvet-compiler -- prove "$f" "$m" > "$tmp/proof"
cargo run --locked -q -p velvet-compiler -- verify "$f" "$m" "$tmp/proof"
```

Use the matching source and contract basename. The host supplies the contract independently of the workflow author. These commands never run a workflow. Use `structural` with just a file name to check a spelled-out file.
