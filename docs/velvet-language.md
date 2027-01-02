# The Velvet language specification

**Edition 1.5** is what the tools on `main` check today. **Edition 1.6** is specified in [Part E](#part-e--edition-16) and not implemented.

![A ribbon divides into four lanes as it crosses a bridge, then rejoins on the far side.](velvet-assets/bridge.png)

Velvet has one format for writing a workflow. It is **Flow**, spelled out one clause per line, in a `.vl` file that begins with `wf v=1`. The text you read is the text a host approves and the text a run executes.

A workflow starts with a value. It passes that value through a graph of named steps and ends with a result or a failure. A step can calculate a value, choose a path, wait, or ask a service to do something. The host decides which services the workflow may use and how much work it may do. A `.vl` file cannot grant itself permission to run. Before the first step, a checker compares the workflow with the host's input types, permissions and limits.

**Start:** [What runs today](#what-runs-today) · [Write this](#write-this) · [Author rules](#author-rules) · [A longer example](#a-longer-example) · [Other formats](#other-formats) · [How to read this specification](#how-to-read-this-specification)

**Flow:** [Grammar](#grammar) · [Graphs and slots](#b3-nested-dag-and-snapshots) · [Values](#b4-values-and-constraints) · [Expressions](#b5-pure-expressions) · [Node behavior](#node-behavior) · [Maps](#b7-map-parallel-and-join) · [Calls and errors](#b8-effects-retries-and-errors) · [Edition 1.6](#part-e--edition-16)

**Checking and recovery:** [Proofs](#part-d--symbolic-proofs) · [Manifest and journal](#part-c--portable-assurance-and-interchange)

**Not for new files:** [Dense Flow](#part-l--legacy-dense-flow) · [Plans](#part-p--plans) · [Compact programs](#part-a--compact-programs)

## What runs today

This specification describes more than the code does. This table says what `main` does. Check it before relying on a section.

| What you have | What the code does with it today |
| --- | --- |
| A spelled-out `wf v=1` file | `velvet-compiler structural` checks its grammar, graph shape, `uses` and `sets`. No tool proves it. Nothing runs it. |
| A dense `flow` file | `velvet-compiler` proves it against a host contract and writes evidence. `expand` prints its spelled-out form. Nothing runs it. |
| A plan file | `velvet-compiler` proves it against a host contract and writes evidence. Nothing runs it. |
| A compact program | The `velvet` command checks it and runs it. |
| A `velvet-ballistics/v1` YAML file | The runtime runs it. It has its [own specification](../velvet-ballistics-MASTER.md). |
| The manifest, plan, journal and certificate formats in Part C and D7 | Specified only. No compiler or runtime code reads or writes a C1 manifest or a C5 journal. A test builds the C7 example bytes. |
| Anything from edition 1.6 | Not implemented. The checker refuses the new syntax. |

So the format to write is not yet the format a tool can prove. Until the checker reads `wf v=1` for proofs, evidence comes only from a dense source, and a host contract pins the dense bytes.

`structural` prints `PASS` for some files that this specification refuses. It does not check types, ranges, host permissions or cost. It also misses an undefined constant, a `res` or `err` read where none exists, a normal edge into `report_fail`, a repeated error code and a nested collection method that rebinds `x`. Treat `PASS` as a grammar and graph check, never as acceptance.

The proof checker for dense Flow differs from this specification in these ways.

- A rejection prints a bare code such as `E_DIV_ZERO`, without the location line that B10 describes.
- It demands a proof for every operand, including one that `&&`, `||` or `?:` would skip at run time. [Proving a guarded operation](#proving-a-guarded-operation) shows what to write instead.
- It refuses any arithmetic that might overflow or divide by zero, even at a node whose handlers would catch the fault.
- The reported `space` is the host's `max_bytes` ceiling rather than a computed total.
- Evidence does not record which compiler revision produced it.

## Write this

This is a complete workflow. It divides two numbers and returns zero when the divisor is not positive.

```text
wf v=1 name=divide to=2s max_bytes=4096 root=main
graph main input=request result=quotient start=guard
node guard kind=choice uses=[in.divisor] sets=[]
  when cond=(in.divisor<=0) set=[] succeed=0
  else set=[] next=calculate
node calculate kind=succeed uses=[in.divisor,in.value] sets=[]
  succeed out=in.value/in.divisor
```

| Line | Meaning |
| --- | --- |
| `wf` | The workflow's name, its deadline, the most bytes any one value may hold, and the graph that runs first. |
| `graph` | A graph's name, the host types of its input and result, and its first node. |
| `node` | A node's name and kind, every path it reads (`uses`) and every slot it writes (`sets`). |
| Indented lines | What the node does, one clause per line, and where control goes next. |

The types `request` and `quotient` come from the host. Here `request` is a record with a `divisor` from −10 through 10 and a `value` from 0 through 100. Only the `else` arm reaches `calculate`, so the divisor there is at least 1.

Check the file from the repository root.

```sh
cargo run --locked -q -p velvet-compiler -- structural divide.vl
```

## Author rules

These rules are enough to write a file that fits the grammar. Part B defines each one in full.

1. **Layout.** One header, then constants, then graphs. Each graph is a `graph` line followed by its nodes. Each clause line starts with exactly two spaces. One space separates fields. No tabs, blank lines, trailing spaces or comments. End every line with LF, including the last.
2. **Field order.** Write every field, in the order shown in the table below. Nothing has a default and nothing may be left out.
3. **Names.** A name matches `[a-z][a-z0-9_]{0,63}`, does not end in two underscores and is not `true`, `false`, `null` or `unit`. Slots also cannot take a reserved root such as `in`, `v` or `res`.
4. **Sorting.** Sort the entries of `uses`, `sets`, `set`, `caps`, record literals and constants by ASCII. Keep arms, handlers, retries, branches and list items in the order you mean.
5. **Reading.** `in` is the graph's input. `v.name` is a slot written by an earlier node. `c.name` is a constant. `res` is a successful result and exists only on an `ok` line. `err.code`, `err.cause` and `err.class` exist only in a node that handlers lead to.
6. **`uses`.** List every `in` path the node reads, as written, and the bare slot name for every `v` read. Constants, `res`, `err` and the other roots are not listed. The list must be exact.
7. **`sets`.** List every slot that the node's `next` exits write. Each exit must write all of them. A slot is written once and never changed.
8. **Edges.** `next` names a node in the same graph. Graphs have no cycles. Repeat work with `loop` or `map`. Every node must be reachable, and every path must end in `succeed`, `fail` or `report_fail`.
9. **Meeting paths.** When two edges lead to the same node, both must arrive with the same slots. A handler edge arrives with the slots that existed before the failing node.
10. **Children.** `parallel`, `map` and `loop` run another graph. Each graph other than the root has exactly one caller. A child sees only the value passed to it, as its own `in`.
11. **Errors.** Every `task`, `http`, `parallel`, `map`, `loop` and `observe` node has one `ok` line and then one or more `err` lines. The last is `err on=[*]`. In edition 1.5 a handler leads only to a `fail` or `report_fail` node.
12. **Authority.** Types, services, permissions and limits come from the host. Nothing in the file grants them.

Replace capital letters with your own text. `E` is an expression, `N` a node, `G` a graph, `D` whole seconds such as `10s`, and `ROUTE` is one of the three exits in the last row.

| Kind | Clause lines, in order |
| --- | --- |
| `pass` | `pass ROUTE` |
| `choice` | one or more `when cond=(E) ROUTE`, then `else ROUTE` |
| `wait` | `wait dur=E next=N` or `wait until=E next=N` |
| `succeed` | `succeed out=E` |
| `fail` | `fail err=E cause=E` |
| `task` | `invoke mode=req act=NAME caps=[] to=D hb=none idem=none token=none args=E`, then retry lines, then outcomes |
| `http` | `http m=GET target=NAME path=E caps=[] secret=none to=D hb=none idem=none hdr={} qry={} body=null`, then retry lines, then outcomes |
| `parallel` | two or more `branch id=NAME graph=G arg=E`, then outcomes |
| `map` | `map mode=lane label=NAME max_items=100 conc=10 tol_cnt=0 tol_pct=0`, `items value=E`, `selector value=item`, `batcher none`, `processor graph=G`, `sink collect`, then outcomes |
| `loop` | `loop max=8 init=E graph=G until=(E) exhausted=fail`, then outcomes |
| `observe` | `observe kind=time`, `uuid` or `random`, then outcomes |
| `report_fail` | `report target=NAME caps=[] to=D value=E` |
| Retry lines | `retry none`, or one or more `retry on=[Timeout] max=2 int=1s bo=2 cap=4s jit=full`. Then at most one `ratelimit on=[429] wait=5s max_waits=2` |
| Outcomes | `ok ROUTE`, then one or more `err on=[*] class=NAME next=N` |
| `ROUTE` | `set=[slot=E] next=N`, `set=[] succeed=E` or `set=[] fail=E cause=E` |

## A longer example

Suppose a review contains a list of scores. Discard any score that failed review or fell below the minimum. Add the rest. Return `"ship"` when the sum reaches 80 and `"hold"` otherwise.

```text
wf v=1 name=review to=5s max_bytes=65536 root=main
graph main input=batch result=decision start=score
node score kind=pass uses=[in.limit:(int&>=0&<=100),in.rows] sets=[points:(int&>=0&<=10000)]
  pass set=[points=fold(in.rows.filter(x,x.ok&&x.score>=in.limit).map(x,x.score),0,a+x)] next=decide
node decide kind=choice uses=[points] sets=[label:("hold"|"ship")]
  when cond=(v.points>=80) set=[label="ship"] next=finish
  else set=[label="hold"] next=finish
node finish kind=succeed uses=[label] sets=[]
  succeed out=v.label
```

The host defines `batch` as a record containing a minimum score `limit` in 0..100 and up to 100 rows. Each row has a Boolean field `ok` and an integer `score` from 0 through 100. The result type `decision` allows just the two labels in the example.

Try the workflow with a minimum of 30 and these four rows.

| Row | ok | score | What happens |
| ---: | --- | ---: | --- |
| 0 | true | 35 | Keep 35 |
| 1 | false | 90 | Discard the row because it failed review |
| 2 | true | 25 | Discard the row because 25 is below 30 |
| 3 | true | 45 | Keep 45 |

The filter keeps rows 0 and 3. The `map` call produces `[35,45]`. The fold starts at zero and adds 45, then 35. It works from right to left. The `choice` node compares the resulting `v.points` with 80. Equality counts, so the result is `"ship"`. With no rows, the fold returns its seed and the result is `"hold"`.

```mermaid
flowchart LR
    A["4 reviews"] --> B["filter<br/>2 qualify"]
    B --> C["map<br/>35, 45"]
    C --> D["fold<br/>0 + 45 + 35"]
    D --> E{"At least 80?"}
    E -->|Yes| F["ship"]
    E -->|No| G["hold"]
    classDef keep fill:#143353,color:#fff,stroke:#143353
    classDef choice fill:#ffdf99,color:#132a44,stroke:#bd7714
    class F keep
    class E choice
```

The refinement `points:(int&>=0&<=10000)` makes a promise about **every** permitted input. The host admits at most 100 rows, each worth at most 100 points. Filtering cannot add a row. That gives a checker a way to prove the promise without trying every list. Change the upper bound to 9,999 and a batch of 100 approved rows worth 100 points each breaks the promise, so the checker must refuse it. Widening it to 10,001 changes the approved bytes. Even if the wider promise is true, the old approval no longer applies.

The collection methods use a closed subset of the [CEL expression model](https://github.com/cel-expr/cel-spec/blob/master/doc/langdef.md). Refinements follow [CUE's intersection rules](https://cuelang.org/docs/tour/basics/constraints/). The right fold follows [Dhall's list operations](https://docs.dhall-lang.org/references/Built-in-types.html). Velvet parses each form itself and needs none of those tools.

## Other formats

Flow is the only format for new workflows. The others exist for the reasons given here, and the rest of this document relies on this table for their status.

| Format | How to recognize it | Standing |
| --- | --- | --- |
| Dense Flow, [Part L](#part-l--legacy-dense-flow) | First line begins `flow `, nodes are one line each | Legacy edition 1.5 spelling of Flow. Existing files still check. It gets no edition 1.6 syntax. Write one only to produce proof evidence today. |
| Plan, [Part P](#part-p--plans) | First line begins `flow `, one `fn` line ends in `@plan` | Frozen. Existing files still check. No new operators. Not part of the one format. |
| Compact programs, [Part A](#part-a--compact-programs) | First line begins `wf name=`, with no `v=1` | Three fixed test profiles of the `velvet` command. They look like Flow and are not Flow. |
| YAML | `version: velvet-ballistics/v1`, described in [its own specification](../velvet-ballistics-MASTER.md) | Frozen. It is what runs today and is to be retired once Flow runs. |

Two expressions change meaning between YAML and Flow. YAML integer `/` truncates toward zero, so −7 divided by 3 gives −2. Flow gives −3, because its division is Euclidean. YAML `and` and `or` always evaluate both sides. Flow `&&` and `||` stop as soon as the result is known.

## How to read this specification

**Part B** defines Flow. B1–B3 describe files, graphs and bindings. B4–B5 cover values, constraints and expressions. B6–B8 explain control flow, concurrency and service calls. B9–B11 cover recovery, compiler checks and safety. B12 follows one job through a million-record Map. **Part E** adds the edition 1.6 rules to Part B.

**Part D** explains why the checker can reason about a whole collection by considering one arbitrary element. It also specifies the evidence format. **Part C** defines the information tools exchange. **Parts L, P and A** describe the formats in the table above. The appendices compare Velvet with the [Amazon States Language](https://states-language.net/spec.html) and the [Gleam language](https://tour.gleam.run/flow-control/case-expressions/).

Parts A–D, L and P are normative for their own formats. Part E is normative for an implementation that claims edition 1.6, and none does. Examples and comparisons illustrate the rules. An implementation must identify what it supports and reject everything else. The authored file extension is always `.vl`. Natural-language instructions, a model's verdict and an `unsafe_ack` flag confer no authority.

Several version numbers appear below. They count different things.

| Number | What it versions |
| --- | --- |
| Edition 1.5, edition 1.6 | The rules in this document. An author cares only about this one. |
| `v=1` in the header | The Flow source family. It is the same in both editions. |
| Flow grammar 1.2 | The revision of the B2 grammar that edition 1.5 uses. |
| `VL1.2`, `VLP1`, `VLJ1` and similar tags | Part C wire formats. |
| `vl-proof-1`, `vl-plan-1.5` | The JSON host contracts that today's checker reads for dense Flow and for plans. |

# Part B · Workflows

These chapters define edition 1.5 of Flow, the one format for writing a workflow. [Part E](#part-e--edition-16) adds edition 1.6. Read a node from top to bottom. Its header declares the values it reads and writes. Its body describes one operation. The last lines say where control goes next.

## B1. Program identity and admission

### A first workflow

A Flow program describes how a run moves through one or more graphs. Here the graph named `main` returns its input unchanged.

```text
wf v=1 name=echo to=5s max_bytes=64 root=main
graph main input=answer result=answer start=finish
node finish kind=succeed uses=[in] sets=[]
  succeed out=in
```

Suppose the host defines `answer` as a Boolean. An input of `true` gives `true`. The text `"true"` fails input validation. The host supplies the definition of `answer` and decides whether the program may run.

### What identifies a program

A Flow file uses the `.vl` suffix and begins with `wf v=1 `, including the space after `1`. The other formats that share the suffix are listed in [Other formats](#other-formats). Support for one of them says nothing about support for Flow.

The application selects one permitted entry point. A file name, a model's suggestion, a failed parse or an untrusted manifest cannot select a profile. The host supplies the trusted manifest separately from the source.

A deployment binds four things together.

1. The exact source bytes. In edition 1.6 these are the bytes without comment lines, as [E3](#e3-comments) defines.
2. A versioned manifest.
3. A checker version.
4. A target execution profile.

The manifest fixes the exact source identity, the root schema and the postconditions that admission must establish independently of the program's claims. It also fixes the action contracts, grant, disclosure policy, cost schedule and every finite limit. Each identifier must resolve to exactly one definition in its namespace. Reject missing, inconsistent or ambiguous entries.

A caller may narrow a grant. No caller may widen a host limit. Only the host decides whether owner approval suffices, how many bytes a review record occupies or what a zero result means. A file cannot grant itself those choices. For Part A, the host must check the pinned program identity or verified parameters before accepting any input. Running the sample command-line tool does not establish authority.

### When a program can run

Keep four decisions separate.

| Stage | Question |
| --- | --- |
| Syntax | Do the complete source bytes match B2? |
| Static validity | Are the names, graphs, types and other obligations valid? |
| Admission | Does this particular manifest authorize the program within its limits? |
| Execution | What happens when the admitted program runs on the validated input? |

No external effect may occur before admission. A schema match, a judge's verdict or a digest supplied in source never proves safety. Reject unknown features. A claim of full Flow support covers every production in B2. Partial support must identify the exact subset.

## B2. Source

### Read the source literally

Spaces matter. In the example above, the line beginning with `succeed out=` has two leading spaces. Changing the indentation changes whether the file parses.

Use UTF-8 without a byte order mark. Every line ends with LF, including the last line. No tabs, blank lines, comments, trailing spaces or raw control characters are allowed except the line terminators. Edition 1.6 allows [whole-line comments](#e3-comments). A quoted string may contain spaces. Its only escapes are the ones shown in the grammar for a quote, a backslash, a newline, a carriage return and a tab. Compare decoded strings as sequences of Unicode scalars, without normalization.

Numbers use ASCII decimal digits. Identifiers are case-sensitive ASCII. An identifier cannot end in two underscores or equal `true`, `false`, `null` or `unit`. The tokens in `ROOT` are reserved at the head of an expression. In a credential position, `none` means no credential. In a sink position, `collect` selects the local sink.

### Source limits

Check each limit before growing storage. The host may lower any ceiling.

| Measure | Maximum |
| --- | ---: |
| Source bytes | 1,048,576 |
| Bytes on one line, including LF | 16,384 |
| Nodes across all graphs | 4,096 |
| Graphs | 256 |
| Constants | 256 |
| Fields in one record | 64 |
| Entries in one bracketed header or assignment list | 64 |
| Branches or handlers on one node | 64 |
| Levels of graph ownership, counting the root | 16 |
| Operators on any path in an expression tree | 10 |
| Nested parentheses | 32 |
| Tokens in one expression | 4,096 |
| Bytes in one numeric token | 64 |

Count each call, field selection, operator and constructor toward expression height. Include the implicit lambdas in collection operations. Counts, seconds and integer control fields must fit `u32`. A `POS` token cannot be zero.

### Grammar

Read the Flow grammar from the start symbol `start`. Consume the whole file. A named token means its entire match. A quoted literal matches exactly, including spaces. No character is ignored. The Rust parser implements the syntax directly.

A leading `?` on a production affects only the shape of the parse tree. Outside literals, `//` introduces a comment in the grammar. Those are notes in the grammar and not part of Flow. A successful parse establishes syntax alone. [E1](#e1-grammar) lists the productions that edition 1.6 changes.

```text
// Flow grammar 1.2, used by edition 1.5. UTF-8, exact spaces, mandatory final LF. No ignored tokens.
start: header constant* graph+
header: "wf v=1 name=" ID " to=" duration " max_bytes=" POS " root=" ID LF
constant: "const " ID "=" expr LF
graph: "graph " ID " input=" ID " result=" ID " start=" ID LF node+
node: "node " ID " kind=" body
?body: "pass" io "  pass" update exit LF                                      -> pass_node
     | "choice" io when_arm+ "  else" update exit LF                            -> choice_node
     | "wait" io "  wait " timer " next=" ID LF                                -> wait_node
     | "succeed" io "  succeed out=" expr LF                                   -> succeed_node
     | "fail" io "  fail err=" expr " cause=" expr LF                          -> fail_node
     | "task" io invoke retry rate? outcomes                                   -> task_node
     | "http" io http retry rate? outcomes                                     -> http_node
     | "parallel" io branch branch+ outcomes                                   -> parallel_node
     | "map" io mapping outcomes                                               -> map_node
     | "loop" io repeat outcomes                                               -> loop_node
     | "observe" io observation outcomes                                       -> observe_node
     | "report_fail" io report                                                -> report_node
io: " uses=" contracts " sets=" contracts LF
contracts: "[" [contract ("," contract)*] "]"
contract: ID ("." ID)* [":(" constraint ")"]
constraint: "int" ("&" REL SIGNED)* | "str" ("&len" REL UINT)* | "bool" | LABEL ("|" LABEL)*
SIGNED: /0|-?[1-9][0-9]*/
REL: "==" | ">=" | "<=" | "<" | ">"
LABEL: /"[a-zA-Z0-9_.\/-]+"/
ids: "[" [ID ("," ID)*] "]"
update: " set=[" [binding ("," binding)*] "]"
binding: ID "=" expr
exit: " next=" ID -> jump
    | " succeed=" expr -> success
    | " fail=" expr " cause=" expr -> failure
when_arm: "  when cond=(" expr ")" update exit LF
timer: "dur=" expr | "until=" expr
invoke: "  invoke mode=" MODE " act=" ID " caps=" ids timing " idem=" key " token=" token " args=" expr LF
MODE: "req" | "sync" | "token"
timing: " to=" duration " hb=" ("none" | duration)
token: "none" | "ctx.task.token"
key: "none" | "logical"
http: "  http m=" METHOD " target=" ID " path=" expr " caps=" ids " secret=" ID timing " idem=" key " hdr=" expr " qry=" expr " body=" expr LF
METHOD: "GET" | "HEAD" | "OPTIONS" | "PUT" | "POST" | "PATCH" | "DELETE"
retry: "  retry none" LF | retrier+
retrier: "  retry on=" errors " max=" POS " int=" duration " bo=" POS " cap=" duration " jit=" JITTER LF
JITTER: "none" | "full"
rate: "  ratelimit on=" errors " wait=" duration " max_waits=" POS LF
errors: "[*]" | "[" CODE ("," CODE)* "]"
CODE: /[A-Z][A-Za-z0-9_]{0,63}|[1-5][0-9][0-9](\.\.[1-5][0-9][0-9])?/
outcomes: "  ok" update exit LF handler+
handler: "  err on=" errors " class=" ID " next=" ID LF
branch: "  branch id=" ID " graph=" ID " arg=" expr LF
mapping: "  map mode=" MAPMODE " label=" ID " max_items=" POS " conc=" POS " tol_cnt=" UINT " tol_pct=" UINT LF source selector batch processor sink
MAPMODE: "lane" | "child_run"
source: "  items value=" expr LF | "  source id=" ID " caps=" ids " to=" duration " args=" expr LF
selector: "  selector value=" expr LF
batch: "  batcher none" LF | "  batcher max_items=" POS " max_bytes=" POS " input=" expr LF
processor: "  processor graph=" ID LF
sink: "  sink collect" LF | "  sink id=" ID " caps=" ids " to=" duration LF
repeat: "  loop max=" POS " init=" expr " graph=" ID " until=(" expr ") exhausted=" EXHAUST LF
EXHAUST: "fail" | "return"
observation: "  observe kind=" OBS LF
OBS: "time" | "uuid" | "random"
report: "  report target=" ID " caps=" ids " to=" duration " value=" expr LF
duration: POS "s"
?expr: or_expr ["?" expr ":" expr]
?or_expr: and_expr ("||" and_expr)*
?and_expr: cmp ("&&" cmp)*
?cmp: sum [CMP sum]
CMP: "==" | "!=" | "<=" | ">=" | "<" | ">"
?sum: product (ADD product)*
ADD: "+" | "-"
?product: unary (MUL unary)*
MUL: "*" | "/" | "%"
?unary: "!" unary | "-" unary | postfix
?postfix: atom receiver*
receiver: MACRO "x," expr ")" | SIZE
MACRO.3: ".filter(" | ".map(" | ".all(" | ".exists(" | ".exists_one("
SIZE.3: ".size()"
?atom: literal | ref | call | record | list | "(" expr ")"
literal: UINT | FLOAT | STR | "true" | "false" | "null" | "unit"
ref: ROOT ("." ID)*
ROOT.2: /(?:in|v|c|res|err|ctx|item|index|carry|x|a)(?![a-z0-9_])/
call: ID "(" [expr ("," expr)*] ")"
record: "{" [field ("," field)*] "}"
field: ID "=" expr
list: "[" [expr ("," expr)*] "]"
ID: /[a-z][a-z0-9_]{0,63}/
STR: /"([^"\\\x00-\x1f\x7f]|\\["\\nrt])*"/
FLOAT.2: /(?:0|[1-9][0-9]*)\.[0-9]+/
UINT: /0|[1-9][0-9]*/
POS: /[1-9][0-9]*/
LF: "\n"
```

### Which orders matter

Use the field order in the grammar. Sort entries in `uses`, `sets` and `caps`, binding keys, constant declarations and record keys by strictly increasing ASCII bytes. No duplicates are allowed. Reject an entire record at any boundary if a field occurs twice, a key is unknown, a required field is absent or a field belongs to another phase.

Keep branches, choice arms, handlers, retry rules, list items and arguments in their written order. Graph and node declaration order determines diagnostic numbering.

Two formulas can have the same meaning and different source bytes. Program identity uses the exact versioned bytes. A generator may restrict its choices to grammar alternatives and fill in fixed fields. Always parse, type-check and verify the final bytes again.

## B3. Nested DAG and snapshots

### Following an edge

Each graph has a start node. Every `next`, wait target and error handler points to a node in that same graph. Node names are unique within the graph. Include every choice arm when drawing these edges.

The resulting control graph must be a directed acyclic graph, or DAG. Reject missing targets, cycles of any length including self-edges, and nodes unreachable from the declared start when considering all edges. Every path must reach a terminal outcome.

If two choice arms lead to the same node, the node starts when the selected arm reaches it. Each visit to a non-start node follows exactly one incoming transition. There is no implicit wait for the other arm.

### Who owns a graph

The graphs form a tree with one root. Every other graph must be reachable from that root and referenced exactly once by a branch, processor or loop. Reject naming collisions, jumps between graphs, shared ownership and recursion.

| Construct | How it invokes children |
| --- | --- |
| `parallel` | The only construct that forks distinct branch programs |
| `map` | Repeats one processor program for independent units |
| `loop` | Keeps at most one body active per loop invocation |

Repetition creates a fresh instance of a checked graph. It never adds a backward edge.

### Reading and writing slots

Each invocation starts with no variable slots. Input, constants and context facts are immutable. A child sees only its explicit, evaluated argument as `in`. It cannot read parent slots directly. A returned result is the only data edge back to the parent.

For every read, draw a data edge from each definition that could supply its value. Within a graph, these edges must point forward in a valid topological ordering of the control graph.

At an ordinary merge, every incoming edge must offer exactly the same visible slot names, and each slot must have the same kind and shape on every edge. Ranges, lengths and labels may differ. After the merge a slot may hold any value that some incoming edge allows. The selected predecessor supplies the values. A missing slot never becomes `null`, and arrival order never picks a writer. One internal phi per slot may represent this selection.

A node reads a snapshot of its environment at entry. The success clause also sees `res`. Evaluate the bindings in written order, then the exit expression, all against that same snapshot. Publish the changes together only if everything succeeds.

For example, `set=[n=in.count,total=v.n+1]` cannot read the new `n`. If `n` already existed, the write would itself be invalid. Each binding introduces a fresh name. Rebinding, mutation and shadowing are forbidden.

### Declaring reads and writes

The `uses` list must exactly match the reads in all clauses, including lazy arms. Collect the following entries, keeping one copy of each distinct path.

| Expression read | Entry in `uses` |
| --- | --- |
| `in` | `in` |
| `in.user.name` | `in.user.name` |
| `v.user.name` | `user` |
| `c.limit`, `res` or any other root besides `in` and `v` | No entry |

Take the longest input path for each occurrence. If a node reads both `in` and `in.user.name`, it needs both entries. If it reads only `in.user.name`, the unique unannotated list is `uses=[in.user.name]`. Reject missing and surplus entries. No slot may have a root token as its name.

The `sets` list accepts only bare slot names. Only a `next` exit may carry nonempty assignments. Every successful `next` alternative must write exactly the declared slots, with types that merge under the rule above. A failure writes nothing and has an empty assignment list wherever the syntax includes one. A terminal success requires `sets=[]` for the entire node. Nodes without binding syntax and nodes without a successful exit also require `sets=[]`.

An entry in either list may end in `:(...)` to refine its existing type. Sort and compare entries by path alone. The annotation carries the contract directly. There is no separate schema, precondition or postcondition statement. Leaving off an annotation preserves every host constraint.

Only Part A omits fixed host inputs from `uses`. A `child_run` Map with `uses=[]` needs a separately authorized source and cannot read the parent. To give it parent data, the host must bind a dedicated snapshot before entry into the isolated graph.

### Crossing a graph boundary

Each graph names host-defined input and result types. Validate the root input before starting, a child input before dispatch and each successful return against its result schema. Every successful exit must be assignable to the declared type, including capacity and labels.

A handler edge leads only to a `fail` or `report_fail` node, so a handled failure still ends the graph in failure. Only a handler edge may enter `report_fail`. A node that reads `err` accepts only handler edges. Edition 1.6 also lets a handler lead to a `pass` or `succeed` node that supplies a [typed fallback](#e6-typed-fallbacks).

## B4. Values and constraints

### Types and sizes

The manifest describes values using a finite set of types. Each type identifier must expand to a finite tree with depth at most 16. Reject cycles, unbounded strings or collections, open records, duplicate members and unresolved parameters. A schema fixes the order of fields, variant arms and tuple positions.

| Type | Values | Logical bytes |
| --- | --- | --- |
| `Unit`, `Null`, `Bool` | Unit value, null value or a Boolean, respectively | 1 |
| `Int` | Signed 64-bit integers in an inclusive interval | 8 |
| `Float64` | Finite binary64 numbers | 8 |
| `Instant` | UTC seconds in an interval | 8 |
| `Text`, `Bytes` | UTF-8 text or binary data with a byte cap | 4 plus content bytes |
| `Record`, `Tuple` | Named fields or fixed positions | Sum of member sizes in schema order |
| `List` | One element type and an inclusive length interval | 4 plus the sum of element sizes |
| `Option(T)`, `Result(T,E)`, `Variant` | Optional value, success or error, or a closed set of named payloads | 2 plus the selected payload size, with no payload for `None` |

For upper bounds, take maximum lengths and the largest allowed alternative. Charge physical storage separately. Bound arenas independently and include allocator overhead, queue nodes, logs, stacks and external buffers.

Validate the entire input, even fields that no expression reads. Never convert implicitly, wrap a scalar, flatten a collection or interpret a missing field as `null`. An adapter boundary may use an ordered, bounded dictionary with text keys. Before evaluation the host must project it to sorted key/value records.

### Narrowing a domain

Read a constraint as a set of permitted typed values. A smaller set is a stronger constraint. **Top** contains every value of a kind. **Bottom** contains none. A **meet** takes the intersection. A **join** takes the union.

Suppose a host allows numbers from 1 through 60. A declaration of `int&>=5&<=15` fits. A declaration of `int&>=5&<=90` fails even though it shares many values with the host range. A request must fit entirely inside the grant. Never silently clip it.

For a path `p`, combine every applicable constraint.

```text
D(p) = host(p) ∩ builtins(p) ∩ deployment(p) ∩ declaration(p)
```

An omitted optional declaration adds no restriction. Meet is commutative, associative and idempotent. Changing layer order cannot change admission. Repeating a restriction never grants another permission. Track each origin and field path separately from its meaning. Follow B10 for diagnostic order. A repeated key within one record remains a syntax or shape error, even if the values agree.

| Kind | Intersection rule |
| --- | --- |
| Intervals | Intersect endpoints exactly. A convex hull may approximate a join only for estimating cost. |
| Records | Require identical key sets and intersect field by field. |
| Variants | Keep common tags, intersect their payloads and drop impossible arms. |
| Lists | Intersect length and element constraints. When the element type is bottom, only an empty list can survive, and only if length zero is allowed. |
| Incompatible kinds | Return bottom. |

An untagged use must resolve to exactly one concrete schema. No alternative wins by default. A required field with an empty domain invalidates its record. An optional host field with an empty domain must be absent. C1 represents optional fields as `Option` slots before meet. A missing required field fails even if its domain contains only one possible value. Omission, `null` and an unconstrained value are distinct.

A schema may remain abstract during checking. At an execution boundary every value must be concrete, recursively closed and validated against its domain. Conditional policies may use only immutable facts or proved cases. Validate every reachable case under its guard. Refuse admission if any case remains unresolved.

### Inline annotations

```text
uses=[in.pr:(int&>0&<=10000000)] sets=[label:("size/L"|"size/S")]
```

Here `in.pr` must be positive and at most ten million. The result slot `label` may contain either literal spelling. Neither a prefix match nor a third label is allowed.

An annotation may occupy at most 4,096 ASCII bytes inside its outer parentheses. Check byte and term limits before normalization.

| Form | Rule |
| --- | --- |
| `int` | At most 16 conjuncts with `i64` bounds |
| `str` | At most 16 length conjuncts. Count UTF-8 bytes, with bounds from 0 through 2³²−1 |
| `bool` | Boolean values only |
| Label union | 1–64 distinct, sorted, nonempty literal strings. Each uses the B2 label alphabet and at most 1,024 bytes |

Strict bounds with no solution give bottom. Reordering or repeating conjuncts preserves the denoted set. There are no regular expressions, defaults, expansions or open tails. Constraints have no effects, references, loops or imports. This finite fragment of the [CUE constraint model](https://cuelang.org/docs/concept/the-logic-of-cue/) terminates by construction. The claim covers only this fragment.

An input refinement in `uses` requires a host-approved entry condition enforced before any effect. For an intermediate read, prove that every incoming path satisfies the refinement. For `sets`, prove that every produced value belongs to both the host schema and the declared refinement. A producer ranging from 1 through 7 cannot promise 1 through 5 just because one sample is 3. An agent's assertion cannot discharge a missing proof.

### Built-in policies

Apply all relevant host policies by meet. No field overrides a policy.

| Policy | Required conditions |
| --- | --- |
| `StrictHttp` | Host-fixed HTTPS origin, timeout of 1–60 seconds, heartbeat absent or at least 1 second and strictly shorter than the timeout. Resolved header names contain 1–64 ASCII letters, digits or hyphens. Reject case-insensitive duplicates and apply the B8 deny list before adding credentials. |
| `StrictMutatingHttp` | Count both retries and rate-limit waits when testing for repetition. |
| `StrictMap` | `max_items` at most 1,000,000 and `conc` at most 10,000, subject to B7. |
| `StrictChildMap` | Also require isolation, a label and both tolerance fields. |

A ceiling grants no quota. The agent cannot supply the derived scheme, deduplication promise, mutation class or amount of captured state.

### Confidentiality

Confidentiality has its own order, `Public < Derived < Secret`. Combine values by taking the highest secrecy level and the union of independent `Time` and `Random` provenance flags. Include selectors, control dependencies, loop counts, errors, sizes and the program-counter label. Even a public constant chosen by a nonpublic branch remains nonpublic.

Redaction, hashing and comparison never lower a label. No source-level downgrade exists. A `Derived` or `Secret` expression result must never reach a public outcome, exception, variable-length external write, action argument, header, query, dispatch selector, resource bound or observable control decision.

Secret material never enters the expression machine. A credential reference is an opaque manifest binding that only the trusted adapter resolves. C6 further restricts portable workflows to recursively public data at its listed boundaries. There is no hardware constant-time guarantee.

## B5. Pure expressions

### What an expression can do

An expression takes a typed, immutable environment and a finite budget. It yields a typed value or a fault. Only accounting may change during evaluation. For example, `append([1,2],3)` produces a fresh list `[1,2,3]` and leaves the original list intact.

Expressions have no access to host functions, input or output operations, mutable cells, handles, credentials, unrestricted imports, the clock or entropy. They cannot evaluate code from text, recurse or let function values escape. Even a statically false branch must reject unknown functions and forbidden effects. Type checking cannot perform actions, make observations or access the journal.

The intrinsic catalog is closed. Every intrinsic must be deterministic and reviewed. Velvet binds the collection methods and typed folds below at compile time. No expression may select a different evaluator.

### Names in scope

Scope is lexical. A reserved root cannot shadow a live binding. A nested collection operation that needs the same root as an enclosing operation is invalid.

| Name | Meaning and scope |
| --- | --- |
| `in` | Current graph input |
| `v.name` | A slot visible at node entry |
| `c.name` | An earlier constant. A constant is a typed, pure, closed expression whose only reads are earlier constants. |
| `res` | Successful result, available only in `ok` |
| `err` | Error, available only at an error destination |
| `item`, `index` | Current item and position, only in a Map selector |
| `carry` | Current loop value, only in the loop test |
| `x` | Current collection element or payload of the selected matching arm. Edition 1.6 adds [named items](#e5-named-collection-items). |
| `a` | Immutable accumulator in a three-argument fold |
| `ctx.run.id`, `ctx.step.name` | Bounded host text |
| `ctx.step.retry_count` | Ordinary retry count at entry. Arguments are evaluated once per invocation, so the original call sees zero. |
| `ctx.task.token` | Permitted only in the dedicated token field |

Bare `v`, `c` and `ctx` are invalid. Additional context fields require a later language version. Typed input may contain recorded metadata. It cannot stand in for a privileged capability.

### Evaluation order

From strongest to weakest, precedence is field selection and calls, unary operators, products, sums, one comparison, logical AND, logical OR and finally the conditional. Binary operators associate to the left. Unary operators bind to the right. Parentheses never change types.

Evaluate operands, arguments and collection members from left to right. The first fault wins. Boolean `&&` and `||` short-circuit. They evaluate the left side first and skip the right side when the left side decides the result. In `p?t:f`, `ifelse`, matchers and `or_default`, evaluate only the selected alternative. A skipped operand cannot fault at run time. It must still type-check, and its cost is still reserved. Reserve the discriminator plus the most expensive possible arm. At execution charge the discriminator and only the arm evaluated. An empty collection or a constructor missing type arguments needs an unambiguous expected type.

### Proving a guarded operation

What runs and what has to be proved are separate questions. A checker may use the guard of a conditional or a short circuit as a premise for the operand it protects, as D2 describes. The current proof checker does not. It narrows a range only on the edges of a `choice` node, and it demands a proof for every operand even where the operand would be skipped.

| Source, with `in.divisor` in −10..10 | At run time | In the current proof checker |
| --- | --- | --- |
| `in.divisor<=0?0:in.value/in.divisor` | Never divides by zero | Refused with `E_DIV_ZERO` |
| `in.divisor>0&&in.value/in.divisor>1` | Never divides by zero | Refused with `E_DIV_ZERO` |
| A `choice` node that tests `in.divisor<=0`, with the division on the `else` edge | Never divides by zero | Accepted |

So guard with a `choice` node and put the operation on the edge or node it leads to. The checker learns from comparisons between one `in` or `v` integer path and one integer literal, alone or combined with `!`, `&&` and `||`. A true `||`, a false `&&` and a comparison between two paths leave the range as it was. A test for `!=` helps only when the literal is the lowest or highest value in the range, so `in.divisor!=0` does not protect a divisor in −10..10. Every later arm and the `else` arm also know that the earlier guards were false.

### Arithmetic and comparisons

An unsigned integer token denotes an `Int` magnitude. To write the minimum signed integer, use `-9223372036854775808`. The unary minus must touch the digits. Reject `-(9223372036854775808)` because the intervening parenthesis leaves an out-of-range magnitude. Reject all other out-of-range literals.

Integer addition, subtraction, multiplication and negation trap on overflow. To trap is to raise an evaluation fault. Integer `/` and `%` are **Euclidean**. The remainder is never negative, whatever the signs. For a nonzero divisor `b`, they satisfy

```text
q = a/b
r = a%b
a = bq + r
0 ≤ r < abs(b)
```

Compute in mathematical integers and check only the requested result. This is neither truncation nor flooring.

| `a` | `b` | `a/b` | `a%b` |
| ---: | ---: | ---: | ---: |
| 7 | 3 | 2 | 1 |
| −7 | 3 | −3 | 2 |
| 7 | −3 | −2 | 1 |
| −7 | −3 | 3 | 2 |

Dividing the minimum integer by `-1` overflows. Its remainder by `-1` is zero. A zero divisor traps.

Round decimal floats to nearest binary64 with ties to even. Round each addition, subtraction, multiplication and division separately. Normalize negative zero to positive zero. Forbid NaN, infinity, a zero divisor, fused evaluation and floating-point remainder. Numeric operators cannot mix types.

Order comparisons require scalars of the same type. `false` precedes `true`. Text follows Unicode scalar order. Equality compares like-typed closed data recursively. Guards and short-circuit operators require `Bool`.

### Intrinsics

The argument names below describe roles and have no special spelling in source. Each operation requires finite bounds on inputs, intermediate storage, work and output. A fault that is certain in a statically reachable operation prevents admission. A fault that is only possible must have a typed fault edge under D3. At run time it becomes the ordinary error `QueryEval` and publishes no partial state. An operation that exceeds a declared data size raises `DataLimit` instead. The current proof checker is stricter and refuses an arithmetic fault that is merely possible.

| Form | Result and requirements |
| --- | --- |
| `ifelse(p,t,f)` | Select exactly one arm using Boolean `p`. Both arms have the same type. |
| `len(xs)`, `get(xs,i)` | Count items. Fetch a zero-based list element as an `Option`, returning `None` outside the list. |
| `append(xs,e)`, `contains(xs,e)` | Return a fresh list with one extra item, or test structural membership. |
| `some(e)`, `none()` | Construct a typed `Option`. |
| `is_some(o)`, `or_default(o,d)` | Test presence, or unwrap the value and evaluate `d` only when absent. |
| `match_option(o,n,s)` | Evaluate `n` for `None` or `s` for `Some` with payload `x`. |
| `ok(e)`, `error(e)` | Construct a typed `Result`. |
| `match_result(r,s,f)` | Evaluate `s` for `Ok` or `f` for `Err`, binding the payload to `x`. Arms agree in type. |
| `map(xs,b)`, `filter(xs,p)` | Bind `x` per item. Transform or retain items in source order. The predicate returns `Bool`. |
| `fold(xs,z,b)` | Bind `x` and `a`. Return the type of the seed `z`. |
| `range(lo,hi,delta)` | Generate integers starting at `lo`, stopping before `hi` in the direction of nonzero `delta`. A step pointing away gives an empty list. |
| `partition(xs,k)`, `unique(xs)` | Split in order into chunks of positive size `k` with a possibly shorter last chunk, or keep each first occurrence by structural equality. |
| `decimal(i)` | Shortest signed base-ten `Int` spelling with no padding or leading plus. Zero is `0`. |
| `merge(l,r)` | Shallow record union. On a same-typed collision, take the right value. |
| `concat(l,r)`, `split(s,d)` | Join two texts, or split on each scalar in delimiter text `d` and retain empty fields. |
| `bytes_len(b)`, `encode64(b)` | Count UTF-8 or binary bytes, or turn `Bytes` into standard padded Base64. |
| `decode64(s)` | Return `Result(Bytes,Text)`. Noncanonical input gives the error `"InvalidBase64"`. |
| `glob(s,p)` | Match the entire text using bounded dynamic programming. Star matches zero or more scalars. Backslash escapes only star or backslash. |
| `tuple(e,...)`, `at(t,i)` | Construct a tuple from a nonempty argument list, or select a position using a statically in-range literal. |
| `variant(k,e)`, `tag(t)`, `payload(t,k)` | Construct a host-declared variant with a literal text tag, read its tag text, or return an `Option` of the named tag's payload. |

### Collection methods and conditionals

A collection method follows the value it operates on. For instance, `in.rows.filter(x,x.ok).map(x,x.score)` first selects approved records, then projects their scores. The second `x` denotes a row in the filtered list. The first binding is already out of scope.

The receiver is evaluated once. With the exception of `.size()`, which has no body, each method binds the identifier `x` in its body. They cannot shadow a live `x`. Evaluate the list from left to right, stopping at the first fault or the specified decision. Check all bodies for type, scope, potential effects and worst-case work before execution. A predicate must return Bool.

| Form | Result | Empty list |
| --- | --- | --- |
| `xs.filter(x,p)` | The elements satisfying p in their original order | Empty list |
| `xs.map(x,e)` | The value of e for each element, in order | Empty list |
| `xs.all(x,p)` | False at the first false predicate, otherwise true | true |
| `xs.exists(x,p)` | True at the first match, otherwise false | false |
| `xs.exists_one(x,p)` | True for exactly one match. Stop with false at a second match | false |
| `xs.size()` | Number of list elements as Int | 0 |

In this table `xs` stands for any list expression. The compiler normalizes the first two methods to `filter(xs,p)` and `map(xs,e)`, and the last to `len(xs)`. The three quantifiers are intrinsic receiver operations. They charge one operator, one visit per inspected element and each predicate evaluation, using C2. They have no bare function spelling. A method call contributes one operator to the expression height, plus the implicit binder on its body. A field named `map` is still an ordinary field in `in.map`. Only the literal `.map(` starts the method.

The conditional `p?t:f` means `ifelse(p,t,f)`. It associates to the right. Both alternatives must have compatible types, but only one is evaluated. For example, `in.rows.all(x,x.ok)&&in.rows.exists(x,x.score>=in.limit)?100:0` awards 100 points only if all reviews passed and at least one reached the limit. An empty list earns zero.

Velvet fixes the binder name, requires statically bounded lists, has no dynamic host methods and uses B5's short-circuit and integer rules. It accepts this closed subset of CEL syntax. Values do not become executable expressions, and text cannot name a function to call.

### Folding from the right

Try `fold([1,2,3],0,x-a)`. The final element is visited first. The result is `1-(2-(3-0))`, which is `2`.

The defining equations use `h::t` for a list with head `h` and tail `t`.

```text
fold([],z,b)   = z
fold(h::t,z,b) = b[x=h,a=fold(t,z,b)]
```

Evaluate the list and seed once. Traverse from last to first without recursion, evaluating the body once per element. Prove that the seed establishes and every step preserves an accumulator invariant covering byte size and numeric range. The invariant may depend on the number of elements already processed.

A conformance test must check `fold([1,2],0,x-a)`. The result is `-1`. A left fold using accumulator minus element would give `-3`. Use serial order by default. Parallel reassociation requires a separate proof that values, faults, order and accounting are preserved.

## B6. Outcomes, state machine and time

### A run and its frames

A run carries the pinned deployment and input, next logical sequence number, remaining budgets, immutable observations, journal and a finite set of graph frames. Each frame holds an invocation path, graph, current node, immutable input and environment, phase, attempt counters, pending obligations and an optional typed error.

After admission, enter the root start once. A running workflow may suspend. A durable resume continues the same run. The run ends in exactly one state, `succeeded`, `failed`, `cancelled` or `faulted`. Terminal states are absorbing. Reject a second terminal record or any attempt to execute a node after termination.

Each logical transition checks authorization and remaining budgets, computes the change from a snapshot and commits the event and successor together or neither. Use B9's intent protocol for external work. Internal steps may be batched only if observable behavior, total charges, cancellation points and replay remain identical. Children with distinct state cannot race to write it.

Given identical source, manifest, input and ordered observations, outcomes, logical charges and dispatch identities must match. Actual elapsed time and external completion order are observations. Source alone cannot determine them.

### Node behavior

| Kind | Rule |
| --- | --- |
| `pass` | Evaluate the update and exit once without effects. |
| `choice` | Test Boolean guards in written order. Take the first true arm, otherwise `else`. A fault never counts as false. |
| `wait` | Use a nonnegative `Int` duration in seconds for `dur` or an `Instant` target for `until`. Suspend until the observed deadline. A past target resumes immediately and still costs a transition. Never resume early. |
| `succeed` | Evaluate and type-check the output. Close only this invocation. |
| `fail` | Evaluate the `Text` code, then the `Text` cause. Emit a declared failure. The parent receives a child error at the graph boundary. |
| `task`, `http` | Follow B8. Only a validated success supplies `res`. |
| `parallel` | Evaluate arguments in branch order on one snapshot. Then run one graph per branch. All return the same type. Produce a `List` in declaration order. B7 defines failure handling. |
| `map` | Follow B7 in stage order even when work overlaps. |
| `loop` | Use the counted rule below. |
| `observe` | Request one authorized, recorded fact. `time` yields an `Instant`, `uuid` a lowercase hyphenated version-4 UUID string and `random` a uniform `Int` from 0 through 2⁶³−1. Each needs host permission even without a named adapter. |
| `ask`, `event` | Edition 1.6 only. Suspend until a person [answers](#e7-approval) or an outside [event](#e8-event-waits) arrives. |
| `report_fail` | Enter only from a handler. Send one bounded report through the named reviewed adapter. Keep the original error for ordinary report outcomes. Hard faults take precedence. Record delivery status separately. Reporting cannot recurse. |

A `next` exit transfers to a local node with the original graph input and updated variables. A `succeed` exit returns a terminal success. A `fail` exit follows the failure rule. Neither terminal arm may update slots.

### Clocks and deadlines

Use checked integer seconds for temporal fields. An external `Instant` must be a valid Gregorian UTC date and time in years 0001–9999, written `YYYY-MM-DDTHH:MM:SSZ`. Reject leap seconds and invalid calendar values.

The host supplies monotone scheduling durations and recorded UTC snapshots. Expressions cannot read the clock. Convert an absolute wait once to `max(0,target−observed UTC)` and persist the target. A restart grants no extra time.

The root deadline starts at accepted start. Cap each local deadline by the earliest applicable ancestor deadline. Time windows exclude their end. If an attempt expires at second 10, a result observed at second 10 loses to expiry. The root deadline ends the run. Neither a successor nor a retry can extend it.

### Simultaneous events

At an identical observed instant within a C5 sealed cut, process pending events in this priority order.

1. Hard fault.
2. Authenticated cancellation.
3. Root deadline.
4. Attempt timeout.
5. Heartbeat expiry.
6. Timer wake.
7. Normal delivery.

Break remaining ties by increasing durable arrival ordinal. Assign each external arrival a unique ordinal at serialized ingestion.

Within each sealed cut, a clock tick expands all due timers atomically. Sort by `(due time, priority, invocation path, node declaration index, generation)` and assign consecutive ordinals in that order. Compare invocation paths lexicographically by numeric declaration indices and zero-based iteration positions. A shorter prefix comes first.

Journal the ordered expansion before delivery. Replay it without consulting the scheduler. Record clocks, cancellations and dispatch failures before their consequences.

### Counted loops

A loop tests its condition **after** the body. With `max=1` the body still gets one invocation, even if the starting value would already pass the test.

The carry has a declared type `A`. Evaluate `init` once. Its type may be a subtype of `A`. Both the body input and result must have type `A`. The `until` expression is a pure Boolean test of `carry` at type `A`.

1. Set `remaining` to `max`, a positive `u32` within the host ceiling.
2. Durably spend one unit of `remaining` before invoking the body. Give the child a fresh frame and the current carry. Retries inside the body never reset the counter.
3. Route a body failure to the loop error path. On success, replace the carry with the body's result and evaluate `until`.
4. If the test is true, succeed with the new carry, even on the last iteration. If false and `remaining` is positive, repeat from step 2.
5. Otherwise `exhausted=fail` yields `LoopLimit`. The alternative `exhausted=return` yields the final carry only with explicit manifest permission.

Exhaustion proves no business predicate. The host enforces the graph postcondition on both paths. Part A's compact review uses a specialized first-hit rule without general recursive calls.

## B7. Map, Parallel and join

Use `map` to run the same processor over a finite collection. Use `parallel` to run different branch graphs on the same entry snapshot. Both preserve a defined result order even when workers finish out of order.

### From items to units

An **item** is one element of the source. A **unit** is the input to one processor invocation. A batch of five items produces one unit and one result. Keep both counts because failure thresholds use the original item count.

1. **Read.** Supply a typed `List` through `items` or use a source adapter. Under one declared deadline, the adapter must provide an immutable snapshot ID, the exact item count `N` and an ordered cursor bounded by its schema. Require `0 ≤ N ≤ max_items`. Failure to pin a snapshot or a count mismatch raises `ReaderFail`. Number items from zero. An empty source launches no processors. In that case `collect` returns `[]` and an external writer finalizes one empty stream.
2. **Select.** Evaluate the selector exactly once for each item in source order. It sees `item`, `index` and the frozen entry view. A selector fault belongs to the Map. A `child_run` Map requires `uses=[]`, a label unique within the workflow containing 1–40 identifier characters, isolated child identities and no parent slot reads. A local `lane` also receives only its argument.
3. **Batch.** With `batcher none`, pass each selected value directly to its processor. Otherwise evaluate the shared batch input once and build records of the form `{input=...,items=[...]}`. Require positive batch limits. Append each item to the current batch while both the count and logical byte limits allow it. Include shared input and list overhead in the byte count. If adding an item would exceed either limit, flush the nonempty batch and try the item once in an empty batch. An item that cannot fit alone raises `DataLimit`. Never split an item, pad a batch or emit an empty trailing batch. Record the number of original items in each unit.
4. **Dispatch.** Launch in ascending source ordinal order. Across all windows of this Map, keep at most `conc` processor invocations unresolved at once. Require `1 ≤ conc ≤ max_items` and apply the B4 ceilings. A processor can contain its own bounded control flow. Global and tenant reservations still apply. A nested Map must fit within its ancestors' reservations.
5. **Resolve.** Commit units in source order. If `tol_cnt` and `tol_pct` are both zero, return successful processor values directly. Otherwise the element type is `Result(Output,PublicError)` even when every invocation succeeds. A final declared processor failure adds the entire unit's original item count to `F` exactly once, even for a partial failure. Exclude failed attempts, cancellations and faults in reading, selection, batching, writing, authorization or the engine.
6. **Test the prefix.** After each ordered commit, apply both thresholds below. Stop on the first violating prefix.
7. **Publish.** A `collect` sink must materialize the ordered list within budget. An external sink must use a manifest adapter with private staging, stable per-unit keys, bounded acknowledgements and atomic final publication. Stage in source order, finalize once and return the declared receipt as `res`. Raise `WriterFail` only after confirming under C4 that publication cannot occur. Then discard staging or keep it unreachable until bounded cleanup. Reject a sink that lacks these guarantees. Completed independent external actions remain in effect.

### When the first item is slow

Imagine three jobs and a window with two places. Job 1 finishes before job 0. Its result must wait, and that result still occupies its place. Starting job 2 now would need a third place.

```text
                 slot A       slot B        committed output
launch 0 and 1   running 0    running 1     []
1 finishes       running 0    ready   1     []
0 finishes       ready   0    ready   1     []
retire 0 and 1   free         free          [result 0, result 1]
launch 2         running 2    free          [result 0, result 1]
```

Launching 1 and 2 first would fill the window while 0 still needed a place to start. Ascending launch order rules out that deadlock. D5 explains the invariant that keeps the window bounded.

### Failure thresholds

Require `0 ≤ tol_cnt ≤ max_items` and `0 ≤ tol_pct ≤ 100`. Use checked, widened integer arithmetic for this test. The denominator is the full source size `N`, even early in the run.

```text
exceeded = F > tol_cnt  or  100 × F > tol_pct × N
```

Equality passes. Setting either limit to zero permits no failed items. When the test first becomes true, emit `ExceedTol`, stop dispatch, fence outstanding work and withhold a successful aggregate.

For example, take 20 items with `tol_cnt=2` and `tol_pct=10`. If a two-item batch fails, `F=2` and both comparisons are equalities. The Map may continue. A third failed item gives `3 > 2` and `300 > 200`. Either comparison alone would stop the Map.

### Which Parallel error wins?

Assign ordinals in branch declaration order. The lowest ordinal with a declared failure supplies the primary error. If branch `j` fails, stop launching branches above `j` and cancel higher active branches. Wait for every lower ordinal to settle before choosing the primary error. Cancellation or the run deadline can still end the run first.

Suppose branches 0, 1 and 2 are active when branch 1 fails. Cancel branch 2. If branch 0 then fails, report branch 0's failure. If it succeeds, report branch 1's failure.

A child that has exhausted its capacity cannot hold a worker while waiting for an ancestor. Reserve enough capacity for progress or reject admission.

### Backpressure

Before dispatch, reserve completion space, a position in the ordered result buffer, maximum result bytes, cancellation metadata and control capacity for that unit. Maintain this invariant throughout execution.

```text
outstanding + completed_but_uncommitted ≤ reorder_capacity
```

A completion that is waiting for an earlier unit still occupies its position. Release it only on ordered commit or fenced disposal. When the buffer fills, pause new reads and dispatch. Continue draining admitted completions and cancellations. Give a stalled writer its own deadline.

Reserve separate control capacity for an error, cancellation and terminal commit even when data queues are full. Bound queued work, executing work, unresolved work and committed history separately.

## B8. Effects, retries and errors

### What a workflow may call

The manifest fixes each action's adapter identity, argument and result schemas, exact capabilities, allowed modes, public errors, time and resource limits, credential binding, effect class and deduplication contract. The declared `caps` must equal the adapter's requirements and fit within the authenticated grant.

Workflow code cannot mint capabilities or return them as data. A child needs an explicit manifest grant. Check current authority at dispatch, at every resume and on completion. Revocation terminates the affected run without ordinary success.

A source, sink or report adapter performs a single bounded operation with no automatic retry. All adapters follow B9 and C4 when the outcome is uncertain.

### Task modes

| Mode | What completes the task | Token field |
| --- | --- | --- |
| `req` | The immediate result | `none` |
| `sync` | A correlated final job result. On stop, request bounded cancellation | `none` |
| `token` | An authenticated callback for the exact live ticket | Exactly one dedicated `ctx.task.token` |

In token mode, the engine creates one opaque capability for the run, graph instance, node, attempt and generation in the same commit as the intent. The trusted adapter receives it once through its protocol. Ordinary values cannot carry it.

Consuming the ticket and recording the result are atomic. Expiry, cancellation, retry or terminal failure revokes that generation before another becomes live. Reject duplicate, stale, mismatched or replayed deliveries without publishing data. Restoring an accepted event from the journal consumes no second ticket. Verify that every terminal path consumes or revokes every issued obligation.

### HTTP boundaries

The host fixes the HTTPS origin, permitted verbs, path schema, allowed header keys and credential binding. The workflow supplies an absolute path underneath that origin. Reject an origin, redirect or query string in the path. Decode and canonicalize the request before enforcing the allowlist. Query and header records use manifest aliases that map to fixed wire names.

Compare header names case-insensitively. Reject any direct use of these names or prefixes.

| Match | Forbidden names |
| --- | --- |
| Exact | `Authorization`, `Proxy-Authorization`, `Cookie`, `Host`, `User-Agent`, `Content-Length`, `Transfer-Encoding`, `Connection`, `Keep-Alive`, `Upgrade`, `TE`, `Trailer`, `Origin`, `Referer` |
| Prefix | `X-Forwarded-`, `Sec-Fetch-`, `Sec-CH-UA-` |

Reject duplicates after normalization, invalid separators and control characters. Raw credentials cannot appear in ordinary data. The adapter injects the permitted credential, follows no redirects, handles wire conversion outside the pure evaluator and returns schema-checked data.

Statuses 200–299 succeed. Other final statuses in 100–599 use the numeric code as the error. A transport failure produces `Socket`.

### Timeouts and heartbeats

Start the positive task timeout at committed dispatch. If present, a heartbeat interval must be positive and shorter than the timeout. A valid nonterminal heartbeat moves only the heartbeat deadline, measured from its recorded receipt time. The manifest bounds accepted heartbeat count, rate and bytes. Exhausting those limits cannot extend the attempt.

Evaluate request fields once before the first attempt. Freeze them for every retry. A retry cannot reread a mutable source or regenerate its logical input.

### Choosing a retry

Apply C4's effect decision first. A matching rate-limit rule takes priority over all ordinary retriers. Wait the declared positive interval up to `max_waits` times, with `1 ≤ max_waits ≤ 100`. After exhaustion go directly to handlers, even if an ordinary retry rule also matches.

`retry none` disables ordinary retries. Otherwise select the first matching retrier. Each retrier has a separate counter per logical invocation. Its `max` is the number of additional attempts. When that retrier is exhausted, go to handlers without trying later retriers. Changing error codes resets neither budget.

For retry number `k` starting at 1, use a positive integer factor `bo` and compute the delay in seconds. Saturate at `cap` before any multiplication could overflow.

```text
base = min(cap, int × bo^(k−1))
maximum_sends = 1 + sum(max) + max_waits
```

Absent retry terms count as zero. With `jit=none` wait exactly `base`. With `jit=full` draw a uniform integer from `0` through `base` inclusive and journal the draw. Even a zero delay spends a retry. Persist the spent count, wait and deadline before suspending.

For example, `int=2s bo=3 cap=10s jit=none` gives delays of 2, 6 and 10 seconds for three allowed retries. A separate `max_waits=2` raises the total send ceiling to six, including the original send. C4 may permit fewer sends.

### Repeating a mutation

| Action | Required policy |
| --- | --- |
| Nonmutating | `idem=none` |
| Mutating with ordinary retries or rate waits | `idem=logical` and trusted deduplication through the entire recovery horizon |
| Mutating with neither mechanism | `idem=logical` with that guarantee or `idem=none` without it |

A method name alone cannot establish idempotency. Always classify non-read HTTP verbs as mutating.

Use C4's injective, length-delimited logical key. It binds the deployment, run, graph instance path including branch, unit and loop ordinals, and node, together with the tenant and operation fields in C4. Attempts and ticket generations belong to dispatch identity and stay outside the logical key. Bind the key to identical argument bytes. The adapter must return the same recorded outcome without repeating the mutation.

An uncertain mutation without this guarantee ends the run with `Indeterminate`. Never resend automatically.

### Matching errors

The host fixes a finite set of named public error codes and schemas. Built-ins include `Timeout`, `HbTimeout`, `Socket`, `TaskFailed`, `ReaderFail`, `WriterFail`, `ExceedTol`, `LoopLimit`, `QueryEval`, `DataLimit`, `ChildFailed` and numeric HTTP codes.

Match codes exactly. Numeric ranges are ascending and include both endpoints. Sort each explicit set by ASCII spelling. Reject duplicates, overlaps and wholly shadowed entries within each list of alternatives. A wildcard stands alone and comes last. Every outcomes block requires a final wildcard handler, so every ordinary error has somewhere to go. Rate-limit and retry sets may overlap each other under the precedence rule above.

After permitted retries, try handlers in source order. Bind `err` to `{cause,class,code}` and transfer only to a local `fail` or `report_fail`, or in edition 1.6 also to a [fallback](#e6-typed-fallbacks). All three fields are Text. An HTTP status appears in `err.code` as its three digits. The public `class` is the name written on the matching `err` line. It categorizes an error and grants no permission to clear it. A graph's declared failure reaches its parent as `ChildFailed` with a bounded public cause. Only a host-approved B7 threshold can tolerate a processor failure.

### When error handling fails

An ordinary evaluation fault discards all changes from that clause. If request preparation or evaluation of `ok` fails, go directly to the node's handlers without retrying the action. An ordinary fault at a node without handlers fails its graph. Never enter another handler recursively while processing a failure.

On any secondary ordinary failure, keep the original error unchanged, record only a bounded secondary audit category and end the graph with the original declared failure.

For example, suppose the original fault is `Timeout` and the report adapter returns `Socket`. The graph still fails with `Timeout`. Its parent receives `ChildFailed`. This rule also applies if the handler destination fails while computing the fields of `fail`.

A **hard fault** takes precedence even during error handling. Static violations, invalid host input, exhausted budgets, authorization faults, evidence mismatches, indeterminate mutations, cancellation, deadline expiry and replay divergence bypass every catch, retry and tolerance rule. They never become `ChildFailed` or success. Fence outstanding descendants, discard staged parent output and terminate the root. `DataLimit` refers to a declared data contract. Depleting a hard resource counter always takes the hard-fault path.

## B9. Recovery and resource accounting

### What survives a restart

Keep an ordered logical event history for each run. Pin at least the following data.

| Purpose | Required state |
| --- | --- |
| Identify the deployment | Source and verified plan identities, manifest and checker versions, host schema |
| Resume control flow | Input, graph instance paths, snapshot cursor, committed prefix, observations and terminal status |
| Preserve obligations | Deadline, billing counters, timer generations, action identity and ticket state |

Commit the input version, charges and successor together. Reject sequence gaps, conflicting duplicates, a wrong tenant, a policy mismatch or malformed state. A checkpoint may shorten recovery only when it reproduces the same accepted state and refusal decisions as replay from the beginning. C5 defines the portable history.

### Did the service act?

Before dispatch, persist the intent and charge the attempt. Acknowledge a completion only after committing its matching generation and result. Replay accepted results without dispatching them again.

Suppose a writer publishes a result and the machine stops before recording the acknowledgement. The journal contains an intent. That proves the engine spent a send allowance. It says nothing about whether the writer published.

Reconcile each unresolved intent with the trusted adapter using its stable logical identity. A definitive result resolves the operation. If a mutation may have occurred, a further attempt to execute that mutation requires the C4 negative fence. Every new physical send consumes a remaining send allowance. An unresolvable mutation ends with `Indeterminate`. C4 governs retry of nonmutating reads.

Keep outstanding requests charged until fenced. A restart never renews budgets, deadlines or authority. Bound recovery attempts and lookup costs separately. On timeout or cancellation, revoke tickets before releasing reservations. Transfer unresolved cleanup obligations to a bounded host ledger and reject new work when it fills. A local terminal state alone cannot establish that remote work has stopped.

```mermaid
flowchart TD
    A["Mutation sent<br/>acknowledgement lost"] --> B{"What can the adapter prove?"}
    B -->|Final| C["Adopt the recorded result<br/>if still eligible"]
    B -->|FencedNoEffect| D{"Covers every issued generation?"}
    D -->|Yes| E["Apply retry policy and budget"]
    D -->|No| F["Indeterminate"]
    B -->|Pending| G["Bounded lookup only"]
    G -->|Budget exhausted| F
    B -->|Absent or unknown| F
    classDef stop fill:#b53620,color:#fff,stroke:#942917
    class F stop
```

The diagram follows one unresolved mutation. A pending lookup that later obtains a definitive result uses the corresponding branch. An expired ticket stays expired even when the adapter finally replies.

### What to charge

Under C2 the host must supply a finite, versioned, monotone schedule with exact primitive prices and peak-memory formulas for the target. Reject admission if the schedule is missing or untrusted.

Include parsing, verification, orchestration, expression evaluation, policy and evidence checks, retained and temporary bytes, active lanes, queue and reorder slots, journal rows, action attempts, child runs, adapter operations, serialized output, cancellation, cleanup and deadlines. Count hidden work as well as explicit source operations.

Charge at least one work unit per operator evaluation, transition, iteration, dispatch and resumed event. Price scans, comparisons, formatting, hashing, copying and matching by worst-case bytes or operations. An unbounded primitive cannot cost one unit.

Use checked unsigned 64-bit counters or wider checked accumulators. Reject overflow before narrowing and apply C2's intermediate bounds. Enforce `max_bytes` separately on every input, intermediate value, output and immutable frame environment. Also enforce independent peak and cumulative limits.

### Combining bounds

| Construct | How to reserve |
| --- | --- |
| Sequence | Sum additive costs. For peak usage include earlier values still live at each step and take the maximum. |
| Choice | Sum worst-case guard costs and add the componentwise maximum of the alternatives. |
| DAG | Compute remaining cost in reverse topological order. A merge reached through alternative paths executes only once. |
| Loop | Reserve initialization, `max × (body + test + commits)` and the worst final handler. Sequential iterations share peak capacity only where obligations end with the iteration. Include surviving obligations explicitly. |
| Action | Multiply full attempt cost by the send ceiling. Add all waits, observations, heartbeats, resolution costs and the worst postprocessing and handler path. Hold timed-out reservations until fenced. |
| Parallel | Sum branch work. Include overlapping memory, ordered results and join construction under C2. |
| Map | Include source, validation, selector, batcher, up to `max_items` processor invocations, sink, failure path, reordering and all child budgets. |

The Map window cannot exceed the smallest of the source ceiling, requested concurrency and reserved capacity. Reject a requested ceiling above host permission. Actual concurrency may be lower.

### Time and capacity

Measure elapsed time separately from work. The root deadline is a hard cutoff. It makes no promise that a run will finish successfully. Use conservative serial time unless the execution profile proves a stronger scheduling guarantee. Reserve bounded cancellation and cleanup time separately, including after the deadline. Account for every completion that can queue while a run is paused.

Charge physical capacity before allocation or dispatch and charge each logical step before evaluating it. If capacity is insufficient, fail before the operation and use the terminal reserve. A failed check must never cause wraparound, truncation or a fallback to lower privileges.

## B10. Admission, evidence and diagnostics

### Admission order

A parser returns untrusted structured data. Apply the following phases in order. Later phases cannot weaken earlier decisions.

| Phase | Required decision | Representative refusal |
| --- | --- | --- |
| 0. Framing | Pin profile, version, trusted manifest, byte and compile limits | `E_PROFILE`, `E_SIZE`, `E_UTF8` |
| 1. Grammar | Consume all bytes, validate delimiters and fixed fields | `E_SYNTAX`, `E_UNKNOWN`, `E_DUPLICATE` |
| 2. Resolution | Resolve declarations, local edges, ownership, acyclicity and reachability | `E_TARGET`, `E_OWNER`, `E_CYCLE`, `E_ORPHAN` |
| 3. Data | Resolve reads, writes, incoming types, closed records and constraints | `E_USES`, `E_SETS`, `E_JOIN`, `E_BOTTOM`, `E_WIDEN` |
| 4. Authority | Infer effects, labels, retry safety and linear obligations | `E_EFFECT`, `E_HEADER`, `E_IDEM`, `E_SECRET`, `E_TOKEN` |
| 5. Bounds | Prove cardinality, arithmetic, budgets, deadlines and termination | `E_OVERFLOW`, `E_LIMIT`, `E_WORK`, `E_UNPROVED` |
| 6. Lowering | Revalidate IDs, schema, typed stack, targets and outcome agreement | `E_LOWER`, `E_EVIDENCE` |
| 7. Start | Validate fresh input and grants, reserve capacity and pin identity | `E_INPUT`, `E_REVOKED`, `E_CAPACITY` |

### Selecting one diagnostic

Use the first failing phase. Within it choose the lowest source byte offset, then the diagnostic code in ASCII order, then the field path. Locate a missing required field at its containing declaration. Locate a duplicate at the second occurrence.

A helper working on normalized fields may check supplied fields in caller order, reporting the first invalid one before the first missing required schema field. The full compiler sorts independently collected diagnostics. Helper traversal order cannot change accepted constraints, admission or outcomes.

A Flow rejection yields no executable artifact. Return one ASCII line ending in LF, at most 512 bytes in all.

```text
E@main.fetch:7:3 [E_BOTTOM] field=to_s rule=http_timeout
```

Here `main.fetch` identifies the graph and node. The error begins on line 7 at byte column 3. Use `-` after `E@` if the location's graph and node are unknown. Line and byte column are one-based decimal numbers. The bracketed code starts with `E_` and contains only uppercase letters, digits and underscores.

Use public schema identifiers or `-` for field and rule. Report an unknown ASCII key exactly when it is a valid identifier. Never echo a source literal, secret, raw payload, credential, normalized URL or untrusted free text. A separate typed witness requires a host-authorized diagnostic channel. No automatic correction may add an effect, change a policy or relax a bound. Compact profiles retain their local diagnostic strings. The current compiler prints only the bare code, and some of its codes differ from the ones in the phase table.

### What acceptance proves

For every admitted path, the checker must establish that execution stays typed and within bounds or reaches a specified controlled fault before violating a bound. A fault cannot authorize output. Prove exact environment accounting, noninterference at public sinks under the stated observation model, discharge of single-use tokens, bounded termination and aggregate budget conservation.

Valid methods include finite exhaustive analysis, interval reasoning and induction on the owned DAG. A solver may discharge remaining arithmetic obligations in a declared decidable fragment. Bounded tests alone establish no theorem about larger inputs. An inconclusive obligation requires refusal.

A proof-carrying implementation must independently check every certificate on which it relies. Reject missing, stale or unsupported evidence. Lean, Z3, Granule-style labels and ATS-style linearity are possible tools and disciplines. Their names confer no trust. C3 specifies the portable proof decisions.

### Validating the plan

Bind the exact source, profile, typed schema, grants, adapter identities, limits, checker and cost schedule unambiguously in the lowered representation. Check structure and identity before execution and again on restore. Reject unknown instructions, invalid offsets, cycles outside structured regions and unsupported versions. A digest can identify bytes. Safety requires separate evidence.

C5 defines the portable interchange layout. Keep internal engine storage and IPC separate. Never reinterpret existing journal identifiers.

## B11. Required safety discipline

Velvet applies [Holzmann's Power of Ten](https://spinroot.com/gerard/pdf/P10.pdf) and [TigerStyle](https://github.com/tigerbeetle/tigerbeetle/blob/main/docs/TIGER_STYLE.md) to both language design and implementation. The last column lists the evidence each implementation must produce. No certification by NASA, JPL or TigerBeetle follows from these rules.

| Rule | Requirement | Required evidence |
| --- | --- | --- |
| 1. Control | Use local DAGs and acyclic ownership. Forbid uncontrolled recursion. | Analyze call and ownership cycles. Include fixtures with forbidden edges. |
| 2. Bounds | Require positive finite loop ceilings and bound queues, retries, records, expressions and timers. | Test zero, maximum, maximum plus one, overflow and recovery. |
| 3. Memory | Reserve before activation. Allow no general heap growth on the execution path after initialization. | Use fixed-capacity storage or preallocated bounded arenas. Measure high-water usage. |
| 4. Size | Give each node one operation. Keep checker helpers small. | Enforce the Rust profile limits of 25 lines per function, 300 lines per file and 100 columns. |
| 5. Assertions | Pair producer and consumer guards. Check both permitted and forbidden cases. | Review an average of at least two meaningful side-effect-free invariants per function. Check fault handling and mutations. |
| 6. Scope | Use fresh slots, closed values, explicit captures and isolated children. | Test scope, shadowing, missing paths and joins. |
| 7. Errors | Handle every fallible result. Never silently discard a failed check or effect. | Test error propagation and inject failures. |
| 8. Preprocessing | Forbid agent macros, includes, replacement hooks and conditional compilation. | Review compiler-generated forms and the macro inventory. |
| 9. Indirection | Forbid pointer-valued workflow data, indirect user calls and executable values. | Exclude unsafe Rust in this layer. Review trusted dependencies separately. |
| 10. Analysis | Reject unproved programs and unknown opcodes. Treat implementation warnings as errors. | Require a strict build, static analysis, daily automation and recorded regression results before production certification. |

Separate admission from execution. Use explicit units and fixed widths. Keep arithmetic checks active in release builds and test both sides of each boundary. For example, check that a 60-second HTTP timeout can satisfy the ceiling and that 61 seconds fails.

Static admission leaves resource monitoring, adapter checks and durable fencing mandatory. A production claim requires evidence from the relevant runtime. Parser tests alone cannot establish it.

## B12. Worked Flow example

### Count the records that received approval

Each job contains eight Boolean review outcomes. Stop at the first approval for each job, then count the approved jobs. Three graphs divide the work.

- `main` maps each job to a Boolean and folds the answers into a count.
- `one` runs a counted loop for a single job.
- `advance` checks one review and advances the index.

This is a Flow conformance fixture. Nothing executes it.

```text
wf v=1 name=reviews to=600s max_bytes=134217728 root=main
graph main input=jobs result=summary start=batch
node batch kind=map uses=[in.rows] sets=[answers]
  map mode=lane label=reviews max_items=1000000 conc=10000 tol_cnt=0 tol_pct=0
  items value=in.rows
  selector value=item
  batcher none
  processor graph=one
  sink collect
  ok set=[answers=res] next=total
  err on=[*] class=invalid next=stop
node total kind=succeed uses=[answers] sets=[]
  succeed out=fold(v.answers,0,ifelse(x,a+1,a))
node stop kind=fail uses=[] sets=[]
  fail err=err.code cause=err.cause
graph one input=job result=decision start=check
node check kind=loop uses=[in] sets=[]
  loop max=8 init=in graph=advance until=(carry.approved) exhausted=return
  ok set=[] succeed=res.approved
  err on=[*] class=invalid next=stop
node stop kind=fail uses=[] sets=[]
  fail err=err.code cause=err.cause
graph advance input=job result=job start=step
node step kind=succeed uses=[in.i,in.rows] sets=[]
  succeed out={approved=or_default(get(in.rows,in.i),false),i=in.i+1,rows=in.rows}
```

### Follow one job

Validate each initial record before execution. Its subtype restricts `i` to `0..0` and `approved` to `["bool_is",false]`. The carry permits `i` in `0..8` and either Boolean. The host must allow `exhausted=return` for this loop.

Suppose the first two reviews are `false` and the third is `true`. Each visit reads position `i`, increments `i` and produces a new carry. The loop checks `carry.approved` after each visit.

| Visit | Position read | New `i` | New `approved` | Decision |
| --- | --- | --- | --- | --- |
| 1 | 0 | 1 | `false` | Continue |
| 2 | 1 | 2 | `false` | Continue |
| 3 | 2 | 3 | `true` | Return `true` |

The loop invariant is `0 ≤ i ≤ 8`. Entry to `advance` requires the stronger condition `0 ≤ i < 8`. Position 7 is the last legal read. After eight denials the final carry holds `i=8` and `approved=false`. The processor returns `false` and contributes zero to the fold.

For answers `[true,false,true]` the right fold starts at zero, adds one for the last answer, leaves the count unchanged for the middle one and adds one for the first. The result is `2`.

### Check the bounds

The example has six nodes in three ownership scopes. At most 1,000,000 units enter the Map and at most 10,000 lanes remain unresolved at once. The body can visit `step` at most 8,000,000 times. The fold takes at most 1,000,000 steps.

These counts exclude selector, guard, validation, input, result and scheduling costs. Include them before calculating the full admission charge. The compact review profile in A3 uses four-bit rows and returns each record's first approval round. This Flow example uses Boolean evidence and returns one count.

# Part E · Edition 1.6

**Not implemented.** The current checker refuses every form in this part, and nothing runs them. This part is complete so that a checker and a runtime can be built from it.

Edition 1.6 adds to Part B. Every rule in Parts B, C and D still holds unless this part replaces it. A node, graph or expression that is valid in edition 1.5 is valid in 1.6 with the same meaning.

| Addition | Section |
| --- | --- |
| A version marker in the header | [E2](#e2-the-header-marker) |
| Whole-line comments | [E3](#e3-comments) |
| A line that declares what starts the workflow | [E4](#e4-triggers) |
| Names for collection items | [E5](#e5-named-collection-items) |
| Handlers that supply a fallback and carry on | [E6](#e6-typed-fallbacks) |
| `ask`, a wait for a person's answer | [E7](#e7-approval) |
| `event`, a wait for an outside event | [E8](#e8-event-waits) |

## E1. Grammar

Remove comment lines first, as E3 describes. Then apply the B2 grammar with these productions. A production here replaces the B2 production of the same name. `...` stands for the unchanged B2 alternatives of that production.

```text
// Edition 1.6 changes to the B2 grammar.
start: header trigger? constant* graph+
header: "wf v=1 edition=1.6 name=" ID " to=" duration " max_bytes=" POS " root=" ID LF
trigger: "trigger kind=manual" LF
       | "trigger kind=schedule cron=" STR LF
       | "trigger kind=event type=" STR LF
       | "trigger kind=webhook" LF
?body: ...
     | "ask" io ask outcomes                                                   -> ask_node
     | "event" io event outcomes                                               -> event_node
ask: "  ask role=" ID " caps=" ids " to=" duration " value=" expr LF
event: "  event name=" ID " caps=" ids " to=" duration " key=" expr LF
receiver: MACRO ID "," expr ")" | SIZE
?atom: ... | fold | named
fold: "fold(" expr "," expr "," ID "," ID "," expr ")"
named: ID ("." ID)*
```

A call of `fold` with five arguments is always the `fold` production. With three arguments it is the B5 form. An `ID` followed by `(` is a call. Otherwise it is a `named` reference to an item that E5 brings into scope.

## E2. The header marker

Write `edition=1.6` between `v=1` and `name`.

```text
wf v=1 edition=1.6 name=reviews to=600s max_bytes=134217728 root=main
```

1. A header with no marker means edition 1.5, permanently. There is no `edition=1.5` marker, and a file that has one fails.
2. The marker is exactly `edition=1.6`. A checker refuses any edition it does not implement with `E_PROFILE`, before it reads the next line.
3. The marker says which rules the file was written for. It does not select a profile. The host still chooses the entry point and lists the editions it accepts.
4. A tool must not add a marker to an existing file without its author. That changes the bytes, so the old approval no longer applies.

Dense Flow, plans and compact programs have no marker and stay at edition 1.5.

## E3. Comments

A comment is a whole line whose first two bytes are `//`.

```text
wf v=1 edition=1.6 name=divide to=2s max_bytes=4096 root=main
// A divisor of zero or less has no quotient here.
graph main input=request result=quotient start=guard
node guard kind=choice uses=[in.divisor] sets=[]
  when cond=(in.divisor<=0) set=[] succeed=0
// Every divisor that gets here is at least 1.
  else set=[] next=calculate
node calculate kind=succeed uses=[in.divisor,in.value] sets=[]
  succeed out=in.value/in.divisor
```

1. A comment may appear anywhere after the header, including between the clause lines of one node. The header is always the first line of the file.
2. Nothing may come before the two slashes. An indented `//` and a `//` after other text on a line are errors. There are no block comments. Blank lines stay forbidden.
3. Comment text follows the B2 rules for encoding, control characters and trailing spaces. The file with its comments must fit the B2 source limits.
4. The **canonical source** is the file with every comment line removed, including its LF. Parsing, identity, approval, fuel and the C1 `source` field all use the canonical source. A 1.6 file without comments is its own canonical source.
5. Diagnostics count lines in the file as written.

A comment can therefore change without a new approval. It is never evidence of what a reviewer approved, and no tool may act on its words. A review tool should show that comments are outside the approval.

## E4. Triggers

One optional line after the header says what starts the workflow by itself.

| Line | What starts a run |
| --- | --- |
| `trigger kind=manual` | Nothing automatic. An authorized caller submits each run. |
| `trigger kind=schedule cron="0 * * * *"` | Each UTC minute that matches the schedule. |
| `trigger kind=event type="github.pull_request"` | Each accepted event whose type is exactly this text. |
| `trigger kind=webhook` | Each accepted request at an endpoint that the host assigns. |

1. No line means the same as `trigger kind=manual`. The two files still have different bytes and different identities.
2. The line is part of the canonical source. Changing it needs a new approval.
3. The line is a request. The manifest must carry the same trigger with the same text. Otherwise admission fails in phase 4 with `E_TRIGGER`. An authorized caller can always submit an admitted workflow directly, whatever its trigger.
4. An adapter outside the run receives the schedule tick, event or request. The host's reviewed trigger contract says how that adapter builds the root input. The input is validated like any other. If it is invalid, no run starts.
5. The adapter gives each occurrence a stable ID, and the host starts at most one run for each ID. For a schedule the ID is the scheduled minute. Separate occurrences are separate runs and may overlap.
6. Replay starts from the recorded input. It never consults the trigger.
7. An expression cannot read the trigger. Data the workflow needs must be in its input.

The `type` text is 1 through 256 bytes. The `cron` text has exactly five fields separated by one space.

| Field | Range |
| --- | --- |
| Minute | 0–59 |
| Hour | 0–23 |
| Day of month | 1–31 |
| Month | 1–12 |
| Day of week | 0–6, where 0 is Sunday |

A field is a comma-separated list of parts. A part is `*`, a number, or an ascending range such as `9-17`. A `*` or a range may end in a step such as `/15`, which counts from the start of the range. Names, `L`, `W`, `#` and `@daily` are errors. If neither day field is exactly `*`, a day matches when either field matches. Otherwise both must match. A schedule that can never match, such as February 30, is an error. Times are UTC, and there is no time-zone field. A minute that passes while the adapter is down is skipped and not made up later.

## E5. Named collection items

A collection method can name its item. A fold can name its accumulator and its item. Names let one collection expression sit inside another, which edition 1.5 cannot do because both need `x`.

| Edition 1.5, still valid | Also valid in 1.6 |
| --- | --- |
| `xs.filter(x,p)` | `xs.filter(row,p)` |
| `xs.map(x,e)` | `xs.map(row,e)` |
| `xs.all(x,p)`, `xs.exists(x,p)`, `xs.exists_one(x,p)` | `xs.all(row,p)`, `xs.exists(row,p)`, `xs.exists_one(row,p)` |
| `fold(xs,seed,body)`, where the body reads `x` and `a` | `fold(xs,seed,total,row,body)`, which names the accumulator and then the item |

```text
in.groups.map(group,group.rows.filter(row,row.score>=group.limit))
```

1. A name is any B2 identifier except a reserved root. The one exception is `x` in a collection method, which is the 1.5 form. The two names in a fold must differ.
2. A name is in scope only in the body it introduces. The list and the fold's seed are outside it.
3. A name cannot repeat one that is already in scope. Reject it with `E_SHADOW`. Separate expressions, and bodies that do not contain each other, may use the same name.
4. In a named form `x` and `a` are not bound. Reading a name that is not in scope fails with `E_SCOPE`.
5. Write a named item bare, as `row` or `row.score`. It adds nothing to `uses`. A slot with the same name is still `v.row`, so the two never collide.
6. Evaluation order, results, faults, cost and expression height are those of the matching 1.5 form. A five-argument fold runs from right to left like the three-argument one.
7. The call forms `map(xs,b)` and `filter(xs,p)`, and the matchers `match_option` and `match_result`, have no named version. They still bind `x`, so they cannot sit inside a body that binds `x`.

In a D7 invariant for a five-argument fold, use the accumulator's own name where D7 says `a`.

## E6. Typed fallbacks

In edition 1.5 a handler leads only to `fail` or `report_fail`, so a workflow cannot carry on after an ordinary failure. In 1.6 a handler may also lead to a `pass` or `succeed` node. That node supplies typed values in place of the result that never came.

```text
wf v=1 edition=1.6 name=size to=120s max_bytes=65536 root=main
graph main input=change result=label start=fetch
node fetch kind=http uses=[in.pr:(int&>0&<=10000000)] sets=[lines:(int&>=0)]
  http m=GET target=reviews path=concat("/pr/",decimal(in.pr)) caps=[read] secret=bot to=15s hb=none idem=none hdr={} qry={} body=null
  retry on=[502..504,Socket] max=2 int=1s bo=2 cap=4s jit=full
  ok set=[lines=res.lines] next=classify
  err on=[500..599,Socket,Timeout] class=upstream next=assume
  err on=[*] class=refused next=stop
// The service is down. Treat the change as large.
node assume kind=pass uses=[] sets=[lines:(int&>=0)]
  pass set=[lines=10000] next=classify
node classify kind=choice uses=[lines] sets=[]
  when cond=(v.lines<=100) set=[] succeed="size/S"
  else set=[] succeed="size/L"
node stop kind=fail uses=[] sets=[]
  fail err=err.code cause=err.cause
```

This replaces two rules. In B3, "a handler edge leads only to a `fail` or `report_fail` node" becomes "a handler edge leads only to a `fail`, `report_fail`, `pass` or `succeed` node". In B8, the last handler step gains the same two targets. Everything else about matching, order and the final wildcard is unchanged.

1. **What arrives.** The fallback node sees the slots that the failing node saw at entry, plus `err`. It sees none of the writes on the `ok` line.
2. **What `err` holds.** `err.code` is the error code as Text. An HTTP status is its three digits, such as `"503"`. `err.cause` is public Text of at most 256 bytes. `err.class` is the class named on the matching `err` line, as Text. Reading `err` adds nothing to `uses`.
3. **Who may enter.** A node that reads `err` accepts only handler edges. A `pass` or `succeed` node that does not read `err` may accept handler edges and normal edges together.
4. **What it must supply.** Where the two paths meet, the B3 merge rule applies. The fallback must write the same slots with the same types as the success path. A `succeed` must fit the graph's result type.
5. **Where it goes.** A `pass` fallback may take any of the three routes. After `next`, control is on an ordinary path. `err` is out of scope, and a later node has its own handlers. The graph stays acyclic, so a fallback cannot lead back to the node that failed.
6. **When the failure ends.** The failure is handled when the fallback's own route commits. If evaluating that route faults, the graph fails with the original error under B8. No handler catches a fault in a fallback.
7. **What never reaches it.** Hard faults bypass handlers, as in B8. That includes `Indeterminate`, so a mutation whose outcome is unknown can never be treated as handled. Permitted retries and rate waits are spent first.
8. **What others see.** A handled failure is not a failure of the graph. The parent receives an ordinary success. A Map does not count the unit against its tolerance. A Parallel branch does not cancel the others.
9. **What is recorded.** Journal the error, the chosen handler and the fallback's result in that order, in the same commit as the change of node. Replay follows the recorded error to the same fallback and does not repeat the call.
10. **What it costs.** Reserve the most expensive path through the node. That is every permitted attempt, then the costliest handler, then the rest of the graph from where that handler leads.

## E7. Approval

An `ask` node suspends the run until a person answers or a deadline passes.

```text
node approve kind=ask uses=[in.number] sets=[approved:(bool)]
  ask role=release_owner caps=[approve] to=86400s value={pr=in.number}
  ok set=[approved=res.approved] next=gate
  err on=[*] class=approval next=stop
```

| Field | Meaning |
| --- | --- |
| `role` | A manifest alias for the people who may answer. |
| `caps` | The exact capabilities that the host requires at this site, sorted. |
| `to` | How long to wait, in whole seconds. It is required. |
| `value` | What the person is shown. |
| `res` | The answer, in the result type that the grant declares. |

**Opening.** Evaluate `value` once against the entry snapshot and check it against the grant's argument type. Then commit the request. It holds the C4 key, the value, the role and the deadline. The deadline is `to` seconds after that commit, or the earliest ancestor deadline if that is sooner. The run then suspends. It holds no worker lane. It keeps its memory, one outstanding slot and, inside a Map, its place in the window.

**Showing.** The engine sends nothing. An adapter outside the run reads the open request and shows it to people who hold the role. It may show it any number of times. That is why `ask` has no retry line, no heartbeat and no `idem`.

**Answering.** The host authenticates the person. An answer names the request by its key. Accept it only if all of these hold at that moment.

1. The request is open and its deadline has not arrived.
2. The person holds the role.
3. The grant and its capabilities are still in force.
4. The answer fits the declared result type.

Refuse any other answer at the edge. A refused answer changes nothing in the run, and the request stays open. The first accepted answer closes the request. Later answers are refused.

A model's output, a service account and a value computed by the workflow are not a person's answer. The host must not accept them for an `ask`.

**Outcomes.**

| What happened | Where it goes |
| --- | --- |
| An answer was accepted | The `ok` line. A "no" is an answer, not an error. The type carries it, for example as `approved=false`. |
| The deadline passed | A handler, with `Timeout`. |
| `value` or the `ok` line faulted | A handler, with `QueryEval` or `DataLimit`. |
| The grant was revoked, the run was cancelled or the root deadline passed | The run stops with a hard fault. No handler runs. |

If an answer and the deadline fall at the same second, the deadline wins under B6.

**Recording and replay.** Record the request before anyone can see it. Record the accepted answer before the `ok` line reads it. The record also holds a public ID that the host assigns to the person, never a name or an address. The workflow cannot read that ID. Replay takes the answer from the journal and never asks again. If the run restarts while the request is open, the request stays open under the same key with its original deadline. Time spent down counts against it.

## E8. Event waits

An `event` node suspends the run until a matching event arrives from outside or a deadline passes. Use a `token` task instead when the workflow itself calls the service that will answer.

```text
node deployed kind=event uses=[in.sha] sets=[]
  event name=deploy_finished caps=[read] to=3600s key=in.sha
  ok set=[] succeed=res.status
  err on=[*] class=deploy next=stop
```

| Field | Meaning |
| --- | --- |
| `name` | A manifest alias for one kind of event from one reviewed adapter. |
| `caps` | The exact capabilities that the host requires at this site, sorted. |
| `to` | How long to wait, in whole seconds. It is required. |
| `key` | Which event of that kind this run wants. Text of 1 through 256 bytes, or `unit` when the grant's argument type is Unit and any event of that kind will do. |
| `res` | The event's payload, in the result type that the grant declares. |

An `event` node opens, suspends, records, replays and fails exactly as an `ask` node does, with `key` in place of `value`. These rules differ.

1. **Matching.** An event matches when its tenant and alias are the same and its key has the same bytes. There are no patterns.
2. **The window.** Only an event that is accepted after the wait is committed can match. An earlier event is not kept. If the event could arrive first, open the wait before the step that causes it, for example in a parallel branch.
3. **Who receives it.** One event is delivered to every open wait that it matches. Each wait takes its first matching event in arrival order and then closes.
4. **A bad payload.** Refuse an event whose payload does not fit the declared type. It matches nothing, and the wait stays open.
5. **Trust.** The adapter authenticates the source. A workflow cannot send an event to itself or to another run.

## E9. What the host and the records need

Edition 1.6 needs new names wherever a format changes, so that an older tool refuses the new files instead of misreading them. Every edition 1.5 name keeps its meaning.

| Edition 1.5 | Edition 1.6 | Change |
| --- | --- | --- |
| `vl-proof-1` | `vl-proof-1.6` | The JSON host contract reads spelled-out source. `approved` holds the canonical source. Adds the `ask` and `event` roles and the key `trigger`. |
| `VL1.2` | `VL1.6` | `source` holds the canonical source. Adds the two roles and a final `trigger` position. |
| `VLP1`, `VLJ1`, `VLE1`, `VLH1`, `VLS1` | `VLP2`, `VLJ2`, `VLE2`, `VLH2`, `VLS2` | Same layouts. Used for every run of a 1.6 program. Adds the operations and the delivery value below. |

```text
trigger = ["manual"] | ["schedule",cron:S] | ["event",type:S] | ["webhook"]
```

An `ask` or `event` grant uses mode `req`, an empty origin, no methods, credential `none`, false for `mutates`, `dedup` and `fence`, and zero for retention and the three heartbeat fields. `arg` is the type of `value` or `key`. `result` is the type of `res`. `name` is the role or event alias. `contract` names the reviewed adapter contract, which fixes who may answer or which source is trusted, and how each delivery is authenticated.

The C4 key uses the operation `ask` or `event`, with ordinal zero. Opening writes one `intent` row with attempt one. It spends one adapter operation and no physical send. An accepted answer or event is a `delivery` in a `seal` row. For `event` its value is the payload. For `ask` its value is `[approver:ID,answer:D]`. A `resolution` row with `Final` closes the request. A passed deadline is a `timeout` arrival, and the `step` row carries `Timeout`. Reserve those rows, one outstanding slot and one ingress event for each visit to the node. Bound refused answers and events at the ingress gate, outside the run's budget.

These are the refusals for the new syntax. B10 gives the phases.

| Code | Phase | Meaning |
| --- | --- | --- |
| `E_PROFILE` | 0 | The header names an edition that this checker or host does not accept. |
| `E_SYNTAX` | 1 | A malformed marker, comment, trigger, `ask` or `event` line. |
| `E_HANDLER` | 2 | A handler leads to a kind other than the four in E6, or a normal edge enters a node that reads `err`. |
| `E_SCOPE`, `E_SHADOW` | 3 | A named item is out of scope, or repeats a live name. |
| `E_TRIGGER` | 4 | The manifest does not carry the same trigger. |

## E10. Worked example

A pull request starts the run. A release owner approves it or a day passes. Then the run waits up to an hour for the deployment to finish.

```text
wf v=1 edition=1.6 name=release to=172800s max_bytes=65536 root=main
trigger kind=event type="github.pull_request"
// A person approves before anything ships.
graph main input=pull_request result=outcome start=approve
node approve kind=ask uses=[in.number] sets=[approved:(bool)]
  ask role=release_owner caps=[approve] to=86400s value={pr=in.number}
  ok set=[approved=res.approved] next=gate
// No answer within a day counts as a no.
  err on=[Timeout] class=expired next=expire
  err on=[*] class=approval next=stop
node expire kind=pass uses=[] sets=[approved:(bool)]
  pass set=[approved=false] next=gate
node gate kind=choice uses=[approved] sets=[]
  when cond=(v.approved) set=[] next=deployed
  else set=[] succeed="held"
node deployed kind=event uses=[in.sha] sets=[]
  event name=deploy_finished caps=[read] to=3600s key=in.sha
  ok set=[] succeed=res.status
  err on=[*] class=deploy next=lost
node stop kind=fail uses=[] sets=[]
  fail err=err.code cause=err.cause
node lost kind=fail uses=[] sets=[]
  fail err=err.code cause=err.cause
```

The host defines `outcome` as the labels `"failed"`, `"held"` and `"live"`, and the payload's `status` as `"failed"` or `"live"`. It grants `release_owner` at `main.approve`, `deploy_finished` at `main.deployed` and the same event trigger.

| What happens | How the run ends |
| --- | --- |
| The owner answers `approved=true` and the deployment reports `"live"` | Succeeds with `"live"` |
| The owner answers `approved=false` | Succeeds with `"held"` |
| Nobody answers in a day | `Timeout` leads to `expire`, and the run succeeds with `"held"` |
| The deployment event never arrives | `Timeout` leads to `lost`, and the run fails with `Timeout` |
| The machine restarts while the request is open | The same request stays open with the same deadline |

`stop` and `lost` are separate nodes because the slot `approved` exists on the way to one and not the other. B3 refuses a node whose incoming edges carry different slots.

# Part D · Symbolic proofs

![An engineer measures a single arch in a long sequence of identical spans.](velvet-assets/induction.png)

Suppose a Map takes up to a million records. For each record a loop examines at most eight decisions. You can prove the last legal index is seven without examining any of the eight million possible visits. Pick an arbitrary record, call the number of completed iterations `k`, and prove that the next read uses index `k` whenever `k < 8`. Then show that the body increments the index exactly once.

That argument has two separate conclusions. **Every visit is safe** because the invariant holds for any iteration of any record. **The whole run fits** only if the checker also accounts for each visit, the live workers, the results waiting for earlier records and the work needed to stop. A proof of the first claim cannot discharge the second.

## D1. What a checker accepts

A manifest selects `symbolic` under C1. The proof accompanies the program, outside the `.vl` source. An agent may propose an invariant or a derivation. Only the checker can decide which facts hold at entry and which conclusions the workflow needs.

A **judgment** has the form below.

```text
Γ ; P ⊢ fragment ⇒ { exit ↦ (Γ′, Q) } ▷ (A, M, R)
```

Read it as follows. Start in a typed environment `Γ` satisfying the facts `P`. On each possible exit, the new environment has the indicated types and satisfies `Q`. The vector `A` bounds cumulative charges. The vector `M` bounds simultaneous occupancy. The vector `R` bounds what remains live on exit. The checker uses separate exits for success, each ordinary error, each hard stop and any transfer to cleanup. A suspended frame keeps its obligations and reservations.

The checker starts with the exact source, manifest, profiles and trusted contracts from B10 and C1. It derives the ownership tree, control edges, type obligations and resource equations itself. Every graph, branch, handler, data path and effect must have a rule. Missing coverage is `E_UNPROVED`. An unreachable arm still has to pass the static checks of B5. A failed proof produces no runnable plan.

### What the symbols stand for

Use mathematical integers for proof variables. Program values retain their B5 machine types. On every successful path, prove that the corresponding operation is defined and fits its machine type. For resource calculations apply the checked intermediate limits in C2. A proof that a later subtraction would bring a wrapped sum back in range is invalid.

Each integer field has a symbol for its value. Each list has a count, a wire-size bound and an element schema. Each text or byte string has a byte count. A Boolean has two cases. A variant has exactly one declared tag and the payload for that tag. Keep a separate symbol for every immutable binding. Two reads of the same field of the same snapshot use the same symbol. Fresh child inputs and distinct service replies never share a symbol just because their types match.

Treat a contract result as **any** member of its declared domain, including each declared failure. A proof may depend on a relation between request and response only when the trusted contract states it and supplies independently checked evidence. No sample, average, completion order or observed success rate is a premise.

## D2. The arithmetic rule

The portable arithmetic fragment uses affine integer inequalities. Write a row as `c + a₁x₁ + … + aₙxₙ ≥ 0`. Equality contributes two opposite rows. Normalize `x < y` to `y − x − 1 ≥ 0`. Negating a row `p ≥ 0` gives `−p − 1 ≥ 0`. The one-unit adjustment is valid for integers only.

To prove a goal row `g` from premise rows `pᵢ`, supply a positive integer `d` and nonnegative integer weights `wᵢ`. Check each coefficient, including the constant. The variable coefficients of the difference below must vanish and its constant must be nonnegative.

```text
d·g − Σ wᵢ·pᵢ
```

This works because any nonnegative combination of true premises is nonnegative, and division by a positive number preserves order. To discard an impossible case use the same rule with the goal `−1 ≥ 0`. A checker must first establish that the manifest's initial domain is nonempty. A contradictory entry contract cannot certify an entire program.

For example, a loop has the facts `7−k ≥ 0` and `k−i ≥ 0`. Add them with weights 1 and 1. The result is `7−i ≥ 0`, exactly the upper bound for a read from an eight-element list. The separate lower bound `i ≥ 0` still needs its own proof.

### Case splits and arithmetic outside the fragment

For a split on a row, check both the row and its exact integer negation. For a Boolean or tag, generate every case from the type. Assign a fresh result on each edge. Rejoin only after proving the destination invariant on every incoming edge. Never let a witness silently omit the false branch.

* Addition, subtraction, negation and multiplication by a literal preserve affine form. Check the operation before any algebraic cancellation.
* For a product of bounded variables, prove inclusive ranges for both operands. Bound their product by the smallest and largest of the four endpoint products. Replace the product by a fresh variable in that range. This loses correlations but preserves every possible result.
* For a constant nonzero divisor, introduce a quotient and remainder using the B5 identity and remainder interval. Check the requested result's width. A variable divisor needs a complete finite split or another proved rule.
* For `min`, `max`, a conditional or a short circuit, split on the actual guard. Test every reachable arm. Charge only work on the evaluated path, taking the worst path for reservation.
* For text, compound values and other intrinsics, the structural rules in B4, B5 and C2 determine shape and cost. If a result property depends on an unsupported relation, use a conservative schema bound, an exhaustive finite subproof or refuse. Floating-point arithmetic cannot borrow an integer identity.

The current proof checker does not split on a conditional or a short circuit. See [Proving a guarded operation](#proving-a-guarded-operation).

A solver may search for weights or counterexamples. The checker verifies the supplied arithmetic independently. A timeout, an unsupported theory or a bare `unsat` string supplies no derivation.

## D3. Checking expressions and graph edges

The checker visits each graph in ownership postorder. Within a graph it propagates facts from the start along every edge and computes future costs in reverse topological order. An invariant at a join is a proposed common consequence. It never becomes a premise until all predecessors have established it. Use the same rule for the first visit to a loop and a separate induction step for later visits.

| Construct | What the checker must establish |
| --- | --- |
| Literal or field read | The declared type, exact identity of the binding, permitted scope and disclosure level |
| Record or tuple | All fields or positions are present exactly once. Each component fits its declared domain and the aggregate fits both byte limits |
| Update | Each expression uses the entry snapshot. Only the successful edge introduces the new bindings |
| Choice | The first true guard determines the arm. Each later arm assumes the earlier guards were false. The final fallback covers the remainder |
| Call or observation | Check the complete grant tuple, arguments, result and error schemas, ticket consumption and all timeout and revocation paths |
| Error edge | Discard uncommitted updates. Route only the error classes allowed by B8. Preserve hard stops through every ancestor |
| Return | Prove the graph's declared result on this path. Every ticket is consumed, revoked or transferred under the applicable rule |

An expression that can fault needs a typed fault edge with its own resource bound. If the proof claims a total result, it must additionally exclude every such fault. For example, `get(xs,i)` always returns an Option for a valid list and integer index. To prove it yields `Some`, establish both `0 ≤ i` and `i < len(xs)`. A default value can handle None but cannot prove an index was valid.

### List expressions

For a list of length `n`, choose an arbitrary `j` with `0 ≤ j < n`. Bind `x` to the element schema at that index. Check the body once, including any exceptional exit. A map returns exactly `n` results. A filter returns between zero and `n` elements satisfying the predicate. Preserve the stable subsequence order. An `all` result of true establishes the predicate for every element. An `exists` result of true establishes it for at least one. For `exists_one`, track the count saturated at two. Never assume a witness exists on the empty list.

For a right fold, `k` counts the elements already processed from the right. An invariant `I(k,a)` describes the accumulator. The checker requires all three implications.

```text
0 ≤ n ≤ N                         ⇒ I(0,seed)
I(k,a) ∧ 0 ≤ k < n ∧ x ∈ element  ⇒ I(k+1,body(x,a))
I(n,a)                             ⇒ result(a)
```

Each line is under the enclosing type and length facts. The middle line concerns the next element at index `n−1−k`. Charge the seed and list once, then bound the cost and size at every intermediate step. If the body can fault, additionally check the corresponding fault exit before applying the success implication.

To sum at most 100 scores in `0..100`, take `0 ≤ a ≤ 100k`. The seed is zero. Adding one score puts the next accumulator in `0..100(k+1)`. The final upper bound is 10,000. This proof works even if a filter removed every row.

## D4. Counted loops

A Velvet loop runs its body before testing the result. A loop with `max=1` therefore executes once, even when the initial carry would already pass the test.

Let `R` be the positive ceiling. Let `I(k,c)` hold at the head of the body after `k` successful, nonterminating iterations. Let `J(k,c)` describe the carry returned by the body after its kth success. The distinction matters. The last returned carry may be valid as a result and invalid as the input to another iteration.

| Obligation | Premise | Conclusion |
| --- | --- | --- |
| Entry | Authorized input and successful initialization | `I(0,init)` |
| Body | `I(k,c)` and `0 ≤ k < R` | The body admits c. Every success c′ establishes `J(k+1,c′)` |
| Stop | `J(j,c′)`, `1 ≤ j ≤ R` and a true test | The success postcondition, including at j = R |
| Continue | `J(j,c′)`, `1 ≤ j < R` and a false test | `I(j,c′)` |
| Exhaust | `J(R,c′)` and a false test | The authorized exhaustion result or the ordinary `LoopLimit` edge |
| Fault | Initialization, body, test or exit fails | The corresponding B6–B8 exit with reservations intact |

Spend one iteration before entering the body. On a continuation the natural rank `R−k` falls by exactly one. The body cannot replenish this counter. Its own loops, retries and adapters require independent bounds. This proves at most R invocations even if no business condition ever becomes true.

**A useful distinction.** In B12 the initial job has `i=0`, eight decisions and `approved=false`. A suitable head invariant is `i=k`, `k<8`, `approved=false` and the original eight decisions. The body reads decision k and produces `i=k+1` with that decision in `approved`. A true eighth decision succeeds. Eight denials return false under the explicit exhaustion grant. Neither path reads index eight. If the input allowed `i=1`, the entry proof would fail even though the fallback in `or_default` could hide the extra read.

```mermaid
flowchart TD
    A["Start with k = 0"] --> B["Spend one iteration<br/>then run the body"]
    B --> C{"Test the returned carry"}
    C -->|True| D["Success, including on the last round"]
    C -->|False| E{"Another iteration available?"}
    E -->|Yes| B
    E -->|No| F{"Return mode?"}
    F -->|Yes| G["Return the last carry"]
    F -->|No| H["LoopLimit in fail mode"]
```

This diagram shows the success and exhaustion paths of an admitted loop. A return mode without its grant fails admission. It cannot fall back to fail mode. A body fault follows its error edge immediately.

## D5. Maps and out-of-order results

Prove the processor once with an arbitrary legal input. The processor gets no parent slots. An index may affect the selected input, so check the selector for every `0 ≤ index < n`. When `n=0`, the processor has no invocations. Source and finalization costs still apply.

Let `n` be the actual source length, `N` its declared maximum, `m` the number of processor units and `w[j]` the number of original items in unit j. Without batching, m equals n and every weight is one. With batching, prove the following facts from B7's greedy construction.

```text
0 ≤ m ≤ n ≤ N
1 ≤ w[j] ≤ batch_limit                   for 0 ≤ j < m
prefix(0) = 0
prefix(j+1) = prefix(j) + w[j]
prefix(m) = n
```

Each successful append consumes the next unassigned item. Flushing a batch preserves that order and never duplicates its pending item. An oversized first item takes the data-failure edge. A byte limit can leave every batch with one item. Never use `ceil(n / batch_limit)` as an upper bound on m without proving that every nonfinal batch is full.

### Induction over the committed prefix

After retiring `p` units, the committed results correspond exactly to ordinals `0..p−1`. Let `F` be the sum of the weights of their declared failures. Initially both are zero. Retiring p extends the prefix by its next result and adds either zero or `w[p]` to F. Thus `0 ≤ F ≤ prefix(p) ≤ n` at every boundary. Test the B7 limits after each extension, before publishing success. In this section the actual length is lowercase n. Fail if `F > tol_cnt` or `100·F > tol_pct·n`. Never use the declared maximum as the denominator. Hard faults never contribute to F.

A completion may fill only its own reserved slot. Use three disjoint sets of ordinals for unlaunched, live and completed-but-uncommitted units outside the prefix. Together with the prefix they partition the m units. Each launch moves the least unlaunched ordinal to live. Otherwise two later units could fill a two-slot window before unit zero starts, preventing any retirement. Completion moves it to its slot. Ordered retirement advances p by one. Repeated or stale completions cannot make another move. On cancellation put discarded units in a separate disposed set and transfer remaining liabilities to the reserved cleanup ledger without turning them into committed results.

Let `u` and `v` be the live and waiting counts, `C` the allowed concurrency and `W` the reserved reorder capacity. Require `W ≥ 1` whenever the Map can have a nonempty input. Before launching `a` units, require `0 ≤ a ≤ m−p−u−v` and both `u+a ≤ C` and `u+v+a ≤ W`. Require `0 ≤ b ≤ u+a` and `0 ≤ c ≤ v+b`. Retire only the consecutive ready prefix and stop at the first failure that ends the Map. For b completions and c ordered retirements the next pair is `(u+a−b,v+b−c)`. The sum cannot exceed W. If unit zero stalls and all later slots fill, dispatch stops. The checker must still reserve independent control and cancellation space. A count proof alone cannot establish identity or order, which is why the partition invariant is also required.

### What can happen in parallel

The work bound uses m invocations even when only C can run together. The active worker bound is `min(m,C,W)`. In the worst case, assume a full result buffer for every reserved position, in addition to worker scratch and any collected prefix. Retention after a worker finishes needs its own bound until disposal. Use C2 for join construction. A lower realized concurrency cannot justify a smaller static reservation unless the host enforces that lower bound as a ceiling.

## D6. Accounting for the entire run

Compute resource bounds in checked natural arithmetic. The equations below apply independently to each additive component. A term includes all local B9 and C2 charges on the path it covers. An omitted charge must have a checked zero bound. Reject an unavailable primitive price or a missing platform row.

| Region | Conservative additive bound |
| --- | --- |
| Sequence | Sum the two bounds |
| Choice | Sum the guards and take the largest arm bound for this component |
| Fork | Argument preparation + sum of all branches + join + cancellation |
| Loop | Initialization + R × (body + test + iteration commit) + maximum exit cost |
| Map | Read + N × (select + batch processing per item) + M × (processor + per-unit scheduling + ordered sink write) + finalize + maximum exit cost |
| Retry | Preparation + S × (attempt + heartbeat allowance + delay + reconciliation) + maximum exit cost |

Here `M` bounds m, conservatively N. `S = 1 + sum(retry.max) + max_waits`. Include source or batch initialization once. Charge the possible second insertion attempt after flushing a batch. Include both success and failure cleanup in the relevant maxima. Prefixes spent before a failure are never refunded. A path that can terminate early still reserves the largest permitted prefix and its stopping cost. A branch bound may be used only after all exceptional exits have a bound.

For simultaneous resources use live ranges. A sequential loop can reuse scratch only after proving the previous iteration released it. If up to h bytes of liability survive each iteration, add R·h. For nested Maps multiply the outer active count by the **full** inner peak, add parent data, ordered buffers, retained outputs, join construction and any workers outside that subtree. Two levels with 100 and 200 active processors can require 20,000 leaf workers. A shared pool of 10,000 needs a separately proved scheduling bound with guaranteed progress or the deployment fails. An ancestor waiting on a child cannot consume the last slot needed by that child.

### Recovery and progress

Let H be the maximum number of restarts, E the ingress ceiling and L a bound on the number of ordinary journal rows, including all ordinary event reactions and excluding the start, recovery and stop records. Allow at most T extra rows per recovery, covering transfers, cuts and reconciliation. Reserve `1 + L + H·T` plus the stop rows. The first term counts the start exactly once. Bound replay reads conservatively by H times the maximum complete journal byte length and charge each validation pass. Never append the replayed history as fresh actions. Charge each recovery attempt before reading it, including failed attempts before ownership transfer. Preserve the stop reserve, all prior charges and all ticket revocations. Never issue replacement tickets during replay. Rerunning an interrupted pure computation consumes additional bounded work. A recovery that can restart an entire local computation must budget that whole computation per attempt.

A proof of the row bound must count all possible dispatches, callbacks, heartbeats, wakes, failed sends, stale-event handling after ingestion and terminal transactions. Event attempts outside the run belong to the isolated ingress contract. The compiler checks that either the complete bound fits or a separately specified mandatory cutoff reserves an unconditional hard-stop path. A cutoff cannot certify normal completion or excuse a statically underfunded success path.

Structural induction bounds local work. The remaining row allowance bounds durable transitions, with the C3 convention that a terminal has rank zero. A suspension is not a free transition. For each blocked state require a finite wake, effective expiry or supervisor stop. The proof assumes fair processing of those events. It cannot make an unavailable provider respond.

### Evidence for effects

The source proof relies on the platform preserving the partition, reservation, single-use ticket and replay rules. A platform must supply reviewed transition contracts for launch, completion, ordered retirement, cancellation, reserve, release, suspension, recovery and publication. For each contract the checker verifies the applicable predecessor conditions, successor invariants and charges on every outcome. In particular, the proof must cover a lost acknowledgment after publication and a crash between intent and handoff. No arithmetic proof can grant a capability, fence a remote service or validate an untrusted contract. Missing evidence blocks deployment even when the local program proof succeeds.

## D7. Certificates and checking limits

A portable certificate uses C1 wire values. Its two tables contain **suggested invariants** and **arithmetic witnesses**. Neither table lists control-flow edges. The program determines those edges. Every index is zero based.

```text
certificate = ["symbolic","affine1",invariants:invariant*,proofs:proof*]
invariant   = [site:address,point:S,vars:S*,rows:row*]
address     = [graph:N,node:N,expression:N]
row         = I*
proof       = [goal:N,scale:N,weights:weight*]
weight      = [premise:N,multiplier:N]
```

Number graphs and nodes in declaration order within their enclosing scope. Expression zero denotes the node as a whole. Number expression roots and their descendants from one in source field order, visiting each operator before its operands, left to right. Use the B5 normalized tree. Constants are checked first in declaration order, using their inferred types and the same expression rules. They cannot refer to a graph or require a graph invariant.

The allowed points are `entry` for a join, `head` and `returned` for D4, and `acc` for a fold. An omitted annotation adds no facts. A supplied row must be proved at every incoming edge, including the base and preservation cases of an induction. An annotation may never assume its own initialization. Sort addresses lexicographically by their three numeric components. Break ties by point in unsigned ASCII order. Reject duplicate, unused or inapplicable annotations.

Variable names are the in-scope B5 paths plus the proof-only names `$k` for the induction index, `$n` for input length and `$r` for the declared iteration ceiling. Within a loop invariant `carry` names the carry at that point. Within a fold invariant `a` names the accumulator. A suffix `#len` selects list length or byte count as appropriate. Require distinct variables in ASCII order. Each row contains a signed i64 constant followed by exactly one signed i64 coefficient per listed variable. A row may mention only integer quantities in scope. Interpret the row as in D2. For example, with variables `["$k","carry.i"]` the two rows `[0,1,-1]` and `[0,-1,1]` assert equality.

### Reconstructing the obligations

The checker uses a **pinned generator** identified by C1's checker ID. The registry must fix its version, case splits, normalization rules, ordering, refusal precedence and byte-exact test vectors. Two tools claiming this same ID must derive identical obligations. A tool that lacks this generator refuses its evidence. This allows different compilers to share a checker without relying on a compiler's internal names.

1. Rebuild the typed program in B10 phase order. Defer each proof-dependent decision until its evidence has been checked. Generate the structural obligations in D1–D6. Each rule accounts for every applicable exit, including zero lengths and failures. The checker must discharge tag, ownership, scope, authority and shape obligations directly. An affine row cannot certify one of those properties.
2. For each remaining affine implication, form the ordered pair `[premises,goal]` using a shared variable order. Introduce fresh temporaries by normalized expression number, then local result position. Qualify names with the invocation site to avoid collisions. Sort names by their ASCII bytes and represent rows in the resulting order. Keep the constant first. Sort premise rows lexicographically by signed numeric entries and remove exact duplicates. A proof may not introduce fresh premises. Each premise must be an entry fact, a branch assumption or a previously established consequence in this scope. Reject self-support and mutual cycles. An induction rule may assume its own invariant only after proving the base case. For every continuation it must establish the invariant at a strictly smaller remaining rank. The checker rejects cycles in all other proof dependencies. Intermediate arithmetic must fit i128 and final row coefficients must fit i64. Reject overflow even while normalizing strict comparisons.
3. Number obligations consecutively by graph, node, expression, proof point and rule in the pinned generator's order. These numbers identify goals, never premises of other proofs. A premise index is local to the current obligation. Include each case. The generator fixes any impossibility obligation as the constant goal −1 before reading weights. It may prune the case only after verifying the contradiction. Proof entries must cover exactly this sequence, in order. Missing entries, trailing entries and duplicate IDs fail. Treat a proof for another plan as untrusted input and recompute every obligation against this plan.
4. For each proof use D2. Premise indices increase strictly. Each multiplier and scale lies in 1..4,294,967,295. A missing weight means zero. Check signed 128-bit products and partial differences in increasing premise order. Overflow, a nonzero variable residual or a negative constant residual rejects the proof. A constant tautology needs no weights.

The affine rule is intentionally incomplete. For example, an implication that requires reasoning about parity may have no such witness. Split a finite domain with a checked rule or reject it. A checker must not turn an unsuccessful search into a successful proof.

### Verification fuel

Cap a certificate at 16,777,216 bytes, 65,536 invariant entries, 65,536 goals, 256 premises per goal and 256 rows per invariant. The 64-variable limit applies separately to each goal and each invariant entry. Check the C1 caps too. Reject oversized framing before allocation. No recursive imports, user rewrite programs or solver invocations occur inside the arithmetic kernel.

Start with the source, manifest and certificate byte lengths. Add the C3 unsimplified grammar count, one per emitted structural rule instance, one per invariant coefficient including constants, and the following charge per arithmetic goal. Let v be the number of variables, p the number of distinct premises and t the number of supplied nonzero weights.

```text
1 + (v+1) × (1+p+t)
```

Count each split case and generated successor rule exactly once as a structural instance. Generate one summary per static site. Use proved closed bounds for sums over repeated bodies, or charge each enumerated term separately before generating it. Check remaining fuel before expanding a rule. Apply these caps to intermediate rows before deduplication. The generator must supply a finite physical cost envelope for sorting, normalization, comparisons and temporary memory. Missing limits, exhaustion or an unsupported rule yield `E_UNPROVED`. A small final certificate cannot excuse unbounded generation work.

For fixed code, fixed invariants and a fixed split tree, checking the affine witnesses takes at most a constant times the sum of these charges. Enlarging a Map changes numeric bounds. It does not add one obligation per item. Additional branches, larger schemas, deeper nesting and extra splits can all increase proof size. There is no general claim that finding a proof is cheap.

### A witness you can check by hand

Take the variables in the order i, k. The first row below means `k−i ≥ 0`. The second means `7−k ≥ 0`. Suppose these are the only premises for goal zero.

```text
premises    [[0,-1,1],[7,0,-1]]
goal        [7,-1,0]
proof       [0,1,[[0,1],[1,1]]]
```

The two weighted rows add to exactly the goal. The residual is zero in all three columns. Changing the goal constant to 6 leaves −1 in the constant column and fails. An actual counterexample is `i=k=7`. This proof covers the upper bound alone. An implementation that skipped the lower bound could still accept a negative index.

## D8. A million records

Take the workflow in B12. The source contains one Map, one counted loop per job and one final fold. The input schema gives each job eight decisions, an initial index of zero and an initial approval flag of false.

| Quantity | Reason | Maximum |
| --- | --- | ---: |
| Processor invocations | One invocation per unbatched item | 1,000,000 |
| Simultaneously active processors | Subject to host and window capacity | 10,000 |
| Loop-body visits | 1,000,000 × 8 | 8,000,000 |
| Fold iterations | One per returned Boolean on success | 1,000,000 |
| Combined iterations | Body visits plus fold iterations | 9,000,000 |
| Successful returned count | Add at most one per Boolean | 1,000,000 |

Suppose the first job returns true on its first decision and the second job returns false after eight. Their combined body cost is nine visits. Their results are `[true,false]`, even if the second finishes first. The right fold in B5 starts at the end of that list. It visits false, then true, and returns 1. On an empty input the fold returns its seed, 0.

The nine-million bound covers **two kinds of iteration**. It says nothing about whether the workflow fits a 600-second deadline or a particular arena. A checker still has to price expression evaluation, serialization, barriers, work queues, failures and recovery. In particular, a proof of bounded fan-out does not promise a million simultaneous requests.

### Why the rules work

Assume the input and trusted contracts satisfy C1, the generated obligations faithfully cover B and C, and the platform implements its declared transitions. Each accepted affine witness proves its implication by nonnegative addition. Induction on the expression tree then establishes the local type and range claims. Induction on the number of completed body visits or consumed elements establishes the loop and fold summaries. The ordinal partition and prefix induction lift the processor result to the Map. Finally, induction over the acyclic ownership and control graphs composes these summaries with their resource bounds. Recovery consumes a separate allowance and cannot reset any of the ranks.

This argument is conditional on the generator and transition contracts. A defective generator could omit an exit. A service might break a fence. Neither failure can be ruled out by testing the arithmetic kernel alone. Keep the generator, contract evidence and execution implementation within the verification boundary.

# Part C · Portable assurance and interchange

A Velvet tool needs three things before it can decide whether to run a workflow. It needs the exact program and its authority (C1), the resources the run can consume (C2), and evidence checked under one proof profile (C3). C4 and C5 specify what survives a lost response or a crash. C6 defines what may be learned from a run. C7 works through a complete small proof.

## C1. Portable manifest and data

The host must explicitly select `VL1.2`. Edition 1.6 programs use the formats in [E9](#e9-what-the-host-and-the-records-need). The major source marker stays `wf v=1`. The manifest pins the grammar edition, including the 1.2 collection methods and conditionals. Reject mismatched versions. Never upgrade an older artifact implicitly. Apply Parts B and C together, with C taking precedence on the matters it specializes. The symbolic profile also requires Part D. Compact byte formats are unchanged.

### Encoding a value

The canonical encoding `W` begins each value with a one-byte tag. Use big-endian order for all fixed-width numbers and unsigned 32-bit lengths and counts. Decode exactly one value and reject trailing bytes.

| Hex | Following bytes |
| --- | --- |
| 00, 01, 02, 03 | Null, false, true, Unit respectively. No payload |
| 04 | i64 two's complement Int |
| 05 | finite binary64 bits, reject negative zero |
| 06 | i64 UTC seconds after 1970-01-01 within B6 Instant range |
| 07, 08 | byte length then strict UTF-8 Text or raw Bytes respectively |
| 09, 0a | count then that many W values for List or nonempty Tuple |
| 0b | count then pairs of W Text key and W value for Record. Keys are B2 identifiers in strictly increasing unsigned byte order |
| 0c | W Text identifier then W payload for Variant |
| 0d, 0e, 0f, 10 | None with no payload, Some, Ok, Err respectively. The last three carry one W value |
| 11 | unsigned 64-bit administrative natural, forbidden inside workflow data |

Reject padding, references, alternative tags and replacement decoding. Keep the exact Unicode scalar sequence of every text value. Parse external dates under B6 before encoding them.

Count the root at depth one. Reject depth above 64, more than 16,777,216 tagged values including keys, or more than 268,435,456 bytes in an object. Before allocating, reject a count that cannot fit in the remaining bytes even with minimum-size members.

For example, `0b 00 00 00 00` encodes an empty record. Its wire length is five bytes. Its B4 logical size is zero. Both measurements matter.

### Reading the layouts

- Brackets denote a `W` List in the exact order shown. A trailing `*` on a type denotes a List of zero or more elements in that position. An empty List still occupies the position.
- Quoted words denote Text. `N` is an administrative natural, `I` an Int, `B` a Bool, `S` Text, `D` Bytes and `ID` a Text satisfying the B2 identifier rules.
- Sort named tables strictly by their first ID. Sort text sets strictly by unsigned UTF-8 payload bytes, excluding tags and lengths. For example, `AB` precedes `B`. Compare sites by ASCII graph name then node name. Compare permission pairs by site then kind.
- Reject duplicate set elements, duplicate table keys, missing positions and extensions.

### Binding a program to a host

```text
manifest = ["VL1.2",tenant:ID,deployment:ID,source:D,checker:ID,
            profile:S,types:type_row*,root:ID,post:ID,grants:grant*,
            observe:permission*,errors:S*,returns:site*,limits:N*,platform:ID]
type_row = [name:ID,shape,level:S]
permission = [site,kind:ID]
site     = [graph:ID,node:ID]
grant    = [name:ID,revision:ID,role:S,mode:S,origin:S,methods:S*,
            credential:ID,caps:ID*,arg:ID,result:ID,mutates:B,
            dedup:B,fence:B,retention:N,heartbeat_count:N,
            heartbeat_bytes:N,heartbeat_gap:N,contract:ID,sites:site*]
```

The `source` field contains the exact `.vl` bytes. The host receives and pins the entire manifest through a trusted channel. Its immutable registry binds tenant, deployment, checker, platform and contract revisions to reviewed implementations, resource envelopes and authenticated endpoints. Changing a binding requires a new deployment. Never reuse an identity for changed semantics.

Reject a registry mismatch, missing authority, revoked grant or agent-supplied replacement before dispatch. Revocation overrides a cached match. Tools comparing admission decisions must have identical trust decisions and availability. A manifest can name a credential alias. It must never contain a credential or ticket.

The `root` and `post` IDs name the input and successful output types of the root graph. The postcondition is membership in the output type, including its refinements. A stricter business rule requires a host-approved pinned source. Set `profile` to `finite`, `inductive` or `symbolic` as described in C3.

### Declaring types

The `types` table gives each type a name, one of the following shapes and a level. Each `T` references a type ID. The `fields` and `arms` tables contain pairs `[ID,T]`.

```text
["unit"] ["null"] ["bool"] ["bool_is",B] ["float"] ["int",lo:I,hi:I]
["instant",lo:Instant,hi:Instant] ["text",lo:N,hi:N] ["bytes",lo:N,hi:N]
["labels",values:S*] ["record",fields] ["tuple",T*]
["list",lo:N,hi:N,T] ["option",T] ["result",T,T] ["variant",arms]
```

Check every type, even if unused. Expand references without cycles under the B4 limits. Require nonempty domains and valid primitive bounds with `lo ≤ hi`. Lengths fit `u32`. Expanded values must fit all `W` limits. Check arithmetic on maxima even when records have zero logical size.

- `bool_is` admits only the indicated Boolean. Label alternatives use the B4 nonempty alphabet and ASCII ordering.
- A record, tuple or variant has at most 64 members. A tuple or variant must have at least one. In `result` the first type describes success and the second failure.
- All record fields are required. Before intersecting constraints, represent an optional field by a required Option slot. Absence becomes `None`. An explicit null can only become `Some(Null)`. An impossible payload leaves only `None`. A presence requirement permits only `Some`.
- Use `public`, `derived` or `secret` for `level`. Join the enclosing level down each path. Observing an aggregate as a whole includes the sensitivity of every protected child. C6 limits which types can cross public boundaries.

### Checking grants at a call site

The `grants` table names adapter aliases. Each grant must name at least one site, and the operation at each site must match. Check the entire tuple `(site, name, revision, role, mode, method, credential, caps, contract)` against one grant. Never combine grants. Use different aliases for different contracts. An extra grant cannot trigger an implicit call.

Require the exact role, mode, credential and capability set. Check method membership for HTTP, validate request and response schemas, and resolve credential aliases only in the adapter. Both `methods` and `caps` are sets.

| Role | Mode | Schema requirements |
| --- | --- | --- |
| `http` | `req` | Argument record contains `body`, `hdr`, `path` and `qry`. Require a nonempty B8 origin and nonempty B2 verb set. Use credential `none` if absent. |
| `task` | `req`, `sync` or `token` | Check the registered argument and result types. |
| `reader` | `req` | Result describes the complete bounded snapshot list. |
| `writer` | `req` | Argument describes the ordered list of processed units. Result describes the receipt. |
| `report` | `req` | Result is Unit. |

Every non-HTTP grant has empty origin and methods and credential `none`. The immutable registry supplies the reviewed contract relation and finite limits. A contract fixes wire conversion, path restrictions, permitted errors, public response behavior, cleanup and resource bounds. Include delivery delay ceiling `d` in seconds, cleanup and lookup work, byte ceilings for requests, responses and metadata, per-attempt work, resource row IDs and C6 evidence. Use `N` for numeric maxima.

A positive `heartbeat_count` requires a positive minimum gap in seconds and a positive maximum payload size in bytes. A zero count requires both to be zero. An attempt with `hb=none` disables heartbeats. Otherwise require a positive per-attempt count and `0 < gap < hb < to` in seconds. Measure the first gap from dispatch and later gaps from the last accepted heartbeat. C4 defines fencing, deduplication and retention in seconds.

### Permissions and errors

The `observe` set authorizes B6 observations at specific sites. The `returns` set names loop sites allowed to return on exhaustion. The `errors` set adds named B8 `CODE` tokens disjoint from built-ins and hard faults.

Encode a public error as a `W` record in `cause`, `class`, `code` order. The cause is public Text of at most 256 UTF-8 bytes. The class is a B2 ID, initially `ordinary` until a handler classifies it. The code is one named B8 code or one numeric status from 100 through 599, at most 64 bytes. Ranges and wildcards can select errors but cannot be emitted. A `fail` expression may emit only an ordinary code in the public contract. Reject reserved hard faults and out-of-contract text before publication.

### Resource vector

The positions of `limits` are fixed. All twenty entries are mandatory. Zero disables the corresponding resource. Intersect each ceiling with Part B and trusted host limits. Check source declarations even on untaken paths.

| Position | Limit | Position | Limit |
| --- | --- | --- | --- |
| 1 | Source bytes | 11 | Child runs |
| 2 | Verification fuel | 12 | Adapter operations |
| 3 | Run work | 13 | Cumulative output wire bytes |
| 4 | Logical value bytes | 14 | Loop ceiling |
| 5 | Physical arena bytes | 15 | Root seconds |
| 6 | Lanes | 16 | Recoveries |
| 7 | Outstanding slots | 17 | Lookups per intent |
| 8 | Journal rows | 18 | Cleanup seconds |
| 9 | Journal bytes | 19 | Cleanup work |
| 10 | Physical sends | 20 | Ingress events |

## C2. Reference costs and capacity

The portable meter counts abstract work. Each deployment must also show that its implementation fits the physical limits. Neither measure predicts CPU seconds.

Use C1 vector order and inclusive bounds. Compute in mathematical naturals. Reject a charge or reservation if any intermediate exceeds `2⁶⁴−1`, even a product divided later. The comparisons in B7 use widened exact intermediates. Before activation, reserve separate cleanup work, cleanup seconds, ledger slots and a terminal record. Ordinary actions cannot spend those reserves.

### Charging one operation

Write `W(v)` for the byte length of the canonical encoding, including tags, keys, counts and payloads. For a domain use the largest permitted length. For a primitive, let `L` be the sum of the wire lengths of the direct operands and output. Count repeated operands separately, omitting unevaluated arms. Exclude physical scratch space.

Charge a completed operation using its actual values. A fault costs the operands already evaluated plus a Unit result under the same formula. Static admission must bound every outcome, including faults.

| Event | Reference work, additive |
| --- | --- |
| Read, copy, validate, decode, encode or persist a complete object | 1 + W(object) per pass. On framed raw bytes use actual length in place of W |
| One visit to a node, transition, iteration, invocation, dispatch, delivery, timer, cancellation, cleanup, resume or reservation | 1 each, plus all object passes and primitive charges |
| One expression constructor, literal, projection, operator or intrinsic | 1 + L plus any surcharge below. Subexpressions are separate |
| unique on n elements of maximum wire width w | Add n·(n−1)/2 · (1+2w), zero for n below two |
| glob or split on strings of p and q UTF-8 bytes | Add (p+1)·(q+1) |
| contains over n elements of maximum width w and query width t | Add n·(1+w+t) |
| map, filter, fold, range or partition | Add one iteration charge per visited or generated element, plus every body evaluation and construction |
| Adapter call, lookup or fence | One dispatch and the pinned contract work ceiling per call, plus input, output and journal passes |

Charge an iteration only once, including when the table describes it under a collection operation. Charge the body as a subexpression on every invocation. Short circuits consume only the evaluated prefix. An administrative record costs one pass on construction, one on durable write and one per recovery read. Debit replay work again from the remaining recovery allocation.

Arithmetic and bounded scalar comparison are covered by the operator price. For other primitives require a checked implementation bound for the stated cost. If linear work is insufficient, prove a finite platform surcharge or refuse the target. Charge that surcharge only to the physical envelope.

### Reserving the worst case

Sum child and parent expression charges. For a short circuit reserve the left side plus the most expensive reachable continuation. For a fold of length at most `n`, prove a size bound `S(0)` for the seed and `S(i+1)` for every step from `S(i)`. Sum per-index costs through `n`. Bound all intermediates. For example, doubling a one-byte payload ten times creates 1,024 bytes even if the caller returns a single Boolean.

Apply B9 to branches and nested graphs. Check types and authority even in unreachable syntax. Include retained inputs and outputs over their full lifetimes.

- For sequential regions `A` then `B`, reserve `max(peak A, retained A + peak B)`. Count shared allocations once only with an alias proof.
- For a fork, add live parent data to `max(sum of concurrent branch peaks, sum of retained results + peak of join construction)`. Include join scratch and output while inputs are held. Two 1,000-byte results copied into a 2,000-byte result need 4,000 bytes before overhead. Sum simultaneous peaks unless exclusion is proved.
- For an ordered Map, reserve the committed prefix separately from the reorder window. Hold each slot from before launch until ordered retirement or transfer to a fenced cleanup slot. A full window blocks new launches.

### Pricing a platform

The platform ID pins immutable registry bytes with the following layout.

```text
platform = [revision:ID,alignment:N,header:N,base:N,rows:row*]
row      = [operation:ID,fixed:N,per_byte:N,per_pair:N,extra_work:N]
```

Require positive alignment and a named table covering every used primitive, frame, object, queue, stack, adapter buffer and journal allocation class. Each operation ID is the unique lowercase operation name in the pinned registry. The registry maps instructions and storage classes to rows. Reject missing or ambiguous mappings.

Let `b` be the maximum combined width of direct operands and result before scratch. Use the following physical reservation.

```text
round_up(x,a) = a × ceil(x/a)
reserved      = round_up(header + fixed + per_byte × b + per_pair × b², alignment)
```

Retained objects use their own rows. Add `base` once per run and `extra_work` per operation in the physical work bound. Both reference and physical work must fit the run work limit. Require a reviewed upper-bound witness covering stack, runtime metadata, hidden copies and external buffers. Zero logical size does not imply zero allocation. Refuse an unbounded service or unproved coverage. A smaller platform may reject the same input.

Bound ingress events, accepted heartbeats, lookups, retries, journal rows, queued responses, restores and elapsed lifetimes independently. Reject invalid or duplicate traffic through an isolated bounded ingress gate before it consumes run capacity. Exceeding a valid event quota invokes the reserved hard stop. Charge the full bounded journal prefix for every allowed recovery. Durably spend a separate supervisor allowance before each attempt. Failure or a crash during restore cannot refund it. A deadline limits eligibility but cannot make an unavailable machine progress.

## C3. Portable proof decisions

Two checkers must agree on the validity of the same evidence under the same profile and trusted bindings. They may use different methods to discover that evidence. No discovery method allows the checker to skip an obligation.

| Profile | What the checker verifies | Rules |
| --- | --- | --- |
| `finite` | Every input of a small pure program | Mandatory reference subset below |
| `inductive` | Every reachable typed history up to a certified bound | History rules below |
| `symbolic` | A derivation under the symbolic proof rules | Part D |

Reject an unsupported profile with `E_PROFILE`. Never reinterpret a certificate under another profile. An unchecked solver answer cannot certify a program. A wall-clock timeout cannot establish a semantic counterexample. Return `E_UNPROVED` for inconclusive, unavailable or over-budget evidence under a supported profile.

### Finite programs

Use the certificate `["finite",rows:N]`. The program must have one graph containing a single `succeed` node. It has no constants, calls, effects, context, constructors or variables. The input is a public flat Record of Bool or bounded Int fields. The output is a public Bool or bounded Int. Permit only input field references, Bool and Int literals, B5 Boolean and integer operators, comparisons and parentheses. Apply B2–B5, including static typing of skipped operands.

1. Recompute the Cartesian product of the field domains. Reject an empty domain, a row count mismatch or more than 65,536 rows before enumeration. The empty record contributes one row.
2. Enumerate fields in ASCII order with the last field varying fastest. Visit `false` before `true` and integers in ascending order.
3. Evaluate every row using mathematical intermediates and B5 checks after each operation. Refuse the first fault, range failure or postcondition violation. No dynamic fault is admissible in this subset.
4. Take the componentwise maximum C2 run bound across rows. C7 shows why the same input field read twice must have the same value.

Fuel starts with the sum of the source, manifest and certificate byte lengths. Add one per checked syntax node, one per row and one per expression node actually evaluated on that row. Count one syntax node for each workflow header, graph, node declaration, literal, reference including its full path, and operator. Parentheses add none. This abstract fuel is separate from parser and machine limits.

### Inductive histories

Use the certificate `["inductive",K:N]` where `1 ≤ K ≤ journal row ceiling`. Count the start object and the terminal row. A certificate supplies the bound alone. It cannot embed the history or a mask of itself, or choose which transitions to consider. The checker derives transitions from Parts B and C.

**Base case.** Begin with every schema-valid authorized input under the trusted manifest. Reject an empty initial domain. Check all B10 obligations, resource reservations and C6 assumptions independently. Consider only reachable typed histories. A nonterminal prefix of `r` committed objects requires `r < K` and has rank `K−r`. A terminal has rank zero.

**Step.** Generate all enabled transitions, including every permitted scheduler choice, failure, timer, cancellation, expiration, revocation, ambiguous acknowledgement, crash and bounded restoration. Treat an event cut as one atomic batch. Every transition appends at least one object. Waiting without a committed observation consumes no transition. Include a wake, deadline or supervisor stop for each blocked state. Reject silent polling or a nonterminal state with no legal successor.

**Preservation.** Check B3–B11 and C1–C6 invariants at every reachable prefix. Require each successor to precharge its costs, preserve the invariants, lower the rank strictly and satisfy `r′ ≤ K`. Reserve the largest permitted stopping transaction. The last available row may only close the run. Bound ingress independently. A terminal has the specified outcome, no successors and no remaining untransferred obligations.

**Traversal.** Enumerate schema members by encoded length then unsigned wire order. Skip malformed strings. Sort transitions the same way by their encoded appended row sequence. Visit histories breadth first. Include every permitted finite typed observation under the pinned contracts. Never assume independent external successes. Stop at the first violation or exhausted fuel.

A trusted fresh run ID may be an opaque symbol until inspected. An inspection requires every permitted concrete value. Merge opaque cases only when they agree in all inspected fields, lengths, equality relations, eligibility, charges, public behavior up to consistent renaming and successor classes. Preserve the reference fuel calculation even after merging.

**Fuel.** Add source, manifest and certificate byte lengths, one per B2 syntax node, `1 + W(input)` per initial value and `1 + appended wire bytes` per legal transition, including terminal transitions. Count every reachable prefix separately. Count each named production in the unsimplified B2 derivation once, including `start`, `header` and inlined rules. Count each named terminal. Exclude anonymous literal tokens.

For both finite and inductive checks, charge all three artifacts individually even though the manifest embeds the source. A checker may saturate the calculation at `fuel + 1`. Part D specifies the symbolic profile's proof rules and accounting.

**Example.** With `K=5`, start alone gives rank four. A two-row reaction leaves three committed objects and rank two. A two-row terminal transaction fits. A two-row nonterminal transaction fails because no row remains to close the run. Check both if both are enabled.

Rank descent proves finitely many committed transitions. Progress additionally requires fair delivery of a deadline or supervisor stop. Business success and machine availability remain separate questions. Declaring a Map bound alone cannot certify distributed execution. Compact execution remains separate.

## C4. Effects, retries and uncertain outcomes

### Identifying a logical operation

One logical operation can have several physical attempts. Its key is the canonical encoding of the following List.

```text
[tenant,deployment,run,path,node,role,operation,ordinal]
```

Include every enclosing invocation index in `path`. Distinguish `invoke`, `read`, `report`, `stage` and `publish`. Use ordinal zero except for ordered staged units. Never concatenate unframed strings. A send identity adds an attempt generation starting at one per key and a separate owner epoch.

Before sending, commit the key, immutable argument bytes, applicable snapshot ID and contract revision. A reused key with different arguments must fail at the adapter. Tickets and transport metadata cannot change logical arguments.

Committing intent spends one send even if the sender crashes before transport. Only the committing owner receives one ephemeral handoff. A historical intent grants no permission to send. Expiry permanently revokes its ticket. A late `Final` can close a liability but cannot revive the attempt. A new authorized lookup may recover the result under the remaining retry budget.

### Reconciling a mutation

A reviewed adapter must make an atomic per-key decision or permit only one nonrepeatable send whose uncertain outcome is terminal `Indeterminate`. Logical deduplication requires fencing, durable outcome lookup and one linearization point shared with the actual effect. Retain evidence through delayed delivery, recovery, cancellation and cleanup.

The receiver must enforce a finite delivery horizon and reject expired authorizations even after retiring its stored result. Refuse a contract permitting replay after expiry or unable to exclude delayed earlier generations.

| Durable answer for the exact key | Only permitted action |
| --- | --- |
| Final(result) | Adopt the immutable validated result once if still eligible. Repeated lookups cannot execute the effect. Final includes committed business failures. |
| FencedNoEffect(g,code) | The adapter has made all attempts through generation g permanently unable to commit and none has committed. If g covers every issued generation, evaluate B8 for code. A permitted later attempt must use a larger generation. |
| Pending | Keep reservations. Use only bounded recorded reconciliation. No second mutation while pending. |
| Unknown, absent, inconsistent or expired | No resend. Close as a hard Indeterminate for an uncertain mutation. Absence never proves a fence. |

For example, after an acknowledgement is lost, a timeout cannot prove the mutation failed. A transient rejection carrying `FencedNoEffect` can permit another attempt. A `Final` failure matching a retry rule can only be reread under the same key, consuming both retry and lookup budgets. It cannot create a second effect.

Exhausted reconciliation of a pending mutation yields `Indeterminate`. Recovery grants no new B8 allowance. An unresolved nonmutating read may take a remaining ordinary retry after invalidating the previous generation. Sources, reports and writers have no automatic retry. Their contracts may allow bounded lookup without resending. An ordinary reporting failure preserves the original error. A hard reporting fault takes priority.

### Publishing ordered results

Stage exactly the committed ordered prefix privately against the snapshot and immutable `W` payloads. Publish only by one atomic conditional transition from complete staging to `Final(receipt)`. Permit `WriterFail` only after establishing that publication is impossible.

A lost publication acknowledgement requires reconciliation. Never blindly delete staging or republish. A recovered `Final` supplies the same receipt if the root remains eligible. After a root terminal, route late evidence only to the separate cleanup ledger. Never rewrite the terminal or create a new successful output. A higher-priority hard stop transfers pending liabilities before closing even if their external outcomes remain unknown.

### Retaining evidence

For every effectful contract pin the maximum delivery delay `d` in seconds and forbid commits beyond dispatch eligibility. Require `retention ≥ root_seconds + cleanup_seconds + d` from first intent. Reject arithmetic overflow. The interval excludes its upper endpoint. Reject new deliveries at expiry before removing the record. Best-effort cancellation cannot satisfy a fence. These guarantees depend on the third-party service honoring its contract.

## C5. Portable plan, journal and restoration

The portable plan carries the source through the manifest and the evidence through the certificate. It excludes machine code, addresses, unchecked opcodes and platform caches. Reconstruct the B2 syntax and check B10 evidence before execution or restoration. This versioned format assigns no existing engine storage tags.

```text
plan   = ["VLP1",manifest:D,certificate:D]
start  = ["VLJ1",tenant:ID,deployment:ID,run:ID,plan:D,input:D,start_utc:Instant]
row    = ["VLE1",seq:N,epoch:N,tick:N,kind:S,target:N*,payload:D,charge:N*]
head   = ["VLH1",tenant:ID,deployment:ID,run:ID,epoch:N,last:N,total:N]
state  = ["VLS1",start:D,rows:D*]
```

### Reading the history

Each `D` contains one complete canonical `W` encoding of the named object. Each entry of `rows` wraps one encoded row as Bytes. Fold the ordered rows from `start` to reconstruct the B6 configuration. A checkpoint may contain just this history. An independently trusted store must retain the exact committed bytes and immutable binding to `start`.

Sequence zero belongs to `start`. Rows begin at one and increase by one without wrapping. The head points into the trusted store. Its `total` counts wire bytes of start and rows. A copied head, length or self-asserted digest cannot establish the history. Apply the C1 caps to each object. A journal exceeding one object streams as self-delimiting start and row objects and cannot use a single-object checkpoint.

### Interpreting a row

Use the B6 invocation path followed by a zero-based local declaration index as `target`. All components are `N`. Use the empty path for the supervisor. The `tick` field counts whole elapsed seconds including downtime and must never decrease.

Use the twenty C1 positions for `charge`. Store cumulative debits for consumables and current occupancy for arena bytes, lanes and outstanding slots. Store zero for static source bytes, verification fuel, logical value bytes, loop ceiling and root seconds. Count lookups cumulatively and also check the per-intent limit. Cleanup seconds record elapsed cleanup time. Include the row's own bytes and costs using fixed-width `N` placeholders before filling them. No row may contain raw secrets.

| Kind | Payload |
| --- | --- |
| seal | [utc:Instant,arrivals:event*] where event=[ordinal:N,kind:S,target:N*,generation:N,value:D]. Value encodes the typed observation or Unit |
| step | [phase:ID,generation:N,delta:D] with delta encoding the B6 output, assigned record, public error or Unit when absent |
| intent | [key:D,attempt:N,arguments:D] |
| resolution | [key:D,generation:N,status:S,result:D] with the C4 status name and encoded result as specified below |
| transfer | [old_epoch:N,new_epoch:N] |
| terminal | [status:S,result:D] with a B6 terminal status and typed return, public error or Unit |

For `FencedNoEffect`, the generation is the inclusive fence and the result is the `W` Text code. For `Final`, encode `Ok(typed outcome)` or `Err(public error)`. A successful reader returns a `W` tuple of immutable snapshot ID as Bytes and the typed list. Restore the identical snapshot. Use Unit for `Pending` and `Unknown`.

A resolution consumes exactly one matching delivery or recorded lookup result in the same transaction. It does not add a delivery. A lookup uses a `delivery` event with value `[key:D,attempt:N,lookup:N,status:S,result:D]`. Number lookups consecutively from one per intent. Authenticate the complete identity. A lookup can return `Pending` or `Unknown`. Normalize absent, expired or inconsistent answers to `Unknown` before journaling. For a fenced lookup, record the covered generation in the corresponding resolution.

### Ordering a cut

A `seal` closes an atomic group of observations. Validate each arrival against its outstanding request, grant, type, generation and timing. Independent observations use generation zero.

| Arrival | Value |
| --- | --- |
| `hard` | Fixed public category |
| `cancel`, `root`, `timeout`, `heartbeat_expiry`, `wake` | Unit |
| `delivery` | Contractual Ok or Err, or the lookup value above |
| `heartbeat` | Bounded Bytes |
| `clock`, `uuid`, `random`, `jitter` | Instant, Text, Int and Int respectively |
| `recovery` | New owner epoch as `N` |

1. Place each accepted external event once in the first open cut. Assign unique increasing ordinals in ingestion order starting at zero for the run. Use the cut tick as the external event time. Order successive cuts by elapsed second then seal sequence. Never insert a late event into a closed cut.
2. Before delivery expand every due timer, including equality at expiry, using B6 order and the original due times derived from prior intents, waits and accepted beats. Assign timer ordinals after that cut's external ordinals.
3. Merge by effective time, B6 priority and ordinal. Heartbeats, clock, UUID, random, jitter and recovery events use normal delivery priority. A callback at its deadline loses even if it arrived first. A cancellation in a later cut cannot undo a committed terminal.
4. Consume in order. Skip newly stale events without effects. Stop reactions at a terminal. Commit the cut, reactions, tickets, charges, successors, liabilities and any terminal atomically. No newer cut can interrupt. Never wait for a future event to reorder a committed cut.
5. Recheck time and authority before actual handoff. After takeover process a recovery cut with all overdue timers before fresh dispatch.

### Replaying and taking ownership

Each `step` records a completed B6 transition. Use the node kind as phase, generation zero outside attempts, and the terminal value, error or assignment delta as appropriate. Check the entire transition, including eligibility and charges. Record scheduling choices between enabled internal steps by target as observations. Record observations and intents before their consequences. The first replay step consuming an event marks it spent. Recheck order and eligibility without external I/O.

Reject unknown kinds, extraneous events, mismatched payloads, impossible transitions, gaps, duplicates, stale or missing heads, divergent charges, conflicting terminals and any unused rows after a terminal.

A commit compares the trusted start, owner epoch and head position atomically. It appends one or more rows, updates the head and transfers obligations together, or changes nothing. Include every decision-relevant change.

Epochs start at zero. Before fresh dispatch, a supervisor transaction spends recovery allowance, increments the epoch by one, revokes the old owner's dispatch authority and appends a `transfer` in the new epoch. Never reuse an epoch. Reconcile earlier in-flight requests under C4.

Compare the exact trusted prefix, replay from zero, validate bindings and current authorization and account for downtime before resuming. Fence and refuse if elapsed time is unknown. An incomplete crash tail beyond the committed extent has no force. Reject an intact stale prefix even if every row agrees. Agent input cannot repair a gap or fork. A missing trusted store permits no effects. Completed runs are read-only and cannot acquire recovery records.

## C6. Disclosure and noninterference

### Drawing the public boundary

Every graph input, constant, slot, expression, outcome, observation, error, metadata field, resource account, agent-visible plan and journal must be recursively Public. Reject a Derived or Secret type at any of these boundaries even for an unused field, unreachable branch or an observation limited to a fault or changed byte count.

Credential aliases are public identifiers. The host keeps privileged material in an isolated compartment with a separate capacity budget. Only the trusted adapter injects credentials after crossing the public boundary. Expressions cannot query their presence, length, equality or validity. Validation, error handling and logging never lower sensitivity.

### Comparing two runs

The public trace includes admission and rejection details, logical time and order, scheduler choices, authorization, adapter identities and ordinary arguments, sizes, public responses, faults, report categories, retries, journal projections, meter changes, termination and outputs.

Compare two initial states agreeing on every public component and differing only in protected compartment contents. Require a relation `R` containing every allowed initial pair. Use a common scheduler strategy depending only on the public prefix and independent tape. Quantify over all independent public environment choices. Never assume the two adapters gave equal replies.

For every related pair, supply identical public requests, clock cuts, external public inputs and independent random tape. The adapter and supervisor must satisfy all of the following.

1. Produce equal public responses, statuses, delivery cuts, visible sizes, authorization decisions, charges and next public states. If they refuse, both must issue the same public refusal with identical complete trace changes, including timing, sizes, charges and diagnostic details.
2. Keep every nonterminal successor pair in `R` with equal enabled public choices. Include refusal, nondelivery, registry lookup, recovery and revocation. Never allow unbounded hidden steps between public observations.
3. Establish these properties through reviewed compartment isolation and a relational contract over every permitted secret. Reject the binding if the evidence is missing.

For example, a service returning `200` for one allowed credential and `403` for another fails even if both replies are public. Identical first responses cannot establish that the second responses agree. A variable-latency service needs a proved public release schedule with identical outcomes, including misses. These rules can exclude ordinary credentialed services.

### Scope of the guarantee

Induct on the common public event prefix. C1 begins with identical public bytes and public trust decisions. A pure step reads only public data and follows deterministic rules, so C2 charges and cutoffs agree. C4 adapter steps and C5 recovery steps preserve equality by the relational premise and identical public history. The same transitions remain enabled and their visible states and observations agree. Because termination is observable, one side cannot silently stop earlier. Coupling the runs on equal independent random tapes gives equal public trace distributions.

This conclusion depends on the relational premise for each deployed service. It excludes physical microarchitectural timing, electromagnetic signals, shared hardware contention and observations inside the trusted compartment. If such a channel changes a public tick, fault or charge, isolate it or refuse deployment. The argument provides no physical side-channel guarantee.

## C7. Worked evidence and limits of the claims

### Proving a result over ten inputs

```text
wf v=1 name=cancel_terms to=5s max_bytes=64 root=main
graph main input=arg result=zero start=out
node out kind=succeed uses=[in.x] sets=[]
  succeed out=in.x-in.x
```

The public input record contains one Int field `x` in `0..9`. The output type admits only the Int `0`. The finite checker visits ten rows. Both operands read the same immutable value, so the subtraction is defined and yields zero every time. Replacing the second operand with literal `0` fails the postcondition at `x=1`. Treating the two reads as independent intervals would lose the very correlation needed for the proof.

The evidence folder includes the exact source and three lowercase hexadecimal files for the manifest, certificate and plan. The final LF in each hex file frames the text outside `W`. The source occupies 163 bytes, the manifest 638, the certificate 25 and the plan 687. The plan size adds no separate verification charge. Count six syntax nodes and three evaluated expression nodes per row.

```text
fuel = 163 + 638 + 25 + 6 + 10 × (1 + 3) = 872
```

A budget of 871 fails. The example platform and checker IDs stand for registry entries that a trusted host would need to provide. The files demonstrate serialization and the arithmetic obligation. They confer no deployment authority.

### Why a restriction cannot widen a grant

A constraint meet denotes set intersection. Commutativity, associativity and idempotence follow pointwise from Boolean conjunction. If a program declares domain `D` under grant `G`, require `D ⊆ G`, equivalently `D ∩ G = D`. A nonempty intersection is insufficient. Applying another restriction `H` gives `D ∩ G ∩ H ⊆ G`. These laws do not authenticate the host facts.

### Why the reorder window stays bounded

In an ordered Map, let `u` count outstanding units and `v` completed units awaiting retirement. Launch `a`, complete `b` and retire `c`, all nonnegative counts.

```text
u + v + a ≤ capacity
0 ≤ b ≤ u + a
0 ≤ c ≤ v + b
u′ = u + a − b
v′ = v + b − c
u′ + v′ = u + v + a − c ≤ capacity
```

The middle two inequalities ensure both successor counts are nonnegative. Retired results can remain in a collected prefix. C2 reserves that prefix separately.

### Why atomicity matters

A successful mutation enters immutable `Final` under its logical key. A new generation would require an authoritative negative fence covering every older generation. That contradicts the earlier commit only if the fence and effect are atomic under C4. Replay likewise depends on an independent trusted head and store. Equal serialized lengths establish neither guarantee.

The accompanying machine checks isolate arithmetic and logical consequences. They do not prove compiler conformance, adapter truthfulness or environmental isolation and progress.

# Part L · Legacy dense Flow

Dense Flow is the older one-line spelling of edition 1.5 Flow. [Other formats](#other-formats) gives its standing. It has the same meaning as the spelled-out form that `expand` prints, and Part B defines that meaning.

## L1. Reading a dense workflow

There is one line per node. The name on the left gives other nodes a destination. The operation on the right says what this visit does. A graph starts with `fn`. Its argument and result name two schemas in the host contract. The name after `@` selects the first node.

The compiler expands this notation into B2 Flow. It derives the `uses` and `sets` lists from expressions and bindings. Expansion preserves the order of guards, branches, retries and handlers. It never creates authority. A `vl-proof-1` contract pins the dense bytes. The C1 source field contains the spelled-out bytes.

This is the review workflow from [A longer example](#a-longer-example) in the dense spelling.

```text
flow review(5s,65536,main)
fn main(in:batch)->decision@score
score[in.limit:(int&>=0&<=100),points:(int&>=0&<=10000)]: let points=in.rows|>filter(x.ok&&x.score>=in.limit)|>map(x.score)|>fold(0,a+x) -> decide
decide[label:("hold"|"ship")]: case{v.points>=80=>let label="ship" -> finish,_=>let label="hold" -> finish}
finish: return v.label
```

### Quick reference

Letters in these tables are placeholders. Replace `E` with a B2 expression, `G` with a graph name, `N` with a node label and `R` with a route. `D` is a positive integer followed by `s`. Bracketed capability and error lists are literal source syntax.

| Declaration | Form |
| --- | --- |
| Workflow | `flow name(D,max_bytes,G)` |
| Constant | `const name=E` |
| Named graph | `fn G(in:input_type)->result_type@N` |
| Node | `N: operation` |
| Refined node | `N[in.field:(int&>0),slot:(bool)]: operation` |

| Node kind | Operation |
| --- | --- |
| Pass | `let name=E -> N` or `pass R` |
| Choice | `case{E=>R,E=>R,_=>R}` |
| Wait | `wait(E) -> N` or `until(E) -> N` |
| Succeed | `return E` |
| Fail | `fail(code,cause)` |
| Task | `task(mode,action,caps,D,hb,idem,token,args)` |
| HTTP | `http(method,target,path,caps,secret,D,hb,idem,hdr,qry,body)` |
| Parallel | `parallel(left=G(E),right=G(E))` |
| Map | `map(mode,label,max_items,conc,tol_cnt,tol_pct,source,selector,batch,G,sink)` |
| Loop | `loop(max,init,G,test,exhausted)` |
| Observe | `observe(kind)` |
| Report failure | `report(target,caps,D,value)` |

Task, HTTP, Parallel, Map, Loop and Observe require an outcome suffix. Only Task and HTTP allow retry and rate rules before that suffix.

| Clause | Form |
| --- | --- |
| Retry | ` retry(errors,max,D,bo,D,jit)` |
| Rate wait | ` rate(errors,D,max_waits)` |
| Success | ` ok R` |
| Error | ` err(errors,class,N)` |

### Declarations and bindings

Use UTF-8 and LF after every line, including the last. Follow the spaces shown. The clause separator is one ASCII space. Quoted strings keep their own whitespace. No comments, indentation, blank lines or trailing whitespace. The file and every expanded line must fit B2. Dense lines have the same 16,384-byte ceiling including LF.

Start with one workflow header. Declare zero or more constants in strictly increasing ASCII name order. Then declare one or more graphs, each with one or more nodes. A new `fn` begins the next graph. The header's last argument selects the root. Each `@` selects a local entry label. The name `in` is fixed. Input and output type names refer to host schemas. A graph is a named unit of ownership under B3. Recursion and arbitrary graph calls remain forbidden.

Read a constant as `c.name` and an earlier slot as `v.name`. An input read contributes its complete path to `uses`. A read of `v.user.name` contributes `user`. All `let` targets contribute to `sets`. Both lists are sorted and deduplicated. The expander examines actual expression references, including lazy arms. A string containing `"in.secret"` contributes no read.

Supply only the refinements needed at this node. Each path can appear once and must name an actual read or write. Annotations accept the B2 integer, string byte-length, Boolean and label-union constraints, including `str&len>0` and `"hold"|"ship"`. Enclose each constraint in parentheses. The expander never invents a grant or infers a proof from a refinement.

### Routes and control flow

A route is `-> N`, `let first=E,second=E -> N`, `return E` or `fail(code,cause)`. List one or more fresh bindings in ASCII order. All read the same entry snapshot. `pass` takes any route. A stand-alone `let` abbreviates `pass let`. A stand-alone `return` or `fail` creates its own terminal node.

`case` requires one or more ordered Boolean arms and one final `_` fallback. Use `=>` followed immediately by the route. For a direct jump, write `case{in.ok=>-> accept,_=>-> reject}`. The first true guard wins. B3 governs the bindings on each outgoing edge. Relative waits take integer seconds. Absolute waits take an Instant.

### Actions and outcomes

Use a nonempty ordered sequence of handlers after exactly one `ok` route. The final handler must catch `[*]`. Other error lists use explicit codes or ascending status ranges, for example `[502..504,Socket]`. Handlers transfer only to local `fail` or `report` nodes. Use `res` on success and `err.code` or `err.cause` at an error destination.

```text
send: task(token,check,[compute],10s,3s,logical,ctx.task.token,{value=in}) retry([Timeout],1,1s,1,1s,none) ok return res err([*],worker,stop)
stop: fail(err.code,err.cause)
```

Modes are `req`, `sync` and `token`. Only `token` uses `ctx.task.token`. Supply `none` otherwise. A heartbeat is `none` or a duration shorter than the timeout. Idempotency is `none` or `logical` under B8. Use sorted capability IDs such as `[read,write]`. An empty list is `[]`. HTTP methods are `GET`, `HEAD`, `OPTIONS`, `PUT`, `POST`, `PATCH` and `DELETE`. Target and credential are manifest aliases. Use `none` for an absent credential. Path, headers, query and body are expressions.

Write zero or more retry clauses and then at most one rate clause. Retry durations are the initial interval and cap. The integer factor is `bo`. Jitter is `none` or `full`. Omission emits `retry none`. The rate rule uses a wait duration and maximum wait count. All B8 and C4 restrictions still apply.

Use `observe(time)`, `observe(uuid)` or `observe(random)` for a permitted recorded fact. A report sends its value once and preserves the original ordinary failure.

### Child graphs

`parallel` takes two or more `label=graph(argument)` branches in declaration order. A loop takes a positive maximum, initial expression, body graph, post-test over `carry` and either `fail` or `return` for exhaustion. B6 requires explicit permission for exhaustion by return.

A Map uses `lane` or `child_run`. Supply all six control fields before the data stages. The selector expression sees `item` and `index`. The processor receives the selected value or batch as `in`.

| Position | Alternatives |
| --- | --- |
| Source | `items(E)` or `source(name,caps,D,args)` |
| Batch | `none` or `batch(max_items,max_bytes,input)` |
| Sink | `collect` or `sink(name,caps,D)` |

```text
export: map(child_run,jobs,500,16,2,10,source(records,[read],5s,{}),item,batch(10,4096,unit),child,sink(ledger,[write],20s)) ok return res err([*],export,stop)
```

The child Map takes up to 500 original items, runs at most 16 processors concurrently and batches at most ten items per unit. A failed full batch would exceed the count tolerance of two even if the percentage limit allowed it. B7 defines ordering and publication.

### Expressions and pipes

All B2 expression forms retain their spelling. A pipe takes the whole preceding conditional expression as its first argument. Pipes associate left. Use parentheses when a pipeline is itself an operand or one arm of a ternary. Inside argument lists, lists, records and parentheses a new expression can contain its own pipeline. Each chain admits at most ten stages. B2 still limits the expanded expression.

| Stage after `xs` | Expansion for a simple receiver |
| --- | --- |
| `\|>filter(p)` | `xs.filter(x,p)` |
| `\|>map(f)` | `xs.map(x,f)` |
| `\|>all(p)` | `xs.all(x,p)` |
| `\|>exists(p)` | `xs.exists(x,p)` |
| `\|>exists_one(p)` | `xs.exists_one(x,p)` |
| `\|>size()` | `len(xs)` |
| `\|>fold(seed,body)` | `fold(xs,seed,body)` |

The receiver stages bind `x`. A fold binds `x` and `a` as in B5. Unary and conditional heads keep their grouping. For example, `in.flag?in.left:in.right|>map(x.score)` maps the selected list. A `|>` inside a string is literal text.

## L2. Proving a dense workflow

The offline compiler takes two files. One is a workflow. The other is a contract supplied by the host. The contract fixes which source the host reviewed, which values may enter, which effects are permitted and the maximum cost the host will accept. Never let the author of an untrusted workflow choose both files.

Run the following commands from the repository root with the workspace Rust toolchain.

```sh
d=docs/velvet-1/general
f="$d/examples/census.vl"
m="$d/contracts/census.json"
tmp=$(mktemp -d)
cargo run --locked -q -p velvet-compiler -- expand "$f"
cargo run --locked -q -p velvet-compiler -- explain "$f" "$m"
cargo run --locked -q -p velvet-compiler -- prove "$f" "$m" > "$tmp/census.proof"
cargo run --locked -q -p velvet-compiler -- verify "$f" "$m" "$tmp/census.proof"
```

Use the exit status. A partial output file has no standing. Verification rebuilds the evidence from the two trusted inputs and compares the exact canonical bytes. A missing judgment, changed limit or trailing byte fails. The only success message is `verified static evidence only`.

### From a guard to a safe division

```text
flow divide(2s,4096,main)
fn main(in:request)->quotient@guard
guard: case{in.divisor<=0=>return 0,_=>-> calculate}
calculate: return in.value/in.divisor
```

Suppose the host permits a divisor from −10 through 10 and a value from 0 through 100. Only the fallback reaches `calculate`. There the divisor lies in 1..10 and the quotient in 0..100. Change `<=0` to `<0` and zero now reaches the division. Even with the revised source pinned, the checker rejects that program.

The checker visits nodes in dependency order. A guard on an integer path and a literal can narrow that path on either edge. Earlier false guards remain in force. At a join it keeps the smallest interval containing both incoming ranges. An unsupported test keeps the wider type. Every arm is checked. Divergent routes must agree on the types of their shared writes even when they never meet again.

### What multiplies in a nested Map?

```text
flow census(60s,1048576,root)
fn root(in:groups)->totals@fan
fan: map(lane,groups,100,10,0,0,items(in),item,none,inner,collect) ok return res err([*],group,stop)
stop: fail(err.code,err.cause)
fn inner(in:row)->counts@cells
cells: map(lane,cells,200,5,0,0,items(in),item,none,count,collect) ok return res err([*],cell,stop)
stop: fail(err.code,err.cause)
fn count(in:seed)->value@progress
progress: loop(12,in,tick,carry>=12,return) ok return res err([*],limit,stop)
stop: fail(err.code,err.cause)
fn tick(in:value)->value@inc
inc: return in+1
```

The input holds up to 100 rows of up to 200 zeros. Each counter starts at zero, increments once per round and stops at twelve. The declared result permits 0..12 per cell. This is a weaker claim than saying every result equals twelve.

```mermaid
flowchart LR
    A["100 rows"] --> B["200 cells per row"]
    B --> C["12 rounds per cell"]
    C --> D["240,000 body calls"]
    A -.-> E["10 active rows"]
    B -.-> F["5 active cells per row"]
    E --> G["50 workers"]
    F --> G
    classDef total fill:#143353,color:#fff,stroke:#143353
    class D,G total
```

| Quantity | How to derive the ceiling | Result |
| --- | --- | ---: |
| Processor invocations | 100 outer units plus 100 × 200 inner units | 20,100 |
| Loop rounds | 100 × 200 × 12 | 240,000 |
| Active worker lanes | 10 × 5 with parked parents | 50 |
| Reorder positions | 10 outer positions plus 10 × 5 inner positions | 60 |

The checker analyzes one body with a symbolic iteration index. Before round `k`, the counter equals `k` and `0 ≤ k < 12`. Substituting the only body result gives `k+1`. The next rank is `12−(k+1)`, which is nonnegative and one smaller than `12−k`. No graph copies are created for the other 19,999 cells. Lower the worker ceiling to 49 and the checker refuses the workflow even though the arithmetic still fits.

### What goes into the contract?

The development profile is called `vl-proof-1`. It accepts one UTF-8 JSON object with exactly the following keys. Duplicate keys, fractional numbers and unknown fields fail. See the paired files in `general/examples` and `general/contracts` for complete contracts.

| Key | Meaning |
| --- | --- |
| `profile`, `approved` | Profile identifier and exact authored text including its final LF |
| `root`, `post`, `types` | Names of the root input and result types and a dictionary of closed type definitions |
| `grants` | One entry per authorized `graph.node.role` for task, http, reader, writer or report |
| `observe`, `returns`, `errors` | A site-to-observation dictionary, sorted sites permitting loop exhaustion by return, sorted additional ordinary error codes |
| `limits` | Nonnegative integer limits. All fields are required. |

Scalar types are `"unit"`, `"null"`, `"bool"` and `"float"`. Use `["bool_is",false]` to fix a Boolean. Use `["int",lo,hi]` for signed integers. Replace `int` with `instant`, `text` or `bytes` for seconds or byte lengths. A finite string domain is `["labels",["hold","ship"]]`. Use `["list",lo,hi,T]`, `["option",T]`, `["result",T,E]`, `["tuple",T,U]`, `["record",{"x":T}]` or `["variant",{"tag":T}]` for nested shapes. Here T, U and E stand for inline shapes. Bounds are inclusive.

A grant specifies `name`, `contract`, `caps`, `arg`, `result`, `timeout`, `public`, `mutates`, `dedup` and `fence`. The argument and result refer to named schemas. A task also specifies `mode`. HTTP adds `method`, `secret`, `origin` and a `headers` alias dictionary. A reader supplies a bounded list. A writer receives an ordered stream described by a list type. Each staged unit must fit the workflow byte limit. A collected list must fit as a whole. The compiler checks the declarations. The host must establish the actual behavior of services and adapters.

The limits are `seconds`, `max_bytes`, `max_loop`, `recoveries`, `lookups_per_intent`, `heartbeats_per_attempt`, `node_visits`, `loop_iterations`, `processors`, `sends`, `worker_lanes`, `handles`, `scheduling_units` and `fuel`. The first six constrain the workflow and external protocol. The next seven cap the computed counts. Fuel limits evidence generation, including cumulative search work. It is a development meter separate from C2.

### How an arithmetic witness is found

For each implication, the compiler appends the strict negation of the goal and eliminates variables with opposite coefficient signs. It keeps the nonnegative multipliers used to form every row. When all variables cancel, a nonpositive constant containing a positive contribution from the strict row gives a contradiction. The contribution from the goal becomes the scale. The other contributions become the premise weights. For example, proving `x ≥ 0` from `3x ≥ 0` takes scale 3 and weight 1.

The Rust generator eliminates variables with checked 128-bit integer arithmetic and carries the weights that justify each row. It reconstructs an integer assignment to the premises to rule out vacuous proofs. It then checks the D2 residual using the encoded weights and scale. Overflow, an exhausted budget or failure to construct a witness stops compilation. A feasible system can be refused when the chosen partial assignment has no integer extension. The audit gate also asks Z3 for a model of each context and checks that adding the negated goal makes it unsatisfiable. An unknown answer or timeout fails the gate.

For a separate arithmetic check, generate the goal file locally from the pinned inputs. Accepting both files from a prover would let it choose the theorem.

```sh
cargo run --locked -q -p velvet-compiler -- goals "$f" "$m" > "$tmp/goals.bin"
cargo run --locked -q -p velvet-compiler -- affine "$f" "$m" > "$tmp/proof.w"
cargo run --locked -p vb_compile --bin velvet-proof -- affine "$tmp/proof.w" "$tmp/goals.bin"
```

The `VGO1` file begins with those four ASCII bytes and a big-endian u32 count. Each entry has a u16 column count and u16 premise count, followed by the goal and then the strictly sorted premises. Every coefficient is a big-endian signed i64. The Rust reader checks the paired D7 wire proof, including scales, ordering and exact exhaustion of both streams. The current profile derives its invariants internally and requires the wire invariant table to be empty.

### Where verification stops

The offline generator handles unfamiliar graph names, topology and combinations of all twelve operations. It implements a conservative fragment of Parts B–D. It can reject safe programs when a join loses a correlation, a recurrence needs a stronger invariant, a glob has a dynamic pattern, a variant lacks an expected type or floating-point arithmetic needs a range proof. General user-supplied invariant tables are unsupported.

This profile assumes public payloads and trusted host contracts. The independent Rust reader checks arithmetic against regenerated goals. If the generator omits a necessary judgment, replay alone cannot detect the omission. The evidence is separate from C1 admission and cannot authorize execution.

# Part P · Plans

Plans are frozen. [Other formats](#other-formats) gives their standing.

## P1. One workflow across six models

Suppose each vertex in a dependency graph carries four flags. A flag propagates from a dependency to anything that relies on it. We need two facts. How many vertices can we reach from vertex zero? How many vertices in the whole graph eventually carry a flag?

The two questions can be answered independently. Only the decision needs both answers.

```text
flow impact(30s,1048576,main)
fn main(in:graph)->decision@plan
let edges=stream(in,4)|>map(x.edges)|>collect()
let seen=edges|>traverse(frontier,0,3,4,8,2)
let flags=fixpoint(in,union,4,17,2)
let marked=flags|>supervise(2,2,2,1,one_for_one,x!=0)
let count=stream(marked,4)|>filter(x)|>reduce(count)
let facts=barrier(count,seen)
let result=run(facts,review)
return result
```

```mermaid
flowchart LR
    A["4 vertices"] --> B["Project edges"]
    B --> C["Walk from 0"]
    A --> D["Propagate flags"]
    D --> E["Mark nonzero flags"]
    E --> F["Count marks"]
    C --> G["Join facts"]
    F --> G
    G --> H["Review"]
    classDef final fill:#143353,color:#fff,stroke:#143353
    classDef test fill:#ffdf99,color:#132a44,stroke:#bd7714
    class G test
    class H final
```

The input is a list of four records. Each has up to two outgoing edges and a mask in 0..15. The child named `review` returns `in.count>=len(in.seen)`. This compares counts. It does not prove that every reachable vertex is marked.

Try edges `[[1],[0],[],[]]` and seeds `[0,1,0,0]`. The walk discovers vertices 0 and 1 once each. The first propagation round changes vertex 0. The next round confirms stability. The supervisor produces two true values followed by two false ones. The child receives `{count=2,seen=[0,1]}` and returns true. This is a worked trace of the rules. The compiler checks bounds without running that trace.

| Model | Where it appears | Obligation |
| --- | --- | --- |
| DAG | Shared input and the `facts` barrier | Dependencies point forward and each binding has one producer |
| Flow | `run(facts,review)` | Prove the child with its pinned contract and fit the argument |
| Dataflow | Project edges and count marks | Bound positions, lengths and reductions |
| Traversal | `traverse` | Discover each vertex at most once and bound edge scans |
| Lattice | `fixpoint` | Bound productive rounds and allow one equality check |
| Hierarchy | `supervise` | Count nested restarts and bound simultaneous workers |

The compiler expands the eight bindings into eleven operations. With the supplied contract it reserves 708 abstract work units, 14 lane reservations, 6,181 logical bytes and zero external sends. These figures sum the reservations for all stages, even sequential ones. They are conservative ceilings under the plan accounting rules.

## P2. Syntax and identity

A plan has one root function. Its entry marker is `@plan`. A host selecting the plan profile must provide a separate `vl-plan-1.5` contract. A Flow file continues to use `vl-proof-1`. A failed check never switches profiles.

```text
plan     ::= "flow " id "(" seconds "s," bytes "," id ")" LF
             "fn " id "(in:" id ")->" id "@plan" LF
             binding+ "return " id LF
binding  ::= "let " id "=" pipeline LF
pipeline ::= (call | id "|>" call) ("|>" call)*
call     ::= id "(" arguments? ")"
```

An operation determines its exact argument grammar. A reference is a bare binding name or `in`. Other positions take a B5 expression, a closed keyword, an alias or a canonical unsigned decimal. A pipe inserts the previous value as the first argument of the following operation. Split only at the outermost delimiter and never inside quoted strings. The shorter form `x|>calc(x+1)` uses the first x as a reference. Inside the expression x always denotes the operand.

Use the B2 identifier, UTF-8, string and line-ending rules. Omit all optional whitespace. Keep spaces inside quoted strings. Limit source to 1 MiB, a line including LF to 16,384 bytes, delimiter nesting to 32, each split list to 128 parts and the expanded plan to 1,024 operations. A numeric pipeline suffix such as `stage.0` belongs to the compiler. It may appear in evidence and host grants. Authored references cannot name it.

Each binding is immutable. Declare dependencies before their consumers. The name after `return` must be defined and every operation must contribute to it. Cycles, unused operations, duplicate names, unknown operations and missing or spare grants fail. The plan has no dynamic code construction or arbitrary recursion. Map sizes, traversed inputs and convergence times may vary within their proved ceilings.

## P3. Fan-out and fan-in

```text
flow diamond(30s,1048576,main)
fn main(in:arg)->out@plan
let seed=calc(in,x+1)
let left=calc(seed,x*2)
let right=calc(seed,x*3)
let pair=barrier(left,right)
let total=calc(pair,x.left+x.right)
return total
```

The value of `seed` is computed once per plan invocation. Both consumers read that same immutable value. Each is eligible as soon as its operands are committed. Textual order breaks ties in diagnostic numbering. It creates no extra dependency. A consumer never replays its producer to obtain a second copy.

`calc(value,expr)` checks the pure expression with the value bound to `x`. A barrier takes 2..64 distinct named references and builds a closed record with those field names. It waits for every named result. It can combine values of different types. The ordinary B3 choice merge follows only the selected predecessor. A barrier unconditionally requires all of them.

The compiler assigns input rank zero and every producer one plus the greatest rank among its operands. For each edge from u to v the witness establishes `rank(v)−rank(u) ≥ 1`. A reverse scan from the return value checks coverage. A shared dependency appears once in the cost sum. A repeated operator such as a supervisor accounts for all internal invocations in its own charge.

## P4. Flow calls and selection

```text
flow diamond(30s,1048576,main)
fn main(in:arg)->out@plan
let a=run(in,judge_a)
let b=run(in,judge_b)
let c=run(in,judge_c)
let result=quorum(2,a,b,c)
return result
```

The three aliases in this test refer to separately approved calls of a simple identity function. This example demonstrates quorum mechanics. It makes no claim that the three voters are independent or that their answers agree.

A `run(value,alias)` imports one dense Flow workflow. The grant has exactly `alias`, `flow` and `domains`. The flow field contains the complete approved child contract. Domains maps every child effect site to a trusted isolation domain. Rebuild the child proof, check the actual argument against the child input type and import every arithmetic obligation. At most 64 children can appear. A child must be a Flow workflow and cannot import a plan. Its timeout must fit the parent ceiling. At invocation the remaining parent deadline also applies.

Return `Result(T,PublicError)` for the child's success or ordinary failure. Hard stops propagate to the plan. Two distinct sites may share an effect domain only when both are read-only. The compiler checks sites even inside one child. It conservatively refuses an imported child containing both a concurrent Map and a mutation. An adapter must substantiate every isolation claim. Aliases alone cannot prove disjointness.

Selection operators take 2..64 distinct direct invocation results with compatible types. Each invocation contributes at most one final ordinary outcome. Retries do not cast extra votes. The host must preserve the authoritative order of completions for replay. Break simultaneous completions by argument order before recording them.

| Form | Selection and returned value |
| --- | --- |
| `settle(a,b)` | Return every Result in argument order. |
| `all(a,b)` | Return Ok of all values in argument order on universal success. Otherwise return the earliest failing argument in argument order. |
| `first(a,b)` | Select the first recorded completion, including an ordinary failure. |
| `any(a,b)` | Select the first recorded success. If none succeeds, use the first argument's failure. |
| `priority(a,b)` | Select the leftmost success by argument order. If none succeeds, use the first argument's failure. |
| `quorum(k,a,b,c)` | Require 1 ≤ k ≤ n. Select the first k successes in recorded order. On failure use the first failing argument in argument order. |

A decision can be known before an invocation finishes. Reserve **every** invocation until it settles. The parent publishes the selection only after draining all branches. Later ordinary completions cannot replace a selected result. A hard stop still takes precedence. No fire-and-forget effect is permitted.

Write s for successes, f for ordinary failures and p for pending calls. Each completion moves one unit out of p, preserving `s+f+p=n`. At quorum, `p≤n−k`. When `f≥n−k+1`, even all remaining successes leave `s+p≤k−1`. These arithmetic facts bound selection and settlement. A service that never responds still needs the deadline and recovery rules in Parts B and C.

## P5. Dataflow

A stream is a finite sequence with source ordinals. The window controls the number of unresolved positions. It does not limit the total number of records. In this example 100 receipts can pass through a window of eight.

```text
flow receipts(60s,1048576,main)
fn main(in:arg)->out@plan
let result=stream(in,100)|>window(8)|>partition(x.tenant,4)|>filter(x.ok,4)|>map(x.price,4)|>reduce(sum)
return result
```

The input is a list of zero through 100 records. Each has a Boolean `ok`, an integer `tenant` and an integer `price`. Both integers range from zero through 100. The greatest possible total is 10,000, even if all records belong to one tenant.

| Form | Rule |
| --- | --- |
| `stream(xs,n)` | Require a list with proved length at most positive n. Give it one credit and one shard. |
| `window(s,w)` | Start an ordered stage with w credits. Later stages inherit the width unless changed. A width of zero is invalid. |
| `partition(s,key,k)` | Route each record to its nonnegative integer key modulo k. The key sees only `x`. Shard count is 1..10,000. The credit pool is shared. |
| `map(s,e,p)` | Produce one result per item. The pure B5 expression sees only `x`. |
| `filter(s,e,p)` | Require a Boolean predicate. Mark rejected ordinals complete, then compact the surviving sequence in order. |
| `zip(l,r)` | Require the same exact static length on both inputs. Make one `{left=...,right=...}` record per pair. |
| `merge(l,r)` | Alternate left then right and append the longer tail. Join compatible element types and add the length bounds. |
| `reduce(s,op)` | Drain in order using one of the closed reductions below. |
| `collect(s)` | Finish with a plain list in retirement order. |

At a plan boundary, a stream value is a bounded immutable list. A direct return or a consumer outside Dataflow receives that list in retirement order. Applying `stream` again starts a fresh sequence with one credit and one shard. A named result may feed multiple consumers. Each consumer has its own reservations, charged independently.

Map and filter take an optional worker count p, default one. Require 1 ≤ p ≤ min(w, 10,000). A shard receives the full input in the worst case. A partition tag survives map, filter and window until repartition or collection. Zip and merge start fresh with one shard and the smaller input window. All outputs are bounded values. A consumer can retain a complete immutable input, so neither zip nor merge relies on the producer making progress on a second output while holding credits on its first.

Integer `sum` uses the checked right fold with seed zero. Integer `min` and `max` require a guaranteed nonempty input. Boolean `all` and `any` return true and false respectively on an empty input. `count` works for every element type. No operator uses worker completion order to choose an answer.

### Backpressure proof

Let q be the number of reserved positions, including finished results awaiting their turn. Start at zero. Reserve the next ordinal only when q < w. Completing work transfers a position from pending to ready. Retire only the oldest ready position, including a rejection marker for a filtered item. At q = w the producer must stop. A completion consumes no additional credit.

The generator checks both bounds after each reserve and retire, bounds pending and ready counts by the window, and supplies a decreasing rank for the finite stage work. Filter cannot increase cardinality. Neither skew nor late completions increase the number of reserved positions. A worker that never finishes can still prevent progress.

The compiler charges one stage visit plus one per input, summing both inputs for binary stages. Work here counts orchestration visits. It excludes instruction costs inside a pure expression. Each stage reserves payload slots with 24 logical bytes of metadata per position and 16 per shard. Additional charges cover routing tags, operands and reduction storage. Each list must fit the normal value ceiling even if a future scheduler can fuse adjacent stages. These checks establish logical bounds under the stated protocol. They do not establish physical allocation, service fairness or a completion deadline.

## P6. Traversal

The workflow dependency graph must be acyclic. Its input may describe a cyclic graph. A visited bit belongs to a vertex ID, so two paths reaching the same vertex cannot start a second visit.

```text
flow graph(60s,1048576,main)
fn main(in:arg)->out@plan
let visit=in|>traverse(frontier,0,3,4,8,2)
return visit
```

In this example the host supplies four adjacency lists. Each contains at most two destination IDs from 0 through 3. The walk starts at 0, follows up to three edges in depth, allows four vertices and eight edges, and reserves two workers. With `[[1,2],[3],[3],[0]]` it returns `[0,1,2,3]`. The second path to 3 and the edge back to 0 add no visits.

Write `traverse(rows,mode,root,depth,nodes,edges,width)`. The outer list must have an exact positive length N. Row i lists its outgoing edges in order. Each destination must be statically within 0..N−1. Parallel edges count individually. If each row can hold D edges, require nodes ≥ N and edges ≥ N×D. The root and depth lie in 0..N−1. The root has depth zero. Include vertices at the limit but do not expand them. Mark at discovery, including the root. Return IDs in visit order unless a mode says otherwise.

| Mode | Order and result |
| --- | --- |
| `bfs` | FIFO by discovery. Process each row left to right. |
| `dfs` | Preorder. Descend on the first unseen neighbor and resume the parent after that child finishes. Depth follows the discovery tree. A shallow revisit does not reopen a vertex. |
| `postorder` | The same DFS with output on retirement. |
| `worklist` | A stack of pending vertices. Mark and push all unseen neighbors from left to right before taking the next vertex. |
| `frontier` | Breadth-first waves. Read at most width rows concurrently. Commit candidates by parent discovery order and then edge position, suppressing duplicates at commit. |
| `partition` | The same wave order split into width lists by ID modulo width. Keep empty lists and preserve order within each list. |
| `topo` | Visit all vertices with Kahn's algorithm. Require root 0 and depth N−1 as canonical placeholders. Seed a FIFO in ascending ID order with zero-indegree vertices. Enqueue on the transition to zero while scanning outgoing edges. Return `Ok(order)` or `Error(blocked)` with all unretired IDs in ascending order. Blocked vertices can include descendants of a cycle. |

Only frontier and partition admit width above 1, up to N. Every vertex is admitted at most once. Charge the full row at admission, even if a depth cutoff skips it. After k admissions the scan charge is at most kD per pass. A topological sort also needs an initial indegree pass. The compiler proves scan, pending, stack, depth-by-discovery and partition capacity bounds using the admission rules and affine inequalities. The charge of `1 + 8N + 4ND` counts control and edge events conservatively. Scratch space reserves `64N + 16×width×(1+D)` logical bytes, separate from the result. The checker assumes commit ordering and mark-once behavior. No scheduler executes in this pass.

## P7. Finite lattices

```text
flow graph(60s,1048576,main)
fn main(in:arg)->out@plan
let visit=fixpoint(in,union,4,17,2)
return visit
```

Use `fixpoint(rows,join,height,rounds,width)`. Each input row is a closed record with `edges` as above and an integer `seed`. Begin with the seed vector. During each round every vertex joins its current value with its outgoing neighbors' values from the **previous** vector. Reserve one through N workers. Publish all components together. Stop on equality and return the vector in ID order. A cycle is legal.

The permitted joins are `max` on the chain 0..H, `min` on its reverse, `union` on H-bit sets and `intersect` on reverse-inclusion H-bit sets. Bitsets use nonnegative integer masks with 1 ≤ H ≤ 63. All four updates are monotone, inflationary in their specified order and closed on their domains. The starting vector is a lower bound in that order. Induction against any fixed point above the seeds shows that the stable vector is the least such point.

For max, a component's rank is its value. For min it is H minus its value. For union count set bits. For intersection count unset bits among the H positions. Their sum is at most NH. Each productive round increases that sum by at least one. The checker requires **NH + 1** rounds to allow the final equality check, even for initially stable inputs. It verifies base, strict increase, rank safety and the last check symbolically. The example reserves 17 rounds for four vertices carrying four bits each. Sixteen fails. Rust checks the join laws described in P9. The correspondence between these laws and the implementation remains a trust assumption. User-supplied transfer functions are excluded. The abstract charge is `1 + (1+4N+2ND)×(NH+1)` and scratch reserves `32N + 16×width` logical bytes.

## P8. Hierarchy

A hierarchy groups consecutive input positions under a bounded tree of parents. Every node has one owner. A parent owns up to `fan` children. The last group may be short. The shape is fixed before any child starts.

```text
flow maintenance(60s,1048576,main)
fn main(in:arg)->out@plan
let stage=in|>levels(2,3,2,40)|>supervise(2,6,4,1,one_for_one,x)
return stage
```

The sample admits nine runs of at most four records each. Two ternary passes can combine all nine. The second stage places up to 36 retained records under a two-level tree with six children per parent. It gives each child one restart. It returns the same records in the same order.

### Shape and ownership

Both operators take a list, depth 1..32, fan 2..1024 and width 1..10,000. Width caps concurrent leaf workers or merge jobs across the stage. Parked parents do not hold a worker permit. With input ceiling N, set n₀ = N and nᵢ₊₁ = ceil(nᵢ / fan). The last ceiling must be at most one. The compiler checks each ceiling by integer division and proves capacity and contraction inequalities. Empty input gives empty output. Depth decreases each time a child is entered. A unary group still consumes one level.

### Compaction

`levels(runs,depth,fan,width,horizon)` takes a bounded list of bounded lists. A row has exactly four fields, `key` of type Int, `version` a nonnegative Int, `tombstone` a Boolean and `value` of any closed payload type. The horizon is a literal from 0 through 4,294,967,295.

Freeze the input. Assign ordinals in run order and then row order. Sort private copies by ascending key, descending version and ascending original ordinal. Every pass merges sibling groups in that order. For each key retain every row newer than the horizon and the first row at or below it. Keep tombstones under the same rule. Flatten the final run.

For any snapshot s ≥ horizon, a read chooses the first row of the key with version ≤ s. A chosen tombstone means absent. If a row below the horizon is discarded, a preceding row at or below the horizon is visible at s and wins by version or ordinal. That remains true across repeated merges. The affine checks cover the version inequalities. Stable ordering and ordinal tie-breaking are operator requirements. A snapshot below the horizon requires the original input.

For a ceiling of N records and depth d, each pass consumes at most N and retains at most its input. Thus logical merge traffic is at most dN record reads and dN writes. The amplification bound d excludes private leaf sorting, which the work charge covers separately. Scratch reserves two buffers, ordinals, run descriptors and worker cursors. This pure operation produces a candidate value. Durable publication, rollback and physical disk costs require a separate storage contract. It grants no permission to retire old files.

### Supervision

`supervise(items,depth,fan,width,retries,strategy,expr)` applies a pure expression to a leaf bound as `x`. Success returns the ordered list. Infrastructure failures use one of two restart policies.

- `one_for_one` gives each child its own retry counter in the current parent invocation. A failure restarts just that child.
- `one_for_all` gives each sibling group one retry counter. On failure the parent cancels and drains every child, discards the group's unpublished results and restarts the group from its frozen input.

Retries range from 0 to 100. An exhausted parent fails upward. The root starts once. No retry can overlap the attempt it replaces. Hard stops and policy failures propagate immediately. There are no external side effects inside the expression.

At distance j from the root each logical node starts at most (1 + retries)ʲ times. The checker proves each child start bound by adding initial starts and authorized retries, charging every ancestor factor even for a successful sibling. It sums these bounds across all levels and rejects overflow. Each launch counts one unit of orchestration work. The proof excludes the physical cost of evaluating the expression and the implementation of cancellation.

### Publishing a compacted result

```text
flow diamond(30s,1048576,main)
fn main(in:arg)->out@plan
let compact=in|>levels(2,3,2,40)
let result=publish(compact,manifest)
return result
```

Only a direct result of `levels` carries the required provenance. A plain list of identical shape is insufficient. The host binds exactly `alias`, `domain`, `snapshot`, `atomic`, `dedup`, `fence` and `retain`. All four Boolean promises must be true. Reserve a single conditional publication to the named domain against the expected snapshot. Return `Result(Unit,PublicError)`. A confirmed stale snapshot fails without replacement. An uncertain outcome is a hard stop pending reconciliation. Never delete old snapshots as part of this operation. The offline proof checks these contract requirements. It does not connect to a storage engine.

## P9. Checking a plan

A contract contains exactly `profile`, `approved`, `types`, `grants` and `limits`. The profile is `vl-plan-1.5`. The approved string contains the exact source including the last LF. Types binds exactly the input and output names to the closed shapes defined in the Flow contract section. The grants dictionary is keyed by expanded operation ID. A pure plan has `{}`. Limits contains nonnegative integers for `seconds`, `max_bytes`, `work`, `lanes`, `space`, `sends` and `fuel`. Unknown keys and duplicate fields fail. The host must supply the contract independently.

The compiler retains the input and all outputs in the logical space estimate and adds operator scratch. Lane charges and work charges sum across operations. A scalar calculation costs one abstract visit. A barrier costs one plus its arity. A selection costs one plus three visits per participant and 32 logical scratch bytes per participant. A child adds one visit plus its scheduling units, its worker ceiling, one declared host value reservation and its sends. Publication adds two visits plus the row ceiling and one send. The child value reservation is an interface allowance. It does not cover the child's physical working set. The remaining rules appear with each operator. Every positive addition generates an affine bound. Host ceilings cap the final totals.

Run these commands from the repository root.

```sh
d=docs/velvet-1/general
f="$d/examples/impact.vl"
m="$d/contracts/impact.json"
tmp=$(mktemp -d)
cargo run --locked -q -p velvet-compiler -- plan "$f" "$m"
cargo run --locked -q -p velvet-compiler -- explain "$f" "$m"
cargo run --locked -q -p velvet-compiler -- prove "$f" "$m" > "$tmp/impact.proof"
cargo run --locked -q -p velvet-compiler -- verify "$f" "$m" "$tmp/impact.proof"
cargo run --locked -q -p velvet-compiler -- goals "$f" "$m" > "$tmp/goals.bin"
cargo run --locked -q -p velvet-compiler -- affine "$f" "$m" > "$tmp/proof.w"
cargo run --locked -p vb_compile --bin velvet-proof -- affine "$tmp/proof.w" "$tmp/goals.bin"
```

The plan command checks the source against its host contract and lists stages with dependencies, ranks and costs. Each child must fit the remaining generation budget at entry. Its proof consumes parent fuel. Regenerate goals locally before replay.

The Rust checker tests join laws on order representatives for chains and on one Boolean coordinate for bitsets. It checks snapshot visibility and tie handling separately. The arithmetic reader covers the affine implications. The audit gate checks those same implications with Z3. Both rely on the compiler to select the necessary obligations.

This is a compiler profile. The shapes of plans are static. Streaming values fit finite lists, vertex counts are fixed by schema, join functions are closed, and restartable leaf expressions are pure. Physical allocation, scheduling fairness, service compliance, durability, information flow and execution equivalence still require separate evidence. No command in this section dispatches a workflow.

## P10. What the Rust compiler signs off on

Start with the program, the host contract and a specific compiler revision. The evidence does not record that revision yet, so keep it beside the evidence. Run `explain` to see the maximum work, parallel lanes, logical space and sends. Two runs can have the same totals and still describe different workflows. That is why verification compares the whole derivation, including the input bytes.

The Rust library in `crates/velvet_compiler` exposes the same compilation path as the command line. It uses the standard library and forbids unsafe code. It never starts a solver or opens a workflow connection. The separate quality gate runs Verus and Z3.

### Size limits

| Object | Maximum |
| --- | ---: |
| Source | 1,048,576 bytes |
| Host contract | 4,194,304 bytes |
| Expanded stages | 1,024 |
| Type depth / type nodes | 16 / 4,096 |
| Trace / static evidence | 8 MiB / 32 MiB |
| Affine goals | 65,536 |
| Premises / columns per goal | 256 / 65 |
| Affine cells | 1,048,576 |
| Elimination rows | 4,096 |

These limits bound different objects. Satisfying one does not waive another. A million items in a map do not require a million stages. The compiler checks the body for an arbitrary legal index and charges the full cardinality when it computes work. Child compilation also consumes the parent's budget. Reusing a child name cannot reset that budget.

### Static evidence

A frame is a big-endian unsigned 32-bit byte count followed by exactly that many bytes. Scalar totals use signed 64-bit big-endian integers. Concatenate the following fields without padding.

| Prefix | Fields in wire order |
| --- | --- |
| `VLRS1` | Work, lanes, space, sends, framed authored source, framed host contract, framed trace, framed VGO1 goals, framed W proof |
| `VLENV1` | Framed static evidence, framed price contract, memory, journal, elapsed microseconds, framed aggregate goals, framed aggregate proof |

The trace contains pairs of framed labels and details. Imported judgments appear in traversal order. A verifier receives the expected source and contracts separately, regenerates the evidence and requires byte equality. A valid proof for a different host fails even when the new totals happen to match. Neither prefix grants authority. The C1 transport rules apply separately.

### Pricing a plan

A host can supply a closed `vl-envelope-1` object. Use the following commands with the impact example from P9.

```sh
p=crates/velvet_compiler/tests/fixtures/envelope.json
cargo run --locked -q -p velvet-compiler -- envelope "$f" "$m" "$p" > "$tmp/env"
cargo run --locked -q -p velvet-compiler -- envelope-check "$f" "$m" "$p" "$tmp/env"
```

The object contains the profile, positive limits `memory` and `journal`, and the positive coefficients named below. The workflow supplies the time limit in seconds.

```text
memory_used = base_bytes + lanes × lane_bytes + space × byte_factor
            + work × work_bytes + sends × intent_bytes
journal_used = journal_header + work × journal_per_work + sends × journal_per_send
elapsed_us = start_stop_us + work × work_us + sends × send_us
```

Check each total against its own ceiling, converting seconds to microseconds. For the supplied impact contract the upper estimates are 67,786 bytes of memory, 90,752 journal bytes and 80,800 microseconds. These numbers hold only if the host can justify every price. For example, an unbounded remote wait breaks the time premise. A logical space allowance does not by itself constrain allocator overhead. Use `envelope-smt` with the same three inputs to audit the arithmetic.


# Part A · Compact programs

These are test profiles of the `velvet` command. [Other formats](#other-formats) gives their standing.

The compact compiler accepts three small programs. A **gate** makes a decision about four facts. A **review** applies that decision to successive rounds for each record. A **fold** summarizes the results. A host can use one program on its own or pass the review output straight to a fold.

## A1. Reading a compact file

A host chooses one of the three entry points before reading the source. The file cannot change that choice. A proof, declaration or claimed identity inside a file cannot supply missing authority. Reject unknown names, duplicate keys, incomplete proofs and timeouts. There is no fallback parser, privileged flag or policy override.

A compact source file contains at most 1,024 UTF-8 bytes. Spaces in the grammar are literal. `LF` is byte 0x0a and must appear after the last line. Reject tabs, blank lines, comments, extra keys and alternative escapes.

In the grammar, adjacent terms concatenate, parentheses group terms and braces repeat a term zero or more times. Outside strings, brackets denote optional syntax except for the decimal character classes in `pos`. The fold production appears in A4.

```ebnf
file      = (gate | review | fold) EOF
gate      = "wf name=qa1 to=1s max_bytes=1024 start=g" LF
            "node g kind=choice uses=[] sets=[]" LF
            "  when cond=(" formula ") succeed=true" LF
            "  else succeed=false" LF
formula   = clause { "&&" clause }
clause    = atom | "(" atom "||" atom { "||" atom } ")"
atom      = "in.clean" | "in.owner" | "in.review" | "in.tests"
review    = "wf name=review start=batch" LF
            "node batch kind=map uses=[] sets=[]" LF
            "  map mode=lane items=in.rows max_items=" pos " conc=" pos LF
            "  processor start=round" LF
            "  ok succeed=res" LF
            '  err on=[*] class=invalid fail="InvalidBatch" cause="rejected"' LF
            "node round kind=loop uses=[] sets=[]" LF
            "  loop max=" pos " test=qa1_owner until=true exhausted=deny" LF
pos       = [1-9] { [0-9] }
```

A positive decimal must fit u32. The compact review header describes local computation only. Its failure arm rejects the entire malformed input. The CLI reports an error code. The gate's one-second timeout is fixed metadata. The compact implementation has no wall-clock watchdog.

## A2. A decision about four facts

The following gate allows a clean change when tests pass and either its owner or a reviewer approves it.

```text
wf name=qa1 to=1s max_bytes=1024 start=g
node g kind=choice uses=[] sets=[]
  when cond=(in.clean&&(in.owner||in.review)&&in.tests) succeed=true
  else succeed=false
```

The input is a byte in 0..15. Interpret false as zero and true as one. The row number is `clean + 2·owner + 4·review + 8·tests`. Row 11 represents a clean change with owner approval and passing tests. The gate above allows it. Row 9 lacks either approval and fails.

Inside a clause, alternatives must be distinct and sorted by ASCII name. To form a clause key, remove `in.` and parentheses, then join the remaining names with a vertical bar. Sort clauses by their keys and reject duplicate clauses or any clause that contains all the alternatives of another. The normalized form is `qa1`, one space and the keys separated by single spaces. Allow at most 160 bytes, six clauses and four alternatives per clause.

A clause is true if any of its alternatives is true. Every clause must be true for the gate to allow the row. Check both implications on all 16 rows before lowering.

```text
clean ∧ tests ∧ review ⇒ allow
allow ⇒ clean ∧ tests ∧ (owner ∨ review)
```

Then run the two-step lowered workflow on all 16 rows. It must finish in exactly two steps with the same Boolean each time as the reference formula on that row. Bit i of the resulting u16 mask is the decision for row i. Only two masks satisfy the rules, `a000` and `a800` in hexadecimal. The first requires reviewer approval. The second also accepts owner approval. A host that requires one policy must pin its mask. The source cannot establish that anyone approved a real change.

## A3. The first successful round

Suppose the host allows eight rounds. If the first successful round for a record is the second, write the byte 2. If none succeeds, write zero. The positions in the output follow the record order.

| Parameter | Meaning | Limit |
| --- | --- | --- |
| N | Maximum records | 1..1,000,000 |
| C | Active records per window | 1..min(N, 10,000) |
| R | Rounds per record | 1..64 |
| N·R | Gate evaluations reserved | At most 8,000,000 |

Reject a zero, a sign, leading zeroes, overflow or a missing parameter. The host supplies n consecutive records, where `0 ≤ n ≤ N`. Each record is exactly R bytes. Before writing any output, validate every byte in 0..15, including the rounds after an early approval. For record i, find the smallest j in 1..R for which the pinned `a800` gate accepts byte `i·R+j−1`. Write j or zero. A denial is an ordinary result. Invalid input is a fault.

Process windows of at most C records. Each round advances every unfinished record at most once, reducing its remaining rounds. A window advances by at least one record. No record may change another record or observe its partial output. The executor uses caller-owned buffers with no allocation in `execute` and no auxiliary queue per item. Discard the whole output on error.

The CLI holds the bounded input and output in memory. The largest example uses 8,000,000 input bytes and 1,000,000 output bytes before overhead. C bounds logically active records. The compact executor runs on one thread. See B7 for distributed processing.

## A4. A typed fold

A review result of `[2,1,0]` means two records were approved and one was denied. With predicate `x>0`, the count is 2, all is false and any is true.

```ebnf
fold      = "wf name=fold start=f" LF
            "node f kind=fold uses=[] sets=[]" LF
            "  fold items=in.rows max=" pos " item=u8[" nat ".." nat "] " reducer LF
            "  ok succeed=res" LF
nat       = "0" | pos
reducer   = "acc=u32 seed=0 step=(" pred "?a+1:a)"
          | "acc=bool seed=true step=(" pred "&&a)"
          | "acc=bool seed=false step=(" pred "||a)"
pred      = "x" ("==" | "!=" | "<" | "<=" | ">" | ">=") nat
```

The step sees the element `x` and accumulator `a`. Its type is `Item → A → A`. The seed determines A and the fold returns A. Count increments on a match. All combines matches with conjunction and Any with disjunction. For an empty input these return 0, true and false respectively. If the host needs proof that at least one record exists, require a nonempty input separately.

Require `1 ≤ max ≤ 1,000,000`, `0 ≤ lo ≤ hi ≤ 64` and a comparison literal in 0..64. The declared interval must be entirely within the grant. The accumulator, seed and operation must match one complete production. No imports, callbacks, wildcards, hidden state, effects or operator overloading are available.

Compile the predicate to a 65-bit truth table. Validate the full input before reducing, even when a Boolean result is already determined. An invalid byte aborts without a result. The executor traverses the validated slice in reverse, using the right fold in B5. It needs at most two passes and constant auxiliary space. Use checked addition. The count cannot exceed the input length.

## A5. Trying the compact profiles

Run these commands from the Velvet checkout.

```sh
cargo build --locked -p vb_compile --bin velvet
d=crates/vb_compile/examples/dense
target/debug/velvet check "$d/gate.vl"
target/debug/velvet run "$d/gate.vl" 11
target/debug/velvet check "$d/review.vl"
target/debug/velvet run "$d/review.vl" "$d/rounds.rows" | od -An -tu1
target/debug/velvet run "$d/count.vl" "$d/decisions.rows"
target/debug/velvet run "$d/all.vl" "$d/decisions.rows"
target/debug/velvet run "$d/any.vl" "$d/decisions.rows"
bash scripts/check-velvet-vl.sh
```

The host entry points are `vb_compile::vl::compile`, `compile_batch` and `compile_fold`. Each takes bytes and yields its own opaque plan. The fold returns `FoldValue::Count(u32)`, `FoldValue::Bool(bool)` or an error. The CLI prints a decimal integer or a lowercase Boolean followed by LF. A failed write may leave partial bytes. Check exit status before using the result.

The compact tests enumerate 166 canonical formulas over all 16 rows and all 65,536 truth tables. They also cover row bytes, malformed inputs and a million denials. The CEL and Dhall reference vectors are fixed test data. To reproduce them separately, run `(cd verification/velvet-fold && go run .) | cmp - crates/vb_compile/examples/dense/fold-vectors.txt`. Neither the compiler nor its test gate needs CUE.

# Implementation notes

The plan compiler covers Part P. Use [P9](#p9-checking-a-plan) to compile and replay a plan. Its evidence profile extends the offline tools and leaves the C1 interchange version unchanged.

To prove a Flow workflow today, use the commands in [L2](#l2-proving-a-dense-workflow). The older Rust examples in this section use two separate legacy grammars that are neither Flow nor the dense form in Part L. These commands print the spelled-out source or check the corresponding policy and bounds. They never start a workflow.

```sh
d=docs/velvet-1/dense
cargo run --locked -p vb_compile --bin velvet-proof -- expand-score "$d/score.vl"
cargo run --locked -p vb_compile --bin velvet-proof -- dense-score "$d/score.vl"
cargo run --locked -p vb_compile --bin velvet-proof -- expand-review "$d/review.vl"
cargo run --locked -p vb_compile --bin velvet-proof -- dense-review "$d/review.vl"
```

The general Flow language and its executable subsets have different boundaries. The compact `velvet` command executes Part A. The Rust `velvet-proof` command keeps the earlier family commands and adds independent arithmetic replay for the general generator.

| Check | What it accepts today |
| --- | --- |
| Dense Flow | All twelve node kinds, B2 expressions, derived contracts and pipelines |
| General offline generator | Typed graph traversal, path refinements, effect contracts, structural costs, induction, checked affine search and replay |
| Structural checker | Spelled-out Flow. The B2 grammar and selected graph, scope, policy and ordering rules. [What runs today](#what-runs-today) lists what it misses |
| Native Rust expressions | Bounded Boolean, Int and Text expressions, list literals with inferable element types, closed input projections, typed lookup, collection methods, conditionals and selected right folds |
| Native output contracts | Scalar interval and length containment, Boolean types and literal label alternatives, including conditional branches |
| Native affine checker | D2 implications and ordered D7 proofs with an empty invariant table under trusted VGO1 goals |
| Scoring graph | The legacy scoring example’s fixed graph and input schema with a checked points expression and numeric annotation |
| Review graph | The B12 source template parameterized by item, concurrency and round ceilings. Index, iteration, count and window arithmetic under its stated input contract |
| Independent checks | Rust arithmetic replay, Z3 checks of generated implications and portable laws, Verus proofs of selected policy functions and lemmas |

For instance, the native fold checker proves sums, conditional counts and accumulator types preserved by a step. It can refuse a valid order-sensitive recurrence that requires a stronger invariant. The offline profile leaves full D7 invariant tables, complete platform contracts and a distributed runtime outside its scope. The proof command does not authorize calls, guarantee a deadline or grant execution rights.

From the repository root, try the two compiler checks.

```sh
cargo run --locked -p vb_compile --bin velvet-proof -- score docs/velvet-1/valid/score.vl
cargo run --locked -p vb_compile --bin velvet-proof -- review docs/velvet-1/valid/review-flow.vl
```

The first prints the inferred interval `Int(0, 10000)`. The second checks the iteration subtotal against a budget of nine million. The checked input shape and permissions are assumptions of these examples. In a deployment the host must establish them independently.

# Appendix · Compatibility and design references

## Amazon States Language

When translating an [ASL state machine](https://states-language.net/spec.html), first establish the maximum number of visits to each state. A back edge that might run forever has no direct Velvet equivalent. A bounded retry or counted loop may express the intended behavior. The tables describe the mapping for the bounded subset. In the status column, **live** means that a compact program runs it. No Flow node runs today.

A translator must prove bounds for dynamic timeouts and concurrency and specialize them to permitted constants. Reject a conversion whose meaning depends on an unavailable JSONata operation or service contract. Part B defines the permitted behavior. Any call still requires a host grant.

| ASL state | Velvet equivalent | Required behavior and current status |
| --- | --- | --- |
| Pass | pass | Immutable assignment, literal or projected output, no effects. Internal lowering only. |
| Task | task or http | Request/response, synchronous job and callback with linear ticket. Pending. |
| Choice | choice | Ordered first match, exhaustive fallback and typed guards. Boolean gate live. |
| Wait | wait | Relative duration or absolute UTC timestamp, bounded by parent deadline. Pending. |
| Succeed | succeed | Terminal typed result. Boolean and batch results live. |
| Fail | fail | Stable error and cause with controlled disclosure. Batch rejection live, general payload pending. |
| Parallel | parallel | Isolated branches, ordered join, failure and cancellation. Pending. |
| Map | map | Independent processors and ordered results. Local review profile live. General inline and distributed execution pending. |

| ASL contract | Velvet disposition |
| --- | --- |
| Comment, Version, StartAt, States, TimeoutSeconds, QueryLanguage | External descriptive metadata, pinned version, start, declarations, finite deadline and one pure expression language. Reject interpreter selection. |
| Type, Next, End, Default | kind, explicit target, terminal outcome, mandatory fallback. No implicit fallthrough. |
| InputPath, Parameters, ResultSelector, ResultPath, OutputPath | Ordered typed projection, request construction, response transformation, immutable merge and final projection. Preserve null-discard versus absent-field semantics explicitly. |
| Arguments, Assign, Output | Frozen request bindings, simultaneous successor assignments and independently computed output. No same-step assignment visibility. |
| Variables, context, reserved states data | Separate namespaces for input, lexical variables, successful result, error and recorded context. Restrict item fields to item selection and tokens to designated task calls. |
| JSONPath reference paths and templates | Resolve fields and indexes statically, bind optional paths explicitly. Translate dynamic keys only when a bounded schema proves them safe. |
| JSONata condition and expressions | Translate the pure statically bounded subset from B5. Reject implicit flattening unless represented explicitly. Reject unbounded traversal, runtime evaluation and injected functions. |
| Choice comparison family | Typed Boolean equality, numeric, string and timestamp equality and order, literal or path operands, presence, null and type tests, glob, And, Or and Not. Preserve type-mismatch behavior only via explicit guards. |
| Seconds, SecondsPath, Timestamp, TimestampPath | Checked seconds or typed timestamp and bounded dynamic projection. Pin precision, clock source and replay observation. |
| Resource, Credentials, TimeoutSecondsPath, HeartbeatSecondsPath | Registered action, host-owned credential handle, positive upper bound and heartbeat shorter than timeout. Dynamic expressions require range evidence. |
| ErrorEquals, Retry, Catch | Ordered classification and handling. Explicit retry count, interval, backoff, cap and jitter. Preserve original error when handling fails. |
| Parallel Branches | Explicit owner IDs, independent slot namespaces, exact input copies, deterministic output ordering and bounded cancellation. |
| Items, ItemsPath, ItemReader, ItemSelector | Bounded source or typed selection, per-item projection, index or key and source context. |
| ItemBatcher, ItemProcessor, Iterator | Bound items and bytes per batch. Resolve modern and legacy processors to one owned graph. Reject mixed declarations. |
| MaxConcurrency and dynamic equivalents | Require positive cap proved against host limits. Never use zero to mean unlimited. |
| ProcessorConfig, Mode, ExecutionType, Label | Local lanes or isolated child runs with pinned durability, unique labels and per-child authority. |
| ToleratedFailureCount, ToleratedFailurePercentage and path forms | Typed thresholds with deterministic counting and overflow-safe percentage comparison. Require explicit policy. |
| ResultWriter and transformation options | Typed bounded sink, ordered offsets, framed format, replay-safe writes and failure reporting. |
| Error, Cause and dynamic paths | Typed sanitized terminal errors. Reject secret-dependent public messages. |
| State revisits and service redrive | Counted loop, immutable original ceiling, persisted remaining budget and explicit replay policy. Never infer fresh authority from restart. |

[Distributed Map](https://docs.aws.amazon.com/step-functions/latest/dg/state-map.html) separates inline iteration from child workflows. Velvet's 10,000-lane test does not exercise an AWS service. [Integration patterns](https://docs.aws.amazon.com/step-functions/latest/dg/connect-to-resource.html) require independent host adapters. Service-specific IAM, S3 readers, HTTP, job polling and callback delivery have no automatic equivalent in a pure evaluator.

**Intrinsic coverage.** The following is the target lowering inventory for [ASL intrinsics](https://docs.aws.amazon.com/step-functions/latest/dg/intrinsic-functions.html). None of these names authorizes a call in the three executable profiles.

| Source function family | Target operation |
| --- | --- |
| Array, ArrayPartition, ArrayContains, ArrayRange | Bounded constructor, positive partition size, structural membership, checked nonzero stride and limit |
| ArrayGetItem, ArrayLength, ArrayUnique | Option lookup with explicit failure mapping, length, stable deduplication |
| Base64Encode, Base64Decode, Hash | Total size-capped pure byte operations with pinned algorithms and error results |
| JsonMerge, StringToJson, JsonToString | Closed shallow merge, explicit JSON conversions confined to an authorized boundary |
| MathAdd, MathRandom | Checked i32 addition with explicit conversion policy, separately recorded randomness |
| StringSplit, Format, UUID | Bounded delimiter split, checked template with maximum expansion, recorded ID creation |

**Failures.** Follow the [Step Functions error catalog](https://docs.aws.amazon.com/step-functions/latest/dg/concepts-error-handling.html) when translating. Distinguish timeout, heartbeat, HTTP socket, task failure, permissions, query evaluation, data limit, item reader, result writer and threshold failures. Do not translate a wildcard into permission to swallow engine faults. Treat unrecognized service exceptions as explicit typed adapter failures. Subscription and storage identities must use the actual Velvet registry.

## Gleam

The [Gleam tour](https://tour.gleam.run/) introduces pattern matching, functions and types through small examples. This index follows the [63 lessons in the referenced edition](https://github.com/gleam-lang/language-tour/tree/c033cc1fd8dbcad321e94011fa8faf5346fb5395/src/content). Look up a familiar idea here, then use the corresponding Velvet rule.

**Live** means an executable compact profile implements the concept. **Partial** covers a restricted compiler or execution feature. **Adapt** gives the Velvet spelling or representation. **Plan** identifies a feature that still needs general implementation. **Exclude** marks a deliberate restriction.

| # | Gleam lesson | Status | Velvet mapping |
| --- | --- | --- | --- |
| 1 | hello world | Adapt | Host tool receives a typed result. No ambient printing. |
| 2 | modules | Plan | Host-pinned action and type namespaces. |
| 3 | unqualified imports | Exclude | Always qualify external names. Reject implicit imports. |
| 4 | type checking | Partial | Compile closed schemas before execution. The expression checker also understands intervals, bounded lists and closed input records. |
| 5 | ints | Partial | Checked i64 operators with inferred bounds. |
| 6 | floats | Plan | Finite f64 only, with no implicit mixing of numeric types. |
| 7 | number formats | Live | Canonical decimal without signs, leading zeroes or alternative bases for bounds. |
| 8 | equality | Plan | Structural comparison of like-typed values. Keep absent distinct from null. |
| 9 | strings | Partial | Bound UTF-8 values by encoded bytes. Check literal labels against closed alternatives. |
| 10 | bools | Live | Four Boolean inputs, positive conjunctions and disjunctions, terminal true or false. |
| 11 | assignments | Plan | Immutable entry snapshot, simultaneous writes, no partial updates. |
| 12 | discard patterns | Adapt | Explicit discard only for unrestricted values. Never discard tokens or failures. |
| 13 | type annotations | Plan | Bind input and output types in a pinned host schema. |
| 14 | type imports | Plan | Resolve schema IDs through the host registry, never the source filesystem. |
| 15 | type aliases | Plan | Expand acyclic aliases before type checking. Limit expansion depth. |
| 16 | blocks | Adapt | Lower scopes to explicit node ownership and target IDs. |
| 17 | lists | Partial | Typed expressions track list lengths and element bounds. |
| 18 | constants | Plan | Acyclic constant pool with a bound on expanded bytes. |
| 19 | functions | Adapt | Closed typed pure intrinsics and named effectful tasks. |
| 20 | higher order functions | Adapt | Enumerated processor IDs only. Forbid first-class executable payloads. |
| 21 | anonymous functions | Exclude | Require a named graph with explicit captures. |
| 22 | function captures | Plan | Derive capture set, compare to uses, forbid outer child-run slots. |
| 23 | generic functions | Plan | Specialize finite type instances at compile time with a code-size limit. |
| 24 | pipelines | Adapt | Chain collection methods, as in `xs.filter(x,p).map(x,e)`. Only legacy dense Flow has `\|>`. |
| 25 | labelled arguments | Live | Fixed-order named fields with a single spelling. |
| 26 | label shorthand syntax | Exclude | Require full keys and values on every declaration. |
| 27 | documentation comments | Plan | Whole-line comments in edition 1.6, outside the canonical source. |
| 28 | deprecations | Plan | Reject retired versions at admission. Bind active schemas to replay. |
| 29 | case expressions | Partial | The Boolean choice requires both arms. Add exhaustive tagged unions. |
| 30 | variable patterns | Plan | Bind fresh immutable names in a selected branch. |
| 31 | string patterns | Plan | Bound prefix matching and glob evaluation by bytes and operations. |
| 32 | list patterns | Plan | Statically bounded empty or nonempty split. Require a remainder case. |
| 33 | recursion | Exclude | Use a compiler-owned decreasing counter. No recursive invocation. |
| 34 | tail calls | Adapt | Lower approved repeat forms to counted transitions only. |
| 35 | list recursion | Partial | Bounded map for independent records. Count, All and Any are typed bounded folds. |
| 36 | multiple subjects | Plan | Match tuples via product types with bounded coverage checking. |
| 37 | alternative patterns | Plan | Require equal bindings for alternative arms. Detect shadowing. |
| 38 | pattern aliases | Plan | Bind aliases to immutable values. Linear types cannot be aliased. |
| 39 | guards | Partial | Pure Boolean guards with an explicit fallback. Restrict effects and cost. |
| 40 | tuples | Plan | Closed product with ordered positional fields and static arity. |
| 41 | custom types | Plan | Closed tagged unions with a finite constructor set and bounded payloads. |
| 42 | records | Plan | Canonical closed records sorted by field ID with no duplicate keys. |
| 43 | record accessors | Plan | Compile known fields to typed projections. No unchecked dynamic indexing. |
| 44 | record pattern matching | Plan | Require known tags and field coverage. Reject nonexhaustive patterns. |
| 45 | record updates | Plan | Build new immutable records and preserve taint. No in-place mutation. |
| 46 | generic custom types | Plan | Bound specialization and recursive depth or reject the type. |
| 47 | nil | Plan | Use a unit outcome distinct from null and None. |
| 48 | results | Partial | Explicit success and failure paths. General typed Result is pending. |
| 49 | bit arrays | Adapt | Length-bounded host binary schemas with explicit endianness. No arbitrary casts. |
| 50 | standard library package | Adapt | Pin a versioned intrinsic catalog. No package installation during a run. |
| 51 | list module | Partial | Bounded map and filter expressions have static checks. Three compact reducers execute today. |
| 52 | result module | Plan | Require typed result mapping and explicit propagation or failure. |
| 53 | dict module | Plan | Bound keys, values and total bytes. Iterate in canonical key order. |
| 54 | option module | Partial | Checked lookup with a typed default. General exhaustive matching remains pending. |
| 55 | opaque types | Partial | Only the compiler constructs Gate and Batch. Extend to tickets and secrets. |
| 56 | use | Adapt | Represent continuations as named success or error edges. No implicit callbacks. |
| 57 | todo | Exclude | Reject incomplete programs. |
| 58 | panic | Exclude | Reject agent-triggered panic. Return typed domain errors. |
| 59 | let assert | Adapt | Replace partial destructuring with checked matching and failure routing. |
| 60 | bool assert | Adapt | Use checked predicates with an explicit failure outcome. |
| 61 | externals | Adapt | Only host-registered actions with exact effects and capabilities. |
| 62 | multi target externals | Adapt | Pin a compatible adapter before admission. No target-specific source branches. |
| 63 | external gleam fallbacks | Exclude | No silent fallback. An alternate implementation needs a reviewed contract. |
