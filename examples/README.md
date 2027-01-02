# Examples

Sample `velvet-ballistics/v1` workflows demonstrating the strict YAML authoring surface. YAML is what runs today. It is frozen, and the format for new workflows is [Velvet Flow](../docs/velvet-language.md), which does not run yet.

- `minimal.yaml` — minimal runnable workflow (`manual` trigger, `set`, `finish`)
- `branching.yaml` — arithmetic/comparison expressions and conditional branching (`choose` with `branches` and `otherwise`)
- `webhook_approval.yaml` — webhook-triggered human-in-the-loop approval (`webhook` trigger, `set`, `ask` with `$`-referenced prompt and timeout, `finish`)

## Quickstart

Build the CLI binary once from the repository root:

```bash
cargo build --bin velvet-ballistics
VB=./target/debug/velvet-ballistics
```

### 1. Validate

Check YAML syntax, schema compliance, and compilation:

```bash
$VB validate examples/minimal.yaml
$VB validate examples/branching.yaml
$VB validate examples/webhook_approval.yaml
```

### 2. Verify

Run full static verification (YAML parse, compilation, IR validation, budget computation, boundedness policy; profiles: `quick`, `standard`, `full`):

```bash
$VB verify examples/minimal.yaml --profile full
$VB verify examples/branching.yaml --profile full
$VB verify examples/webhook_approval.yaml --profile full
```

### 3. Diff

Compare two workflow revisions semantically (exits `0` if semantically equivalent, `1` if semantic changes exist):

```bash
$VB diff examples/branching.yaml --against examples/minimal.yaml
```

### 4. Graph

Emit a Graphviz DOT representation of the lowered workflow control-flow graph:

```bash
$VB graph examples/branching.yaml
```

### 5. Compile

Lower a workflow YAML file into a compiled numeric IR artifact (`.vbir`):

```bash
$VB compile examples/minimal.yaml --emit ir --out /tmp/minimal.vbir
$VB compile examples/branching.yaml --emit ir --out /tmp/branching.vbir
$VB compile examples/webhook_approval.yaml --emit ir --out /tmp/webhook_approval.vbir
```

### 6. Run

Zero-input workflows still require a file path for `--input-bin`. Create an empty binary input file first:

```bash
EMPTY_INPUT=$(mktemp)
```

Run directly from YAML (with `--durability none` for ephemeral local execution, or `--durability journaled --db /tmp/vb-db` for persistent storage):

```bash
$VB run examples/minimal.yaml --input-bin "$EMPTY_INPUT" --durability none
$VB run examples/branching.yaml --input-bin "$EMPTY_INPUT" --durability none
```

Or run a precompiled `.vbir` artifact:

```bash
$VB run-compiled /tmp/minimal.vbir --input-bin "$EMPTY_INPUT" --durability none
```

Running `examples/webhook_approval.yaml` executes `prepare_prompt` and `set_timeout`, then suspends at `request_approval` (`ask`) waiting for an external answer (exit `1`, non-terminal after one runtime tick):

```bash
$VB run examples/webhook_approval.yaml --input-bin "$EMPTY_INPUT" --durability none
```
