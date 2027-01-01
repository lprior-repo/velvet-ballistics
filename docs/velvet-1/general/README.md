# Dense Flow and plans

Use the [Velvet specification](../../velvet-language.md) for the grammar and proof rules. From the repository root run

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

Use the matching source and contract basename. The host supplies the contract independently of the workflow author. These commands never dispatch work.
