# The Flowlang Specification

Language edition 1.6

This document defines the language. [Flowlang status](flowlang-status.md) records what the tools in this repository implement.

## Contents

- [Introduction](#introduction)
- [Notation](#notation)
- [Source code representation](#source-code-representation)<br>[Source limits](#source-limits)
- [Lexical elements](#lexical-elements)<br>[Comments](#comments) · [Tokens](#tokens) · [Reserved names](#reserved-names)
- [Program structure](#program-structure)<br>[Ordering and omission](#ordering-and-omission) · [Graphs](#graphs) · [Slots](#slots) · [Declared reads and writes](#declared-reads-and-writes) · [Routes](#routes) · [Triggers](#triggers)
- [Types](#types)<br>[Kinds and their values](#kinds-and-their-values) · [The value lattice](#the-value-lattice) · [Meet rules](#meet-rules) · [Records](#records) · [Patterns](#patterns) · [Defaults](#defaults) · [Type declarations](#type-declarations) · [Host types and effective types](#host-types-and-effective-types) · [Deciding inclusion](#deciding-inclusion) · [Joining control paths](#joining-control-paths) · [Logical size](#logical-size) · [Decoding JSON](#decoding-json)
- [Constants](#constants)
- [Expressions](#expressions)<br>[Grammar of expressions](#grammar-of-expressions) · [Names in scope](#names-in-scope) · [Evaluation](#evaluation) · [Operators](#operators) · [Case](#case) · [Folds](#folds) · [Macros](#macros) · [Context values](#context-values) · [Cost](#cost)
- [Built-in functions](#built-in-functions)<br>[General](#general) · [Numbers](#numbers) · [Lists](#lists) · [Dictionaries and records](#dictionaries-and-records) · [Text](#text) · [Encoding, hashing and JSON](#encoding-hashing-and-json) · [Time functions](#time-functions) · [Transformations](#transformations)
- [States](#states)<br>[Common clauses](#common-clauses) · [Pass](#pass) · [Choice](#choice) · [Wait](#wait) · [Succeed](#succeed) · [Fail](#fail) · [Task](#task) · [HTTP](#http) · [Parallel](#parallel) · [Map](#map) · [Reduce](#reduce) · [Loop](#loop) · [Call](#call) · [Ask](#ask) · [Event](#event) · [Observe](#observe) · [Report_fail](#report_fail)
- [Execution](#execution)<br>[Runs](#runs) · [Steps](#steps) · [Deadlines](#deadlines) · [Cancellation](#cancellation) · [Evaluation and commit](#evaluation-and-commit)
- [Effects](#effects)<br>[Operation identity](#operation-identity) · [Intent and outcome](#intent-and-outcome) · [Repeating an effect](#repeating-an-effect) · [Unresolved effects](#unresolved-effects)
- [Errors](#errors)<br>[Error names](#error-names) · [Hard faults](#hard-faults) · [Propagation](#propagation)
- [Durability](#durability)<br>[History](#history) · [Resume](#resume) · [Redrive](#redrive)
- [The host contract](#the-host-contract)<br>[Limits](#limits) · [Grants](#grants) · [Public data](#public-data) · [Program identity](#program-identity)
- [Verification](#verification)<br>[Admission](#admission) · [Verification conditions](#verification-conditions) · [Symbolic values](#symbolic-values) · [Accumulators and carries](#accumulators-and-carries) · [Maps of any size](#maps-of-any-size) · [Budgets](#budgets) · [The logic](#the-logic) · [Determinism](#determinism) · [Evidence](#evidence) · [When the check runs](#when-the-check-runs) · [Diagnostics](#diagnostics)
- [Strictness](#strictness)<br>[What the guarantee covers](#what-the-guarantee-covers) · [What the guarantee does not cover](#what-the-guarantee-does-not-cover)
- [Conformance](#conformance)<br>[Checkers](#checkers) · [Runtimes](#runtimes) · [Hosts](#hosts)
- [Compatibility](#compatibility)
- [Appendix A: Step Functions parity](#appendix-a-step-functions-parity)
- [Appendix B: JSONata parity](#appendix-b-jsonata-parity)
- [Appendix C: Diagnostic codes](#appendix-c-diagnostic-codes)
- [Appendix D: Worked programs](#appendix-d-worked-programs)
- [Appendix E: Complete grammar](#appendix-e-complete-grammar)
- [Appendix F: Canonical encoding](#appendix-f-canonical-encoding)

## Introduction

Flowlang, or Flow for short, is a language for durable workflows. A program is one text file with the suffix `.vl`. It describes a graph of typed states that compute values, choose paths, wait, call services, fan out over collections and end in a result or a failure.

Flow has three parts.

- **States** control execution. They cover the work of every state in the [Amazon States Language](https://states-language.net/spec.html), and each has an exact bound. [Appendix A](#appendix-a-step-functions-parity) maps every ASL construct and lists the few that Flow leaves out.
- **[Flow expressions](#expressions)** compute on data. They are pure and total. Types form a lattice in the manner of [CUE](https://cuelang.org/docs/concept/the-logic-of-cue/), operators and macros follow [CEL](https://github.com/cel-expr/cel-spec/blob/master/doc/langdef.md), and folds follow [Dhall](https://docs.dhall-lang.org/references/Built-in-types.html).
- **[Verification](#verification)** decides whether a program may run. A checker generates proof obligations from the program and discharges them with a pinned build of Z3. A program with one undischarged obligation does not run.

The author of a program is not trusted. The author may be a language model. A **host**, which is trusted, supplies a [host contract](#the-host-contract) that fixes what the program may receive, return, call and spend. Nothing written in a program can widen the contract.

This is a complete program. It divides two numbers and returns zero when the divisor is not positive.

```vl
wf v=1 edition=1.6 name=divide to=2s max_bytes=4096 root=main
graph main input=request result=quotient start=guard
node guard kind=choice uses=[in.divisor] sets=[]
// A divisor of zero or less has no quotient here.
  when cond=(in.divisor<=0) set=[] succeed=0
  else set=[] next=calculate
node calculate kind=succeed uses=[in.divisor,in.value] sets=[]
  succeed out=in.value/in.divisor
```

The division is legal because the only edge into `calculate` carries the fact `in.divisor>0`. Without the `guard` state the checker refuses the program with `E_DIV_ZERO`.

## Notation

The syntax is given in Extended Backus-Naur Form, in the notation that the [Go specification](https://go.dev/ref/spec#Notation) uses.

```text
Syntax      = { Production } .
Production  = production_name "=" [ Expression ] "." .
Expression  = Term { "|" Term } .
Term        = Factor { Factor } .
Factor      = production_name | token [ "…" token ] | Group | Option | Repetition .
Group       = "(" Expression ")" .
Option      = "[" Expression "]" .
Repetition  = "{" Expression "}" .
```

`|` separates alternatives, `()` groups, `[]` marks an optional part and `{}` marks a part repeated zero or more times. `a … b` is any one character from `a` through `b`.

Terminals stand between double quotes or back quotes and match byte for byte. **Spaces inside a terminal are part of it.** Nothing is skipped between terminals, so `"  pass"` is two spaces and then four letters. Production names in lower case are tokens. A token takes the longest match.

[Appendix E](#appendix-e-complete-grammar) collects every production. The word **must** states a requirement. A program that breaks one is refused with the named code. Every code is an error. Flow has no warnings.

## Source code representation

Source text is Unicode encoded in UTF-8, with no byte order mark. Text is not normalized. Two strings are equal only when their scalar values are equal.

```ebnf
newline      = "\n" .
unicode_char = /* any Unicode scalar value except U+0000…U+001F and U+007F */ .
lower        = "a" … "z" .
upper        = "A" … "Z" .
digit        = "0" … "9" .
nonzero      = "1" … "9" .
```

1. Every line ends with LF, including the last. CR, tabs and every other control character are forbidden.
2. Blank lines and trailing spaces are forbidden.
3. Indentation is part of the syntax. A clause line starts with exactly two spaces. Every other line starts in the first column.
4. One space separates fields. No other space may appear outside a string literal or a comment.

Each rule gives one spelling for one meaning, so a reviewer and a checker read the same program. A violation is `E_SYNTAX`. Bytes that are not UTF-8 are `E_UTF8`.

### Source limits

A checker tests each limit before it allocates. A host may lower a limit and cannot raise one. Excess is `E_SIZE`.

| Measure | Maximum |
| --- | ---: |
| Source bytes, comments included | 1,048,576 |
| Bytes on one line, including LF | 16,384 |
| Graphs | 256 |
| States across all graphs | 4,096 |
| Levels of graph ownership, counting the root | 16 |
| Type declarations | 256 |
| Constants | 256 |
| Fields in one record | 64 |
| Entries in one `uses`, `sets` or `set` list | 64 |
| Branches, choice arms, retriers or handlers on one state | 64 |
| Nesting depth of a type after expansion | 16 |
| Operators and calls on one path of an expression tree | 32 |
| Nested parentheses | 32 |
| Tokens in one expression | 4,096 |
| Bytes in one numeric token | 64 |

## Lexical elements

### Comments

A comment is a whole line whose first two bytes are `//`.

1. Comments may appear anywhere after the header, including between the clause lines of one state. The header is always the first line.
2. An indented `//`, a `//` after other text and a block comment are errors.
3. The **canonical source** is the file with every comment line removed, LF included. Parsing, [identity](#program-identity), approval and proof all use the canonical source.
4. Diagnostics count lines in the file as written.

A comment has no effect on a program. No tool may act on its words or treat it as evidence of what a reviewer approved.

### Tokens

```ebnf
name           = lower { lower | digit | "_" } .
unsigned       = "0" | nonzero { digit } .
positive       = nonzero { digit } .
signed         = "0" | [ "-" ] positive .
decimal        = unsigned "." digit { digit } .
signed_decimal = [ "-" ] decimal .
seconds        = positive "s" .
factor         = positive [ "." digit [ digit ] ] .
text           = `"` { text_char | escape } `"` .
text_char      = /* any unicode_char except U+0022 and U+005C */ .
escape         = `\` ( `\` | `"` | "n" | "r" | "t" ) .
error_code     = upper { upper | lower | digit | "_" } | status [ ".." status ] .
status         = ( "1" | "2" | "3" | "4" | "5" ) digit digit .
```

A `name` has at most 64 bytes and does not end in two underscores. An `error_code` has at most 64 bytes.

A `seconds` token is a number of whole seconds. A `factor` is a positive decimal with at most two digits after the point.

### Reserved names

| Names | Cannot be used as |
| --- | --- |
| `true`, `false`, `null`, `unit`, `none` | Any declared name |
| `in`, `v`, `c`, `res`, `err`, `ctx`, `item`, `index`, `carry`, `type` | A slot or a bound name |
| `bool`, `int`, `float`, `str`, `bytes`, `instant`, `list`, `dict`, `tuple`, `option`, `result`, `variant`, `len`, `problem` | A type name |

A name has no meaning outside its namespace. A graph, a state, a type, a constant and a slot may share a spelling. Breaking a rule in this section is `E_SYNTAX`.

## Program structure

```ebnf
SourceFile = Header [ Trigger ] { TypeDecl } { ConstDecl } Graph { Graph } .
Header     = "wf v=1 edition=1.6 name=" name " to=" seconds
             " max_bytes=" positive " root=" name newline .
Graph      = "graph " name " input=" name " result=" name " start=" name newline
             State { State } .
State      = "node " name " kind=" ( Pass | Choice | Wait | Succeed | Fail | Task | Http
           | Parallel | Map | Reduce | Loop | Call | Ask | Event | Observe | ReportFail ) .
Uses       = " uses=" Contracts " sets=" Contracts newline .
Contracts  = "[" [ Contract { "," Contract } ] "]" .
Contract   = name { "." name } [ ":(" Type ")" ] .
```

| Header field | Meaning | Limits |
| --- | --- | --- |
| `v=1` | The source family. Always 1. | |
| `edition` | The edition of this specification the file is written for | Exactly `1.6`. Any other value is `E_PROFILE`. |
| `name` | The program's name | |
| `to` | The deadline of a run, in seconds from its accepted start | Within the host's limit |
| `max_bytes` | The largest [logical size](#logical-size) of any one value | Within the host's limit |
| `root` | The graph that runs first | |

Declarations appear in the order of the `SourceFile` production. Nothing is imported, included, generated or conditionally compiled.

### Ordering and omission

1. `uses`, `sets`, `set` and `caps` entries, record fields, type declarations and constant declarations must be sorted by strictly increasing ASCII bytes. A duplicate is `E_DUPLICATE`. A wrong order is `E_ORDER`.
2. Arms, branches, retriers, handlers and list items keep the order the author wrote, and that order has meaning. [Case arms](#case) and [error lists](#matching-errors) are sorted, and a wrong order there is `E_CASE` and `E_ORDER`.
3. Fields appear in the order of the grammar. Every field of a clause line is mandatory. A missing or unknown field is `E_SYNTAX`.
4. The grammar marks a few whole lines as optional. The section that defines the line says what its absence means. Absence never grants anything.

### Graphs

A graph is a unit of control with one input, one result and one start state. Its states form a directed acyclic graph through their `next` edges.

1. Every `next` must name a state in the same graph, or it is `E_TARGET`.
2. A cycle of any length is `E_CYCLE`. Repetition is written with [`loop`](#loop), [`map`](#map) or [`reduce`](#reduce).
3. Every state must be reachable from `start`, or it is `E_ORPHAN`.
4. Every path ends in a success or a failure.
5. `root` names a graph that no state uses. Every other graph is used by exactly one branch, processor or loop. A second use is `E_OWNER` and no use is `E_ORPHAN`. Graphs therefore form a tree, and a graph cannot invoke itself.
6. A state name is unique in its graph and a graph name is unique in its file.

A child graph sees only the value passed to it. That value is its `in`. It cannot read its parent's slots. Its result is the only data that returns.

### Slots

A **slot** is an immutable variable of one graph invocation, read as `v.name`.

1. A state writes slots through `set=[...]` on an exit that ends in `next`. Each slot is written once on any path. Writing a slot that exists is `E_SETS`.
2. Every expression in a state reads the slots as they were when the state was entered. `set=[n=in.count,total=v.n+1]` cannot read the new `n`.
3. All assignments of an exit become visible together when the exit commits.
4. Where two edges meet, each must carry the same slot names, and each slot must have compatible types on every edge. The slot's type after the meeting point is the [join](#joining-control-paths) of the incoming types. A mismatch is `E_JOIN`. A missing slot never becomes `null`.

### Declared reads and writes

`uses` lists exactly what a state reads and `sets` lists exactly what it writes.

| Read in the state | Entry in `uses` |
| --- | --- |
| `in` as a whole | `in` |
| `in.user.name` | `in.user.name` |
| `in.rows[0].id` | `in.rows` |
| `v.user.name` | `user` |
| `c.limit`, `res`, `err`, `ctx`, `item`, `index`, `carry` or a bound name | No entry |

An `in` path is the longest run of `.name` selections directly after `in`. Each distinct path is listed once. A missing or surplus entry is `E_USES`.

`sets` lists the slots that every `next` exit of the state writes. Each such exit must write all of them. An exit that ends in `succeed` or `fail` writes none. A mismatch is `E_SETS`.

An entry may carry a [type](#types) in parentheses. In `uses` it is a claim that every value arriving there is in that type. In `sets` it is a claim that every value written is. Both are obligations to be proved. Neither is an assumption, and neither converts a value.

### Routes

An exit from a state is a route.

```ebnf
Route   = " set=[" [ Binding { "," Binding } ] "]" Exit .
Binding = name "=" Expr .
Exit    = " next=" name | " succeed=" Expr | " fail=" Expr " cause=" Expr .
```

| Exit | Effect |
| --- | --- |
| `next=N` | Commits the assignments and enters state `N` |
| `succeed=E` | Ends the graph with result `E`. The `set` list must be empty. |
| `fail=E cause=F` | Ends the graph with a declared failure, as [`fail`](#fail) does. The `set` list must be empty. |

### Triggers

One optional line says what starts a run without a caller.

```ebnf
Trigger = "trigger kind=manual" newline
        | "trigger kind=schedule cron=" text newline
        | "trigger kind=event type=" text newline
        | "trigger kind=webhook" newline .
```

| Line | What starts a run |
| --- | --- |
| No line, or `kind=manual` | Nothing automatic. An authorized caller starts each run. |
| `kind=schedule cron="0 * * * *"` | Each UTC minute that matches the schedule |
| `kind=event type="github.pull_request"` | Each accepted event whose type is exactly this text, of 1–256 bytes |
| `kind=webhook` | Each accepted request at an endpoint the host assigns |

1. The line is a request. The host contract must carry the same trigger with the same text, or the program is refused with `E_TRIGGER`.
2. An adapter outside the run receives the tick, event or request and builds the root input under the host's trigger contract. The input is validated like any other. If it is invalid, no run starts.
3. Each occurrence has a stable identity. The host starts at most one run for each. For a schedule the identity is the scheduled minute.
4. Occurrences are independent and their runs may overlap. A minute that passes while the adapter is down is skipped.
5. An expression cannot read the trigger. An authorized caller may start any admitted program directly, whatever its trigger.

A `cron` text has five fields separated by one space, for minute (0–59), hour (0–23), day of month (1–31), month (1–12) and day of week (0–6, Sunday is 0). A field is a comma-separated list of parts. A part is `*`, a number or an ascending range such as `9-17`. A `*` or a range may end in a step such as `/15`, counted from the start of the range. If neither day field is exactly `*`, a day matches when either does. Otherwise both must. A malformed schedule, or one that can never match, is `E_TRIGGER`.

## Types

A type is a set of values. Types are the whole constraint language of Flow. There is no separate schema, assertion or validation language.

```ebnf
TypeDecl    = "type " name "=" Type newline .
Type        = Alternative { "|" Alternative } .
Alternative = [ "*" ] Meet .
Meet        = TypeTerm { "&" TypeTerm } .
TypeTerm    = "_|_" | "_" | Kind | LiteralType | Bound | LengthBound | TextPattern
            | RecordType | ListType | DictType | TupleType | OptionType | ResultType
            | VariantType | name | "(" Type ")" .
Kind        = "bool" | "int" | "float" | "str" | "bytes" | "instant" | "null" | "unit" .
LiteralType = signed_decimal | signed | text | "true" | "false" .
Bound       = RelOp ( signed_decimal | signed | text | "." name ) .
LengthBound = "len" RelOp unsigned .
TextPattern = ( "=~" | "!~" ) text .
RecordType  = "{" [ "..." | FieldType { "," FieldType } [ ",..." ] ] "}" .
FieldType   = name [ "?" ] [ "@" text ] ":" Type .
ListType    = "list(" Type ")" .
DictType    = "dict(" Type "," Type ")" .
TupleType   = "tuple(" Type { "," Type } ")" .
OptionType  = "option(" Type ")" .
ResultType  = "result(" Type "," Type ")" .
VariantType = "variant(" name ":" Type { "," name ":" Type } ")" .
RelOp       = "==" | "!=" | "<=" | ">=" | "<" | ">" .
```

`&` binds more tightly than `|`.

```vl types
type order={id:str&len<=40&=~"[A-Z0-9\\-]+",lines:list(order_line)&len>=1&len<=100,note?:str&len<=500}
type order_line={cents:int&>=0&<=1000000,sku:str&len<=32}
type port=*8080|int&>=1&<=65535
type radius=int&>0&<=1000
type shape=variant(circle:radius,square:radius)
type window={hi:int&>=.lo,lo:int&>=0}
```

An `order` has an `id` of capital letters, digits and hyphens, 1–100 lines and perhaps a note. A `port` is 8080 unless the data says otherwise. A `window` never ends before it starts.

### Kinds and their values

| Kind | Values |
| --- | --- |
| `bool` | `true` and `false` |
| `int` | Signed 64-bit integers, −2⁶³ through 2⁶³−1 |
| `float` | Finite IEEE 754 binary64 numbers. Negative zero is stored as zero. |
| `str` | Unicode text |
| `bytes` | Binary data |
| `instant` | Whole UTC seconds from `0001-01-01T00:00:00Z` through `9999-12-31T23:59:59Z`. No leap seconds. |
| `null` | The JSON value `null` |
| `unit` | The single value `unit`, used where there is nothing to say |
| record | Named fields |
| `list(T)` | A finite sequence of `T` |
| `dict(K,T)` | A finite map from `str` keys in `K` to `T`, held in increasing key order |
| `tuple(T,...)` | Values at 1–64 fixed positions |
| `option(T)` | `none()` or `some(x)` with `x` in `T` |
| `result(T,E)` | `ok(x)` with `x` in `T`, or `error(y)` with `y` in `E` |
| `variant(a:T,...)` | One of 1–64 named alternatives with its payload |

Kinds are disjoint. An `int` is never a `float`, `null` is not `none()`, and a missing field is neither. No conversion is implicit.

### The value lattice

Types are ordered by inclusion. `A ⊑ B` holds when every value of `A` is a value of `B`.

| Element | Written | Meaning |
| --- | --- | --- |
| Top | `_` | Every value |
| Bottom | `_\|_` | No value |
| Meet, or unification | `A&B` | The values in both. The greatest lower bound. |
| Join, or disjunction | `A\|B` | The values in either. The least upper bound. |
| Literal | `3`, `"us"`, `true` | The one value. A value is a type. |

Meet and join are commutative, associative and idempotent, and each distributes over the other. `_` is the identity of meet and `_|_` is the identity of join. The order in which constraints are written or combined never changes the result.

A declared type, a slot, a graph input or a graph result must not be bottom. A program that makes one is refused with `E_BOTTOM`. An optional field whose type is bottom is a field that must be absent. A list whose element type is bottom is the empty list, if its length allows zero.

### Meet rules

| Operands | Meet |
| --- | --- |
| Two numeric or instant bounds of one kind | The intersection, which may be a union of intervals when `!=` is used |
| Two length bounds | The intersection of the length intervals |
| Two text patterns | The texts that match both |
| Literal and any type | The literal if it is a member, otherwise bottom |
| Two lists | The meet of the element types and of the lengths |
| Two dictionaries | The meet of the key types, of the value types and of the lengths |
| Two tuples of one length | The meet position by position |
| Two options, or two results | The meet of the payloads. An impossible payload removes that alternative. |
| Two variants | The common alternatives, with their payloads met |
| Two [records](#records) | Field by field, as that section defines |
| Different kinds | Bottom |

A bound applies to the kind it is met with. `int&>=0` is an integer bound and `instant&>="2027-01-01T00:00:00Z"` a time bound. A bound, length bound or pattern on a kind it cannot apply to is `E_TYPE`. A length bound applies to `str` and `bytes` (bytes), `list` (items) and `dict` (entries).

Every type has a length bound even where none is written, because `max_bytes` bounds the size of every value.

### Records

A record type is **closed** unless it ends in `...`. A closed record has exactly the fields it names. An open record may have others.

| Meet of | Result |
| --- | --- |
| Closed and closed | Bottom unless both name the same fields. Otherwise closed, with each field met. |
| Closed and open | Closed. The open record's fields must all exist in the closed one. Each is met. |
| Open and open | Open, with the union of the fields |

An open type is a constraint and never the type of a value. Every input, result and slot must have a closed type once the host's type is met. Otherwise it is `E_TYPE`. An unknown field in data is therefore always an error and never ignored.

**Optional fields.** `name?:T` is a field that may be absent. Its value in an expression has type `option(T)`. The meet of `name?:T` and `name:U` is `name:T&U`.

**Wire names.** `user_id@"userId":int` is a field called `user_id` in expressions and `userId` in JSON. Without `@` the two are the same. Two fields with one wire name are `E_DUPLICATE`, and records with different wire names for a field have a bottom meet.

**Sibling bounds.** `.lo` in a bound names a sibling field of the innermost record that encloses it. Both fields must be required and of kind `int` or both `instant`. In `window` above, `hi` is at least `lo` in every value.

### Patterns

A pattern describes a regular language. It always matches the whole text.

```ebnf
pattern     = branch { "|" branch } .
branch      = { piece } .
piece       = unit_match [ "*" | "+" | "?" | "{" unsigned [ "," [ unsigned ] ] "}" ] .
unit_match  = "." | class | "(" pattern ")" | pattern_esc | pattern_char .
class       = "[" [ "^" ] class_item { class_item } "]" .
class_item  = class_char [ "-" class_char ] | pattern_esc .
pattern_esc = `\` ( "d" | "w" | "s" | `\` | "." | "*" | "+" | "?" | "(" | ")" | "[" | "]"
            | "{" | "}" | "|" | "^" | "-" ) .
pattern_char = /* any unicode_char except . * + ? ( ) [ ] { } | \ */ .
class_char   = /* any unicode_char except ] \ ^ - */ .
```

`\d` is an ASCII digit, `\w` an ASCII letter, digit or underscore, and `\s` a space, tab, LF or CR. Repetition counts are at most 1,000. Inside a Flow text literal a backslash is written `\\`.

There are no anchors, back references, look-around, capture groups or flags. Because every pattern denotes a regular language, emptiness, intersection and inclusion are decidable, and a checker decides them by automaton construction. A pattern whose minimal automaton needs more than 4,096 states is `E_PATTERN`.

### Defaults

`*` marks one alternative of a join as the default. `*8080|int&>=1&<=65535` is a port that is 8080 when data does not give one.

1. A type with defaults is a pair `⟨V,D⟩`, where `V` is the type and `D ⊑ V` its default part. A type with no mark has `D = _|_`.
2. `⟨V,D⟩ & ⟨W,E⟩ = ⟨V&W, D&E⟩`. In a meet, a side with no mark counts as `⟨V,V⟩`, unless neither side has one. `⟨V,D⟩ | ⟨W,E⟩ = ⟨V|W, D|E⟩`.
3. A default applies only if `D` is exactly one value after every meet, the host's included. If a field relies on a default and `D` is empty or has several values, the program is refused with `E_DEFAULT`.
4. Defaults act in one place. When JSON or adapter data is [decoded](#decoding-json) into a record and a required field is absent, its default is used.
5. Defaults never act on a program. A record expression must write every field. A `null`, an empty text or a value of the wrong type is never replaced.

A default can only choose a value that the host already allows, so it cannot grant anything.

### Type declarations

`type name=T` names a type. A name may be used before its declaration. A reference that reaches itself through any path is `E_CYCLE`, so every type expands to a finite tree. An undeclared name is `E_UNKNOWN`.

One type is predeclared. It describes an [error](#error-values).

```vl types
type problem={cause:str&len<=256,class:str&len<=64,code:str&len<=64,origin:str&len<=64}
```

### Host types and effective types

A host contract names types of its own. Where a name is declared by the host and by the source, the two are met.

```text
effective(T) = host(T) ⊓ source(T)
```

1. A name declared on one side only has that side's type. The root graph's `input` and `result` names must be declared by the host.
2. A source bound, length bound or literal that admits a value the host excludes is `E_WIDEN`. If the host allows 1–60, then `int&>=5&<=15` is accepted and `int&>=5&<=90` is refused. Flow never clips a request to fit.
3. An unstated bound adds no restriction and is not a widening.
4. A source field that a closed host record does not have is `E_WIDEN`. To restrict some fields and leave the rest, write an open record: `type request={divisor:int&>=1,...}`.
5. A run's input is validated against the effective type. Narrowing an input type makes the program refuse more inputs.

The effective type is never larger than the host's type. That is a property of meet, not a check that could be forgotten.

### Deciding inclusion

`A ⊑ B` is decided, not approximated. Both types expand to finite trees. Joins are moved outward until each side is a union of join-free types, with at most 256 alternatives. The checker then asks whether a value of `A` exists outside every alternative of `B`. Each numeric, length and sibling bound becomes a linear constraint on integers. A list or dictionary needs one arbitrary element for each alternative of `B`, because one bad element is enough to leave a type. Text patterns are decided by automata and floating-point bounds by interval comparison. What remains is a [verification condition](#verification-conditions) in linear integer arithmetic. More than 256 alternatives is `E_UNPROVED`.

### Joining control paths

Where control paths meet, a slot's type is the join of its incoming types. The join must be of one kind, or `E_JOIN` results. Facts that hold on every incoming path are kept. Facts that hold on some are dropped.

A declared type may be a join of several kinds, such as `int|str` or `str|null`. A value of such a type supports `==`, `!=`, [`kind`](#general) and [`as`](#general) and nothing else. Use `as` to recover one kind.

### Logical size

`max_bytes` and every byte limit count logical bytes.

| Value | Logical bytes |
| --- | --- |
| `bool`, `null`, `unit` | 1 |
| `int`, `float`, `instant` | 8 |
| `str`, `bytes` | 4 plus the content bytes |
| record, tuple | The sum of the members |
| `list` | 4 plus the sum of the items |
| `dict` | 4 plus the sum of the keys and values |
| `option`, `result`, `variant` | 2 plus the payload, if any |

### Decoding JSON

Decoding turns JSON text into a value of a declared type. It happens for a run's input, for adapter data and in [`parse_json`](#encoding-hashing-and-json).

| Type | JSON |
| --- | --- |
| `bool`, `null` | The same JSON value |
| `int` | A number with no fraction and no exponent, in range |
| `float` | Any number, rounded to nearest with ties to even. An overflow is invalid. |
| `str` | A string. Unpaired surrogates are invalid. |
| `bytes` | A string of canonical padded Base64 |
| `instant` | A string `YYYY-MM-DDTHH:MM:SSZ` |
| `unit` | `null` |
| record, `dict` | An object. A repeated key is invalid. |
| `list`, `tuple` | An array |
| `option(T)` | `null` for `none()`, otherwise `T`. For an optional field, absence is `none()` and a `null` must be allowed by `T`. |
| `result`, `variant` | An object with exactly one key, the alternative's name |

For a join of kinds the JSON value's own kind selects the alternative. If two alternatives accept one JSON value with different meanings, such as `str|instant`, decoding into the type is `E_TYPE`. Data that does not fit is rejected whole. It is never repaired, truncated or partly accepted.

## Constants

```ebnf
ConstDecl = "const " name "=" Expr newline .
```

A constant is a pure expression over literals and earlier constants. It is evaluated by the checker, and its type is the literal type of its value. Read it as `c.name`. An undefined constant is `E_UNKNOWN`.

## Expressions

The data language of Flow is called **Flow expressions**. It computes a value from values and does nothing else.

1. **Pure.** An expression cannot perform I/O, read a clock, draw randomness, change a value or call a host function.
2. **Total.** Evaluating an expression of an admitted program always yields a value of its type. Every operation that is undefined for some operands needs a [proof](#verification-conditions) that those operands cannot occur, or returns an `option` or a `result`.
3. **Deterministic.** The same operands give the same bytes on every machine.
4. **Bounded.** There is no recursion and no unbounded iteration. Every list has a maximum length, so every expression has a maximum cost that is known before the run.
5. **Closed.** There are no user-defined functions, function values, modules or dynamic evaluation. Repeated work belongs in a [graph](#graphs).

Time, identifiers and randomness enter a program only through [`observe`](#observe), which records them.

### Grammar of expressions

```ebnf
Expr        = OrExpr [ "?" Expr ":" Expr ] .
OrExpr      = AndExpr { "||" AndExpr } .
AndExpr     = CompareExpr { "&&" CompareExpr } .
CompareExpr = SumExpr [ RelOp SumExpr ] .
SumExpr     = ProductExpr { ( "+" | "-" ) ProductExpr } .
ProductExpr = UnaryExpr { ( "*" | "/" | "%" ) UnaryExpr } .
UnaryExpr   = ( "!" | "-" ) UnaryExpr | PostfixExpr .
PostfixExpr = Primary { Selector | Index | Macro } .
Selector    = "." name .
Index       = "[" Expr "]" .
Macro       = "." macro_name "(" name "," Expr ")" .
macro_name  = "all" | "count" | "distinct_by" | "exists" | "exists_one" | "filter" | "flat_map"
            | "group_by" | "map" | "max_by" | "min_by" | "sort_by" | "sort_desc_by" .
Primary     = Literal | Let | Fold | Case | Invocation | TypeArg | RecordExpr | ListExpr
            | "(" Expr ")" | name .
Literal     = decimal | unsigned | text | "true" | "false" | "null" | "unit" .
Let         = "let(" name "," Expr "," Expr ")" .
Fold        = ( "fold(" | "foldl(" ) Expr "," Expr "," name "," name "," Expr ")" .
Case        = "case(" Expr "," Arm { "," Arm } ")" .
Arm         = CasePattern ":" Expr .
CasePattern = text | name [ "(" name ")" ] .
Invocation       = name "(" [ Expr { "," Expr } ] ")" .
TypeArg     = "type." name .
RecordExpr  = "{" [ Binding { "," Binding } ] "}" .
ListExpr    = "[" [ Expr { "," Expr } ] "]" .
```

From strongest to weakest, precedence is postfix, unary, product, sum, one comparison, `&&`, `||` and the conditional. Binary operators associate to the left and the conditional to the right. Comparisons do not chain.

A `name` directly followed by `(` is a [built-in function](#built-in-functions). An unknown one is `E_UNKNOWN`. `let`, `fold`, `foldl` and `case` are syntax and not functions. A `TypeArg` may appear only where a built-in's signature has one.

### Names in scope

| Name | Meaning | Where |
| --- | --- | --- |
| `in` | The input of this graph | Everywhere in a state |
| `v.name` | A slot | Everywhere in a state. `v` alone is invalid. |
| `c.name` | A constant | Everywhere. `c` alone is invalid. |
| `res` | The successful result of the state's operation | On the `ok` line |
| `err` | The [error](#error-values) being handled | In a state that only handlers lead to |
| `item`, `index` | The current item and its zero-based position | In the selector of [`map`](#map) and [`reduce`](#reduce) |
| `carry` | The value carried between rounds | In the `until` of [`loop`](#loop) and the selector of `reduce` |
| `ctx` | [Context values](#context-values) | Everywhere in a state |
| Any other name | A name bound by a macro, `let`, a fold or a case arm | In the body it introduces |

1. A bound name must not repeat a name already in scope, or it is `E_SHADOW`. Separate bodies may reuse a name.
2. Reading a name that is not in scope is `E_SCOPE`.
3. The list, the seed and the bound value are outside the scope of the names they feed.

```vl expr
in.groups.map(group,group.rows.filter(row,row.score>=group.limit))
let(net,in.gross-in.tax,net>0?net:0)
```

### Evaluation

Operands, arguments and members are evaluated from left to right. `&&` and `||` evaluate the right side only when the left side does not decide the result. A conditional and a `case` evaluate only the selected branch. Order is not observable except through [cost](#cost), because evaluation has no effects and cannot fail.

**Guards are premises.** When the checker proves something about an operand, it assumes the conditions under which that operand is evaluated.

| Expression, with `in.d` in −10..10 | Verdict |
| --- | --- |
| `in.n/in.d` | Refused, `E_DIV_ZERO` |
| `in.d==0?0:in.n/in.d` | Accepted |
| `in.d!=0&&in.n/in.d>1` | Accepted |
| `in.d!=0` tested by a `choice` arm that leads to a state with `in.n/in.d` | Accepted |

### Operators

| Operator | Operands | Result | Must be proved |
| --- | --- | --- | --- |
| `+` `-` `*` | Two `int` | `int` | The result fits 64 bits |
| `+` `-` `*` `/` | Two `float` | `float` | The result is finite. A divisor is not zero. |
| `/` `%` | Two `int` | `int` | The divisor is not zero. For `/`, the result fits. |
| `-x` | `int` or `float` | Same | The result fits |
| `==` `!=` | Two values of one kind, or a type and a member kind of a join | `bool` | |
| `<` `<=` `>` `>=` | Two `int`, `float`, `str`, `bytes`, `instant` or `bool` | `bool` | |
| `!` `&&` `\|\|` | `bool` | `bool` | |
| `p?a:b` | `bool`, and two values of compatible types | The join | |
| `xs[i]` | A list and an `int` | The item | `0 <= i` and `i < len(xs)` |
| `t[0]` | A tuple and an integer literal | The member | The literal is in range |
| `r.name` | A record | The field | The field exists, by type |

Integer division is **Euclidean**. For a divisor `b` that is not zero, `q = a/b` and `r = a%b` satisfy `a = b*q + r` and `0 <= r < |b|`.

| `a` | `b` | `a/b` | `a%b` |
| ---: | ---: | ---: | ---: |
| 7 | 3 | 2 | 1 |
| −7 | 3 | −3 | 2 |
| 7 | −3 | −2 | 1 |
| −7 | −3 | 3 | 2 |

Each floating-point operation rounds separately to nearest, ties to even. Results are never fused or computed at higher precision. There is no infinity, no NaN and no floating-point `%`.

Equality compares structure. Text compares by Unicode scalar value, bytes as unsigned numbers, and `false` is before `true`. Integer magnitudes above 2⁶³−1 are invalid, except that `-9223372036854775808` is the smallest `int`.

### Case

`case` chooses by the alternative of a value and binds its payload.

```vl expr
case(in.shape,circle(r):3*r*r,square(s):s*s)
case(get(in.scores,0),none:0,some(score):score)
case(v.size,"large":3,"medium":2,"small":1)
```

| Subject | Arms, in this order |
| --- | --- |
| `bool` | `false`, `true` |
| A join of text literals | Every literal, in ASCII order |
| `option(T)` | `none`, `some(x)` |
| `result(T,E)` | `error(y)`, `ok(x)` |
| `variant(...)` | Every alternative by name with a binder, in ASCII order |

The arms must cover the subject exactly. A missing, repeated, extra or unsorted arm is `E_CASE`. There is no wildcard, so adding an alternative to a type breaks every `case` that does not handle it. All arms have compatible types.

### Folds

```vl expr
fold(in.xs,0,total,x,x-total)
foldl(in.xs,0,total,x,x-total)
```

| Form | Order | On `[1,2]` with seed 0 and body `x-total` |
| --- | --- | --- |
| `fold(xs,seed,total,x,body)` | From last to first. The right fold of Dhall. | `1-(2-0)` is −1 |
| `foldl(xs,seed,total,x,body)` | From first to last | `2-(1-0)` is 1 |

```text
fold([],z)     = z        fold(h::t,z)  = body[x=h, total=fold(t,z)]
foldl([],z)    = z        foldl(h::t,z) = foldl(t, body[x=h, total=z])
```

The body runs once for each item. Its type must fit the accumulator's type. The [accumulator rule](#accumulators-and-carries) says how that type is found.

### Macros

A macro takes the list on its left, binds each item to a name and evaluates a body. Items are visited from first to last.

| Form | Result | On an empty list |
| --- | --- | --- |
| `xs.filter(x,p)` | The items where `p` is true, in order | `[]` |
| `xs.map(x,e)` | `e` for each item, in order | `[]` |
| `xs.flat_map(x,e)` | The lists `e`, joined end to end | `[]` |
| `xs.all(x,p)` | Whether `p` is true for every item. Stops at the first false. | `true` |
| `xs.exists(x,p)` | Whether `p` is true for some item. Stops at the first true. | `false` |
| `xs.exists_one(x,p)` | Whether `p` is true for exactly one item. Stops at a second. | `false` |
| `xs.count(x,p)` | The number of items where `p` is true | `0` |
| `xs.sort_by(x,k)` | The items in increasing order of `k`. Equal keys keep their order. | `[]` |
| `xs.sort_desc_by(x,k)` | The items in decreasing order of `k`. Equal keys keep their order. | `[]` |
| `xs.group_by(x,k)` | A `dict` from each text key `k` to the list of its items, in order | The empty `dict` |
| `xs.distinct_by(x,k)` | The first item for each distinct `k`, in order | `[]` |
| `xs.min_by(x,k)`, `xs.max_by(x,k)` | `option` of the first item with the least or greatest `k` | `none()` |

`p` is `bool`. A sort key is any kind that `<` accepts. To sort by two keys, sort by the second and then by the first. To read positions, use `enumerate(xs)`.

### Context values

| Name | Type | Meaning |
| --- | --- | --- |
| `ctx.run.id` | `str` | The run's identity |
| `ctx.run.redrives` | `int` | How many [redrives](#redrive) led to this run |
| `ctx.flow.name` | `str` | The `name` in the header |
| `ctx.flow.deployment` | `str` | The [deployment's](#program-identity) identity |
| `ctx.step.name` | `str` | The name of the current state |
| `ctx.step.retry_count` | `int` | On an `ok` line, the number of retries that the operation used. Elsewhere 0. |
| `ctx.task.token` | | Permitted only in the `token` field of [`task`](#task) |

There are no other context values. In particular there is no start time or entry time. Use [`observe`](#observe).

### Cost

Every evaluation is charged in abstract work units, and the worst case is [proved](#budgets) to fit the run's budget before it starts.

Let `W(v)` be the length of the [canonical encoding](#appendix-f-canonical-encoding) of a value. Let `L` be the sum of `W` over the direct operands and the result of one operation.

```text
cost of an operator, constructor, selection or built-in = 1 + L + surcharge
cost of a macro or fold = 1 + L + one unit per item visited + each evaluation of the body
```

The [built-in tables](#built-in-functions) give the surcharges. A branch that is not evaluated is not charged, but the most expensive one is reserved.

## Built-in functions

The catalog is closed. A host cannot add to it. Each function is total on operands that satisfy the "Must be proved" column. A function with nothing in that column accepts every value of its types.

`T`, `U`, `K` and `E` stand for any types. `n` is the number of items in `xs`, `w` the largest `W` of an item, and `p` and `q` the byte lengths of the first and second text. "—" means no surcharge. Result lengths are exact upper bounds that the checker uses.

### General

| Signature | Result | Must be proved | Surcharge |
| --- | --- | --- | --- |
| `check(e:T,type.U)` → `U` | `e`, unchanged | `e` is in `U` | — |
| `as(e:T,type.U)` → `option(U)` | `some(e)` if `e` is in `U`, otherwise `none()` | | `W(e)` |
| `kind(e:T)` → `str` | The kind's name, such as `"int"`, `"list"` or `"record"` | | — |
| `format(t,e1,...)` → `str` | The literal `t` with each `{}` replaced in order. `{{` and `}}` are braces. Operands are `str`, `int` or `bool`, and there must be one for each `{}`, or it is `E_TYPE`. | | — |
| `some(e:T)` → `option(T)` | `e` as a present value | | — |
| `none()` → `option(T)` | The absent value. `T` comes from the context. | | — |
| `is_some(o)` → `bool` | Whether `o` is present | | — |
| `or_default(o:option(T),e:T)` → `T` | The payload, or `e` if absent. `e` is evaluated only then. | | — |
| `ok(e:T)`, `error(e:E)` → `result(T,E)` | A success or an error. The other type comes from the context. | | — |
| `is_ok(r)` → `bool` | Whether `r` is a success | | — |
| `tuple(e1,...)` → `tuple(T1,...)` | The values at fixed positions, 1–64 of them | | — |
| `variant(k,e)` | The alternative named by the literal text `k` with payload `e` | | — |

`check` is a claim and never a conversion. It gives a seed, a slot or an argument a smaller type than inference finds.

`none()`, `[]`, `ok`, `error` and `variant` need a context that fixes their type. The context is a declared type, the other arm of a conditional or `case`, or another operand. Without one they are `E_TYPE`.

### Numbers

| Signature | Result | Must be proved | Surcharge |
| --- | --- | --- | --- |
| `abs(x:N)` → `N` | Absolute value | It fits | — |
| `min(a:N,b:N)`, `max(a:N,b:N)` → `N` | The lesser or greater | | — |
| `clamp(x:N,lo:N,hi:N)` → `N` | `x` held to `lo..hi` | `lo <= hi` | — |
| `pow(a:int,b:int)` → `int` | `a` to the power `b`. `pow(a,0)` is 1. | `0 <= b <= 63` and the result fits | 64 |
| `sqrt(x:float)` → `float` | Correctly rounded square root | `x >= 0.0` | 64 |
| `to_float(i:int)` → `float` | The nearest `float`, ties to even | | — |
| `floor(x:float)`, `ceil(x:float)`, `round(x:float)` → `int` | The integer below, above or nearest. `round` takes ties to even. | The result fits | — |
| `round_to(x:float,d:int)` → `float` | `x` rounded to `d` decimal places, ties to even on the exact value | `-15 <= d <= 15` and the result is finite | 64 |
| `decimal(i:int)` → `str&len<=20` | Shortest decimal spelling | | — |
| `radix(i:int,b:int)` → `str&len<=65` | Spelling in base `b`, with digits `0-9a-z` and a leading `-` if negative | `2 <= b <= 36` | 64 |
| `fixed(x:float,d:int)` → `str&len<=330` | Decimal spelling with exactly `d` places, no exponent | `0 <= d <= 15` | 330 |
| `float_text(x:float)` → `str&len<=32` | Shortest spelling that decodes to `x` | | 64 |
| `parse_int(s:str)` → `option(int)` | The value, if `s` is a decimal `int` with no leading zero or plus | | — |
| `parse_float(s:str)` → `option(float)` | The value, if `s` is a finite JSON number | | — |
| `mix(seed:int,i:int)` → `int&>=0` | A well-spread number from two numbers. The first 8 bytes of SHA-256 over the canonical encoding of `[seed,i]`, with the top bit cleared. | | 64 |

`N` is `int` or `float`, the same throughout a call.

### Lists

| Signature | Result | Must be proved | Surcharge |
| --- | --- | --- | --- |
| `len(xs)` → `int` | The number of items, or of entries in a `dict` | | — |
| `get(xs:list(T),i:int)` → `option(T)` | The item at `i`, or `none()` outside the list | | — |
| `first(xs)`, `last(xs)` → `option(T)` | The item at an end | | — |
| `only(xs)` → `option(T)` | The item, if there is exactly one | | — |
| `append(xs,e:T)` → `list(T)` | `xs` with `e` after it | | — |
| `extend(xs,ys)` → `list(T)` | `xs` followed by `ys` | | — |
| `set_at(xs,i:int,e:T)` → `list(T)` | `xs` with item `i` replaced | `0 <= i < len(xs)` | — |
| `slice(xs,lo:int,hi:int)` → `list(T)` | Items `lo` up to but not including `hi`. Both are first clamped to `0..len(xs)`. Empty if `hi <= lo`. | | — |
| `contains(xs,e:T)` → `bool` | Whether an item equals `e` | | `n·(1+2w)` |
| `index_of(xs,e:T)` → `option(int)` | The position of the first item equal to `e` | | `n·(1+2w)` |
| `reverse(xs)` → `list(T)` | The items in reverse | | `n` |
| `flatten(xs:list(list(T)))` → `list(T)` | The inner lists joined. One level only. | | `n` |
| `unique(xs)` → `list(T)` | The first of each group of equal items | | `n·(n−1)/2·(1+2w)` |
| `sort(xs)` → `list(T)` | Increasing order, stable | | `n·⌈log₂(n+1)⌉·(1+2w)` |
| `zip(xs:list(T),ys:list(U))` → `list(tuple(T,U))` | Pairs, up to the shorter length | | `n` |
| `enumerate(xs)` → `list({index:int,item:T})` | Each item with its position | | `n` |
| `range(lo:int,hi:int,step:int)` → `list(int)` | `lo`, `lo+step`, and so on, stopping before `hi`. Empty if `step` points away. | `step != 0` | 1 per item |
| `partition(xs,k:int)` → `list(list(T))` | Chunks of `k` in order. The last may be shorter. | `k >= 1` | `n` |
| `sum(xs:list(N))` → `N` | The total, from first to last. 0 for `[]`. | Every partial total fits | `n` |
| `average(xs:list(float))` → `option(float)` | `sum` divided by `len`, or `none()` for `[]` | Every partial total is finite | `n` |
| `min_of(xs:list(N))`, `max_of(xs:list(N))` → `option(N)` | The least or greatest, or `none()` for `[]` | | `n` |

The macros `sort_by`, `sort_desc_by` and `group_by` have the surcharge of `sort` on their keys. `distinct_by` has the surcharge of `unique` on its keys.

### Dictionaries and records

| Signature | Result | Must be proved | Surcharge |
| --- | --- | --- | --- |
| `get(d:dict(K,T),k:str)` → `option(T)` | The value at `k` | | `1+2w` |
| `has(d,k:str)` → `bool` | Whether `k` is present | | `1+2w` |
| `keys(d)` → `list(K)`, `values(d)` → `list(T)` | Keys or values in key order | | `n` |
| `entries(d)` → `list({key:K,value:T})` | Entries in key order | | `n` |
| `from_entries(xs:list({key:K,value:T}))` → `dict(K,T)` | The entries as a dictionary. The last entry wins for a repeated key. | | As `sort` |
| `put(d,k:K,e:T)` → `dict(K,T)` | `d` with `k` set to `e` | | `n` |
| `without(d,k:str)` → `dict(K,T)` | `d` without `k` | | `n` |
| `merge(l,r)` | For dictionaries, the union, with `r` winning. For records, the union of the fields, with `r` winning where both have one of the same kind. Not recursive. | | `n` |
| `to_dict(r)` → `dict(str,T)` | A record's fields by name. `T` is the join of the field types, which must be of one kind. | | `n` |

### Text

Positions and lengths count Unicode scalar values unless a row says bytes.

| Signature | Result | Must be proved | Surcharge |
| --- | --- | --- | --- |
| `concat(s1,s2,...)` → `str` | The texts joined end to end, two or more | | — |
| `join(xs:list(str),sep:str)` → `str` | The texts with `sep` between them | | — |
| `text_len(s)` → `int` | The number of scalar values | | — |
| `substring(s,lo:int,hi:int)` → `str` | Scalars `lo` up to but not including `hi`, clamped like `slice` | | — |
| `upper(s)`, `lower(s)` → `str&len<=3p` | Unicode 16.0 full case mapping, with no locale | | — |
| `trim(s)` → `str` | `s` without spaces, tabs, LF and CR at either end | | — |
| `squeeze(s)` → `str` | `s` with each run of those characters replaced by one space | | — |
| `pad_left(s,k:int,ch:str)`, `pad_right(s,k:int,ch:str)` → `str` | `s` padded to `k` scalars with the one-scalar literal `ch` | `0 <= k` | `k` |
| `starts_with(s,t)`, `ends_with(s,t)` → `bool` | Whether `t` is at that end | | — |
| `includes(s,t)` → `bool` | Whether `t` occurs in `s` | | `(p+1)·(q+1)` |
| `before(s,t)`, `after(s,t)` → `str` | The text before or after the first `t`, or `s` if `t` does not occur | | `(p+1)·(q+1)` |
| `replace(s,t,u,k:int)` → `str` | The first `k` separate occurrences of `t` replaced by `u`, from left to right | `t` is not empty and `k >= 0` | `(p+1)·(q+1)` |
| `split(s,d)` → `list(str)` | `s` split at every scalar that occurs in `d`. Empty pieces are kept. | `d` is not empty | `(p+1)·(q+1)` |
| `split_text(s,t)` → `list(str)` | `s` split at every occurrence of the whole text `t`. Empty pieces are kept. | `t` is not empty | `(p+1)·(q+1)` |
| `glob(s,g)` → `bool` | Whether `g` matches all of `s`. `*` matches any run of scalars. `\` escapes `*` and `\`. Any other use of `\` matches itself. | | `(p+1)·(q+1)` |
| `matches(s,P)` → `bool` | Whether the [pattern](#patterns) `P` matches all of `s` | | `p` |
| `find_all(s,P,k:int)` → `list({end:int,start:int,text:str})` | The first `k` matches of `P`, as below | `k >= 0` | `(p+1)²` |
| `replace_matches(s,P,u,k:int)` → `str` | Those matches replaced by `u` | `k >= 0` | `(p+1)²` |
| `split_matches(s,P)` → `list(str)` | The pieces of `s` between all matches | | `(p+1)²` |

`P` must be a text literal. Matches are found from left to right. At each position the longest match wins. Matches do not overlap, and a pattern that matches the empty text is `E_PATTERN` in the last three functions. There are no capture groups.

### Encoding, hashing and JSON

| Signature | Result | Surcharge |
| --- | --- | --- |
| `utf8(s:str)` → `bytes` | The UTF-8 bytes of `s` | — |
| `text(b:bytes)` → `result(str,str)` | The text, or `error("InvalidUtf8")` | — |
| `bytes_len(b)` → `int` | The bytes in a `bytes` or a `str` | — |
| `encode64(b:bytes)` → `str` | Padded standard Base64 | — |
| `decode64(s:str)` → `result(bytes,str)` | The bytes, or `error("InvalidBase64")` for anything but the canonical spelling | — |
| `hex(b:bytes)` → `str`, `unhex(s:str)` → `result(bytes,str)` | Lower-case hexadecimal, and its inverse or `error("InvalidHex")` | — |
| `uri_component(s:str)` → `str` | Percent-encoding of every byte except `A-Z a-z 0-9 - _ . ! ~ * ' ( )` | — |
| `uri_text(s:str)` → `str` | The same, also leaving `; / ? : @ & = + $ , #` | — |
| `uri_decode(s:str)` → `result(str,str)` | The decoded text, or `error("InvalidUri")` | — |
| `hash(a,b:bytes)` → `str` | The digest in lower-case hexadecimal. `a` is one of the literals `"md5"`, `"sha1"`, `"sha256"`, `"sha384"` and `"sha512"`. | `8·len(b)` |
| `to_json(e:T)` → `str` | Canonical JSON. Keys by wire name in ASCII order, no spaces, shortest numbers. | — |
| `parse_json(s:str,type.T)` → `result(T,str)` | The [decoded](#decoding-json) value, or `error("InvalidJson")` if `s` is not JSON, or `error("InvalidValue")` if it does not fit `T` | `W(T)` at its maximum |

None of these has anything to prove. `md5` and `sha1` exist for interoperability and give no security.

### Time functions

| Signature | Result | Must be proved |
| --- | --- | --- |
| `parse_instant(s:str)` → `option(instant)` | The instant, if `s` is a valid `YYYY-MM-DDTHH:MM:SSZ` | |
| `instant_text(t:instant)` → `str&len==20` | That spelling | |
| `epoch_seconds(t:instant)` → `int` | Seconds since 1970-01-01T00:00:00Z | |
| `from_epoch(i:int)` → `instant` | The inverse | The result is an `instant` |
| `add_seconds(t:instant,i:int)` → `instant` | `t` moved by `i` seconds | The result is an `instant` |
| `seconds_between(a:instant,b:instant)` → `int` | `b` minus `a` | |
| `date_parts(t:instant)` → `{day:int,hour:int,minute:int,month:int,second:int,weekday:int,year:int}` | UTC calendar fields. Sunday is weekday 0. | |
| `from_parts(r:{day:int,hour:int,minute:int,month:int,second:int,year:int})` → `option(instant)` | The instant, if the fields name a real one | |

These have a surcharge of 32. There are no time zones. A fixed offset is `add_seconds`.

### Transformations

The library covers the work that a query language usually does. Each line is one complete expression.

```vl expr
in.orders.filter(o,o.status=="open").map(o,{id=o.id,total=sum(o.lines.map(l,l.cents))})
entries(in.orders.group_by(o,o.region)).map(g,{count=len(g.value),region=g.key})
in.people.sort_by(p,p.first).sort_by(p,p.last).map(p,concat(p.last,", ",p.first))
from_entries(entries(in.labels).filter(e,starts_with(e.key,"app/")))
merge(in.defaults,{retries=3})
join(slice(in.tags.distinct_by(t,lower(t)),0,5),",")
or_default(get(in.prices,in.sku),0)
case(parse_json(in.body,type.order),error(e):{id="",valid=false},ok(o):{id=o.id,valid=true})
enumerate(in.deck).sort_by(e,mix(v.seed,e.index)).map(e,e.item)
```

The last line shuffles `in.deck` using a seed that an `observe` state recorded.

## States

There are sixteen kinds of state.

| Kind | Purpose | Operation leaves the run | Retry | Handlers |
| --- | --- | --- | --- | --- |
| [`pass`](#pass) | Compute and continue | | | |
| [`choice`](#choice) | Choose a path | | | |
| [`wait`](#wait) | Wait for a time | | | |
| [`succeed`](#succeed) | End the graph with a result | | | |
| [`fail`](#fail) | End the graph with a failure | | | |
| [`task`](#task) | Call an action or hand work to a worker | Yes | Required | Required |
| [`http`](#http) | Call an HTTPS endpoint | Yes | Required | Required |
| [`parallel`](#parallel) | Run different graphs at once | | Optional | Required |
| [`map`](#map) | Run one graph for each item, concurrently | With a source or sink | Optional | Required |
| [`reduce`](#reduce) | Run one graph for each item, in order, carrying a value | With a source | Optional | Required |
| [`loop`](#loop) | Run one graph until a test passes, with a ceiling | | Optional | Required |
| [`call`](#call) | Run another workflow | Yes | Required | Required |
| [`ask`](#ask) | Wait for a person's answer | Yes | | Required |
| [`event`](#event) | Wait for an outside event | Yes | | Required |
| [`observe`](#observe) | Record a time, an identifier or a random number | | | Required |
| [`report_fail`](#report_fail) | Report an error and end in failure | Yes | | |

Each section below has the same parts. The field table lists the fields of the clause lines. A field is required unless the table says otherwise. Every state also has the `uses` and `sets` fields of [Declared reads and writes](#declared-reads-and-writes).

### Common clauses

```ebnf
Names    = "[" [ name { "," name } ] "]" .
Quantity = positive | "(" Expr ")" .
Count    = unsigned | "(" Expr ")" .
Duration = seconds | "(" Expr ")s" .
```

**Computed limits.** A `Quantity`, `Count` or `Duration` may be an `int` expression in parentheses. It is evaluated once, when the state is entered. The checker must prove that it is at least 1 (at least 0 for a `Count`) and at most the host's ceiling for that field. Budgets reserve its proved maximum.

**Capabilities.** `caps` names the exact capabilities that the host contract requires for the operation at this state. A difference in either direction is `E_GRANT`. Writing a capability does not grant it.

**Frozen requests.** The fields of an operation are evaluated once, before the first attempt. Every retry sends the same bytes.

#### Error values

An **ordinary error** is a value of type `problem`.

| Field | Meaning |
| --- | --- |
| `code` | The [error name](#error-names). An HTTP status is its three digits. |
| `origin` | The code that a child graph or called run declared. Otherwise the same as `code`. |
| `cause` | Public text. The runtime cuts a longer one after the last whole character within 256 bytes. |
| `class` | The `class` on the handler line that matched. `ordinary` before one matches. |

#### Matching errors

```ebnf
Errors = "[*]" | "[" error_code { "," error_code } "]" .
```

1. A code matches exactly. `502..504` matches the HTTP statuses from 502 through 504.
2. `*` matches every ordinary error. It stands alone in its list.
3. Codes in a list are sorted in ASCII order. They must not repeat or overlap. Each must be a [built-in name](#error-names), an HTTP status or a code that the host contract declares for this operation.
4. In one list of retriers or handlers, an entry that an earlier entry fully covers can never match and is `E_ERRORS`.

#### Retry

```ebnf
Retry     = ( "  retry none" newline | Retrier { Retrier } ) [ RateLimit ] .
Retrier   = "  retry on=" Errors " max=" positive " int=" seconds " bo=" factor
            " cap=" seconds " jit=" ( "none" | "full" ) newline .
RateLimit = "  ratelimit on=" Errors " wait=" seconds " max_waits=" positive newline .
Repeat    = Retrier { Retrier } .
```

| Field | Meaning | Limits |
| --- | --- | --- |
| `on` | The errors this rule matches | |
| `max` | The number of extra attempts this rule allows | 1–100 |
| `int` | The delay before the first retry | Up to `cap` |
| `bo` | The factor applied to the delay after each retry | 1–100, two decimals |
| `cap` | The longest delay | Up to the root deadline |
| `jit` | `none` waits the exact delay. `full` waits a whole number of seconds drawn uniformly from 0 through the delay, and the draw is recorded. | |
| `wait` | The delay after a rate-limit error | Up to the root deadline |
| `max_waits` | The number of rate-limit waits allowed | 1–100 |

The delay before retry `k`, counting from 1, is exact.

```text
delay(k)  = min(cap, floor(int × bo^(k−1)))
max_sends = 1 + sum of max over the retriers + max_waits
```

1. When an attempt ends in an ordinary error, the `ratelimit` line is tested first. If it matches, it alone applies. When its waits are spent, control goes to the handlers.
2. Otherwise the first retrier that matches applies. Each retrier has its own count for one entry of the state. When the one that matches is spent, control goes to the handlers, and later retriers are not tried.
3. An operation that changes something outside the run may be attempted again only as [Effects](#effects) allows.
4. The attempt timeout starts again for each attempt. Delays count toward every enclosing deadline.
5. On `parallel`, `map`, `reduce` and `loop`, the optional `Repeat` lines run the whole operation again from fresh children. No lines means no retry. Each repeat is a new set of operations with new identities, so the host contract must allow repeats at that state if any state below it can change something outside the run. Otherwise it is `E_REPEAT`.

#### Outcomes

```ebnf
Outcomes = "  ok" Route newline Handler { Handler } .
Handler  = "  err on=" Errors " class=" name " next=" name newline .
```

1. The `ok` route is taken after the operation succeeds. Only its expressions can read `res`.
2. Handlers are tried in order after retries are spent. The first match is taken. The last handler must be `on=[*]`, so every ordinary error has somewhere to go. Its absence is `E_HANDLER`.
3. A handler leads to a `pass`, `succeed`, `fail` or `report_fail` state. Any other target is `E_HANDLER`. To continue after an error, lead to a `pass` state that supplies values of the types the success path would have supplied, and go on from there.
4. The state a handler leads to sees the slots that existed when the failing state was entered, and `err`.
5. A state that reads `err` must have only handler edges. `report_fail` must too.
6. A handled error is over when the handling state's own route commits. The graph has then not failed. Its parent sees a success, and an enclosing `map` does not count a failure.
7. The choice of handler and the error are recorded, so replay takes the same path without calling the service again.

### Pass

**Purpose.** Compute slots or a result without effects.

**Grammar.**

```ebnf
Pass = "pass" Uses "  pass" Route newline .
```

| Field | Type | Limits |
| --- | --- | --- |
| Route | [Route](#routes) | Any exit |

**Static rules.** None beyond those for routes.

**Execution.** Evaluate the assignments in order, then the exit. Commit once.

**Errors.** None.

**Example.**

```vl state
node total kind=pass uses=[in.lines] sets=[amount:(int&>=0&<=100000000)]
  pass set=[amount=sum(in.lines.map(l,l.cents))] next=route
```

### Choice

**Purpose.** Choose one of several routes.

**Grammar.**

```ebnf
Choice = "choice" Uses When { When } "  else" Route newline .
When   = "  when cond=(" Expr ")" Route newline .
```

| Field | Type | Limits |
| --- | --- | --- |
| `cond` | `bool` | 1–64 `when` lines |
| `else` | Route | Required, last |

**Static rules.**

1. Every route, the `else` route included, must be reachable for some input the types allow. A route that can never be taken is `E_DEAD`.
2. A route's target and expressions are checked under the facts that its condition is true and every earlier condition is false.

**Execution.** Evaluate the conditions in order and take the route of the first that is true. Otherwise take `else`.

**Errors.** None. There is always a match.

**Example.**

```vl state
node size kind=choice uses=[lines] sets=[]
  when cond=(v.lines<=100) set=[] succeed="small"
  when cond=(v.lines<=1000) set=[] succeed="medium"
  else set=[] succeed="large"
```

### Wait

**Purpose.** Suspend until a duration passes or a time arrives.

**Grammar.**

```ebnf
Wait = "wait" Uses "  wait " ( "dur=" Expr | "until=" Expr ) " next=" name newline .
```

| Field | Type | Limits |
| --- | --- | --- |
| `dur` | `int` seconds | 0 through the root deadline, proved |
| `until` | `instant` | |
| `next` | A state | |

**Static rules.** `sets` must be empty.

**Execution.** Record the wake time and suspend. The run holds no worker while it waits. Wake at the first recorded time that is not before the wake time. A wake time in the past wakes at once. A restart keeps the recorded wake time.

**Errors.** None. If an enclosing deadline comes first, that deadline applies.

**Example.**

```vl state
node cool kind=wait uses=[in.release_at] sets=[]
  wait until=in.release_at next=ship
```

### Succeed

**Purpose.** End the graph with a result.

**Grammar.**

```ebnf
Succeed = "succeed" Uses "  succeed out=" Expr newline .
```

| Field | Type | Limits |
| --- | --- | --- |
| `out` | The graph's result type | |

**Static rules.** `sets` must be empty. `out` must be proved to be in the graph's result type.

**Execution.** Evaluate `out` and end this graph invocation. If it is the root, the run ends as `succeeded`.

**Errors.** None.

**Example.**

```vl state
node finish kind=succeed uses=[label] sets=[]
  succeed out=v.label
```

### Fail

**Purpose.** End the graph with a declared failure.

**Grammar.**

```ebnf
Fail = "fail" Uses "  fail err=" Expr " cause=" Expr newline .
```

| Field | Type | Limits |
| --- | --- | --- |
| `err` | `str` | A code that the host contract lists as public, or `err.code` |
| `cause` | `str&len<=256` | |

**Static rules.** `sets` must be empty. `err` must be proved to be one of the permitted codes.

**Execution.** Evaluate both fields and end this graph invocation in failure. A parent graph receives `ChildFailed` with this code as its `origin` and this cause. If the graph is the root, the run ends as `failed`.

**Errors.** The declared failure itself.

**Example.**

```vl state
node stop kind=fail uses=[] sets=[]
  fail err=err.code cause=err.cause
```

### Task

**Purpose.** Ask an action to do something and use its result. An action is a service adapter, a job or a pool of workers that the host contract names.

**Grammar.**

```ebnf
Task = "task" Uses "  invoke mode=" ( "req" | "sync" | "token" | "worker" ) " act=" name
       " caps=" Names " to=" Duration " hb=" ( "none" | Duration )
       " idem=" ( "none" | "logical" ) " token=" ( "none" | "ctx.task.token" )
       " args=" Expr newline Retry Outcomes .
```

| Field | Type | Limits |
| --- | --- | --- |
| `mode` | How the action completes, as below | A mode that the host grants for `act` |
| `act` | An action alias in the host contract | |
| `caps` | [Names](#common-clauses) | Exactly the contract's set |
| `to` | Time for one attempt | 1 s through the contract's ceiling |
| `hb` | Longest time between heartbeats, or `none` | Shorter than `to` |
| `idem` | Whether repeats are deduplicated | See [Effects](#effects) |
| `token` | The callback ticket | `ctx.task.token` exactly when `mode` is `token` |
| `args` | The action's argument type | |

| `mode` | What completes an attempt |
| --- | --- |
| `req` | The adapter's immediate response |
| `sync` | The final result of a job that the adapter started. If the attempt ends first, the adapter is asked to cancel the job, within a bound. |
| `token` | An authenticated callback that presents the attempt's ticket |
| `worker` | A worker that polled for the work and returns a result |

**Static rules.**

1. The pair of `act` and this state must have a grant that matches on mode, capabilities and types, or it is `E_GRANT`.
2. `hb` must be proved shorter than `to`, or it is `E_TIMEOUT`. `hb` is allowed only if the contract allows heartbeats.
3. `token` and `mode` must agree, or it is `E_TOKEN`. The ticket cannot appear in `args` or in any other expression. The adapter receives it separately.
4. `res` has the action's declared result type.

**Execution.** Record the intent, then dispatch. In `token` and `worker` mode the run suspends and holds no worker of its own.

In `worker` mode the request joins the action's queue. A worker outside the run authenticates and polls. It receives the arguments, a ticket for this attempt and the deadline. One attempt is given to one worker. The worker then sends heartbeats, a result or an error. A worker that is silent for longer than `hb` loses the ticket.

A ticket works once. It is bound to the run, the state, the attempt and the deadline. Completion, timeout, retry and cancellation each revoke it. A late, repeated or foreign use is refused and changes nothing.

A heartbeat moves the heartbeat deadline only. It never extends `to`.

**Errors.** `Timeout`, `HbTimeout`, `Socket`, `TaskFailed`, `DataLimit` and the codes that the contract declares for the action.

**Example.**

```vl state
node sign kind=task uses=[in.document] sets=[signature]
  invoke mode=token act=notary caps=[sign] to=3600s hb=300s idem=logical token=ctx.task.token args={document=in.document}
  retry on=[HbTimeout,Timeout] max=2 int=10s bo=2 cap=60s jit=full
  ok set=[signature=res.signature] next=store
  err on=[*] class=notary next=stop
```

### HTTP

**Purpose.** Call an HTTPS endpoint directly.

**Grammar.**

```ebnf
Http = "http" Uses "  http m=" ( "GET" | "HEAD" | "OPTIONS" | "PUT" | "POST" | "PATCH" | "DELETE" )
       " target=" name " path=" Expr " caps=" Names " secret=" name " to=" Duration
       " hb=none idem=" ( "none" | "logical" ) " hdr=" Expr " qry=" Expr " body=" Expr
       newline Retry Outcomes .
```

| Field | Type | Limits |
| --- | --- | --- |
| `m` | The method | One the contract allows for `target` |
| `target` | A target alias. The contract fixes its HTTPS origin. | |
| `path` | `str` | Starts with `/`. No query, fragment, `//`, `.` or `..` segment. In the contract's path type. |
| `caps` | [Names](#common-clauses) | Exactly the contract's set |
| `secret` | A credential alias, or `none` | The one the contract binds to `target` |
| `to` | Time for one attempt | 1–60 s |
| `idem` | See [Effects](#effects) | |
| `hdr`, `qry` | Records of header and query fields | The contract maps each field to its wire name |
| `body` | The contract's body type, or `null` | The contract fixes JSON or form encoding, and how form arrays are written |

**Static rules.**

1. The path must be proved to be in the contract's path type. Text that came from data needs a [pattern](#patterns) that excludes `/`, `?` and `#`, or [`uri_component`](#encoding-hashing-and-json).
2. A header in the following table is `E_HEADER`. Names compare without regard to case.
3. Every method but `GET`, `HEAD` and `OPTIONS` counts as changing something. So does a `GET` that the contract marks so.

| Match | Forbidden headers |
| --- | --- |
| Exact | `Authorization`, `Proxy-Authorization`, `Cookie`, `Host`, `User-Agent`, `Content-Length`, `Transfer-Encoding`, `Connection`, `Keep-Alive`, `Upgrade`, `TE`, `Trailer`, `Origin`, `Referer` |
| Prefix | `X-Forwarded-`, `Sec-Fetch-`, `Sec-CH-UA-` |

**Execution.** The adapter adds the credential, sends the request and follows no redirect. The program never sees the credential. Statuses 200–299 succeed, and `res` is the decoded response in the contract's result type. Every other final status is an error whose code is the status.

**Errors.** HTTP statuses 100–599 other than 200–299, `Socket`, `Timeout`, `TaskFailed` and `DataLimit`.

**Example.**

```vl state
node fetch kind=http uses=[in.pr:(int&>0&<=10000000)] sets=[lines:(int&>=0)]
  http m=GET target=reviews path=concat("/pr/",decimal(in.pr)) caps=[read] secret=bot to=15s hb=none idem=none hdr={} qry={} body=null
  retry on=[502..504,Socket] max=2 int=1s bo=2 cap=4s jit=full
  ratelimit on=[429] wait=5s max_waits=2
  ok set=[lines=res.lines] next=classify
  err on=[500..599,Socket,Timeout] class=upstream next=assume
  err on=[*] class=refused next=stop
```

### Parallel

**Purpose.** Run different graphs at the same time and join their results.

**Grammar.**

```ebnf
Parallel = "parallel" Uses Branch Branch { Branch } [ "  join record" newline ] [ Repeat ] Outcomes .
Branch   = "  branch id=" name " graph=" name " arg=" Expr newline .
```

| Field | Type | Limits |
| --- | --- | --- |
| `id` | The branch's name, unique in the state | 2–64 branches |
| `graph` | A graph that only this branch uses | |
| `arg` | That graph's input type | |
| `join record` | Optional line | |

**Static rules.** Without `join record` every branch graph must have the same result type, and `res` is a `list` of the results in branch order. With it the types may differ, and `res` is a record with one field for each `id`.

**Execution.**

1. Evaluate every `arg` in order on the same slots. Then start the branches.
2. The state succeeds when every branch has.
3. If a branch fails, cancel the branches after it in order and start no more. Wait for the branches before it. The failure reported is that of the earliest failed branch, whatever the order of completion.

**Errors.** `ChildFailed`, with the branch's own code as `err.origin`.

**Example.**

```vl state
node enrich kind=parallel uses=[in.customer] sets=[address,credit]
  branch id=address graph=lookup_address arg=in.customer
  branch id=credit graph=lookup_credit arg=in.customer
  join record
  retry on=[ChildFailed] max=1 int=5s bo=1 cap=5s jit=none
  ok set=[address=res.address,credit=res.credit] next=decide
  err on=[*] class=enrich next=stop
```

### Map

**Purpose.** Run one graph for each item of a collection, many at a time, and keep the results in order.

**Grammar.**

```ebnf
Map       = "map" Uses "  map mode=" ( "lane" | "child_run" ) " label=" name " max_items=" positive
            " conc=" Quantity " tol_cnt=" Count " tol_pct=" Count newline
            Source Selection Batcher Processor Sink [ Repeat ] Outcomes .
Source    = "  items value=" Expr newline | Reader [ Decode ] .
Reader    = "  source id=" name " caps=" Names " to=" Duration " args=" Expr newline .
Decode    = "  decode from=" ( "object" | "listing" | "athena" | "inventory" ) " format=" Format
            " type=" name newline .
Format    = "json pointer=" text | "jsonl" | "parquet"
          | "csv header=" ( "first" | "[" text { "," text } "]" )
            " delim=" ( "comma" | "pipe" | "semicolon" | "space" | "tab" ) .
Selection = "  selector value=" Expr newline .
Batcher   = "  batcher none" newline
          | "  batcher max_items=" Quantity " max_bytes=" Quantity " input=" Expr newline .
Processor = "  processor graph=" name newline .
Sink      = "  sink collect" newline
          | "  sink id=" name " caps=" Names " to=" Duration " args=" Expr newline [ Encode ] .
Encode    = "  encode format=" ( "json" | "jsonl" ) " shape=" ( "full" | "compact" | "flat" ) newline .
```

| Line and field | Type | Limits |
| --- | --- | --- |
| `map mode` | `lane` runs items inside this run. `child_run` gives each unit a run of its own. | |
| `label` | A name for the map, unique in the program | 1–40 bytes |
| `max_items` | The most items the map accepts | 1–1,000,000 |
| `conc` | The most units in progress at once | 1–10,000, and at most `max_items` |
| `tol_cnt` | The number of failed items tolerated | 0 through `max_items` |
| `tol_pct` | The percentage of failed items tolerated | 0–100 |
| `items value` | `list(T)` | |
| `source` | A reader alias, its capabilities, its time limit and its arguments | |
| `decode` | Optional. Where the rows are, their format and the declared type of a row. | |
| `selector value` | The value made from each item. Reads `item` and `index`. | |
| `batcher` | `none`, or the most items and logical bytes in a batch, and a value shared by every batch | |
| `processor graph` | A graph that only this state uses | |
| `sink` | `collect`, or a writer alias with its arguments | |
| `encode` | Optional. The format and shape of the written results. | |

**Static rules.**

1. The length of `items value` must be proved at most `max_items`. To map over a dictionary, use `entries`.
2. Without a batcher, the processor's input type must accept the selector's value. With one, it must accept `{input:I,items:list(T)}`, where `I` is the type of `input` and `T` that of the selector.
3. Let `R` be the processor's result type. If `tol_cnt` and `tol_pct` are both the literal `0`, the collected result is `list(R)`. Otherwise it is `list(result(R,problem))`, even when nothing fails.
4. With a writer, `res` is the receipt type that the contract declares.
5. Without a `decode` line, the reader returns items in the type that the contract declares. With one, `type` is a declared type and each row is [decoded](#decoding-json) into it.
6. The budget of a `child_run` unit comes from the host contract, not from this run.

| `decode from` | The reader supplies |
| --- | --- |
| `object` | One object, whose rows are the items |
| `listing` | A list of objects. The rows of all of them, in listing order, are the items. |
| `athena` | An Athena `UNLOAD` manifest, whose data objects hold the rows |
| `inventory` | An Amazon S3 inventory manifest. Each inventory row is an item. `format` must be `csv`. |

For `json`, `pointer` is an RFC 6901 pointer to an array or an object in the document, and `""` is the document itself. An object gives items `{key,value}` in document order. For `csv`, every cell is text, and a field of the row type is decoded from the cell of the same wire name as if it were JSON of its kind. A missing column, an extra column or a cell that does not fit is an invalid row.

**Execution.**

1. **Read.** Take the list, or pin an immutable snapshot of the source and count its items. More than `max_items` items, an invalid row or a source that cannot be pinned is `ReaderFail`. An empty collection runs no units and succeeds with an empty result.
2. **Select.** Evaluate the selector once for each item, in order.
3. **Batch.** Fill each batch in order while both limits allow. An item that exceeds `max_bytes` alone is `DataLimit`. A batch is never empty and never split. A batch or an unbatched item is a **unit**.
4. **Dispatch.** Start units in order, with at most `conc` units started and not yet committed.
5. **Commit.** Commit results in order, whatever the order of completion. A finished unit waits for the units before it and keeps its place in `conc`.
6. **Tolerate.** When a unit fails, add its item count to `F`. With `N` items in all, the map stops with `ExceedTol` as soon as the following holds. Equality is tolerated.

   ```text
   F > tol_cnt  or  100 × F > tol_pct × N
   ```

7. **Write.** A `collect` sink returns the list. A writer stages results privately and publishes once, all or nothing. If publication fails, the error is `WriterFail`, and nothing is visible.

When the map stops, no unit starts, running units are cancelled and nothing is published. Effects that finished units had outside the run remain.

| `encode shape` | What is written for each unit, in order |
| --- | --- |
| `full` | A record with the unit's position, identity, input, status, start and end times, and its result or problem |
| `compact` | The result, or the problem of a failed unit |
| `flat` | As `compact`, with a result that is a list written as its items |

Without an `encode` line the writer receives `compact` values and its contract fixes the format.

**Errors.** `ReaderFail`, `WriterFail`, `ExceedTol`, `DataLimit` and, for failures in `child_run` creation, `ChildRefused`. With zero tolerance the first failed unit is `ExceedTol`, and `err.origin` is the unit's own code.

**Example.**

```vl state
node score kind=map uses=[in.day] sets=[receipt]
  map mode=child_run label=scores max_items=500000 conc=1000 tol_cnt=500 tol_pct=1
  source id=exports caps=[read] to=60s args={key=concat("scores/",in.day,".csv")}
  decode from=object format=csv header=first delim=comma type=score_row
  selector value={position=index,row=item}
  batcher max_items=100 max_bytes=65536 input={day=in.day}
  processor graph=score_batch
  sink id=archive caps=[write] to=120s args={prefix=in.day}
  encode format=jsonl shape=flat
  ok set=[receipt=res] next=finish
  err on=[ExceedTol] class=quality next=stop
  err on=[*] class=batch next=stop
```

### Reduce

**Purpose.** Run one graph for each item, in order, where each step receives the result of the step before. Use it when a step needs an effect or a service result. For a computation alone, use [`foldl`](#folds).

**Grammar.**

```ebnf
Reduce = "reduce" Uses "  reduce label=" name " max_items=" positive " init=" Expr newline
         Source Selection Processor [ Repeat ] Outcomes .
```

| Line and field | Type | Limits |
| --- | --- | --- |
| `label` | A name, unique in the program | 1–40 bytes |
| `max_items` | The most items the state accepts | 1–1,000,000 |
| `init` | The first carried value | |
| Source | As for [`map`](#map) | |
| `selector value` | The processor's input. Reads `carry`, `item` and `index`. | |
| `processor graph` | A graph that only this state uses | |

**Static rules.** The type of `carry` is the processor's result type, `R`. `init` must be proved to be in `R`. `res` has type `R`. The [accumulator rule](#accumulators-and-carries) applies.

**Execution.**

1. Read the source as a `map` does. Evaluate `init` once.
2. For each item in order, evaluate the selector, run the processor and make its result the new `carry`. Commit each step before the next begins.
3. Succeed with the last `carry`. With no items that is `init`.

One step runs at a time. Nothing is reordered, skipped or tolerated.

**Errors.** `ReaderFail`, `DataLimit` and `ChildFailed` from the first step that fails.

**Example.**

```vl state
node post kind=reduce uses=[entries] sets=[]
  reduce label=ledger max_items=12 init=0
  items value=v.entries
  selector value={balance=carry,entry=item}
  processor graph=post_entry
  ok set=[] succeed=res
  err on=[*] class=ledger next=stop
```

### Loop

**Purpose.** Run one graph repeatedly until a test passes, with a fixed ceiling.

**Grammar.**

```ebnf
Loop = "loop" Uses "  loop max=" positive " init=" Expr " graph=" name " until=(" Expr
       ") exhausted=" ( "fail" | "return" ) newline [ Repeat ] Outcomes .
```

| Field | Type | Limits |
| --- | --- | --- |
| `max` | The most rounds | 1 through the host's loop ceiling |
| `init` | The first carried value | |
| `graph` | A graph that only this state uses | |
| `until` | `bool`, reading `carry` | |
| `exhausted` | What to do when no round passes the test | `return` needs the host's permission for this state, or it is `E_GRANT` |

**Static rules.** The graph's input and result types must be the same type `A`, which is the type of `carry` and of `res`. `init` must be proved to be in `A`.

**Execution.**

1. Evaluate `init`.
2. Spend one round and run the graph with `carry` as its input. The spent round is recorded first, so a restart cannot win it back.
3. Make the result the new `carry` and evaluate `until`. If it is true, succeed with `carry`.
4. If rounds remain, repeat from step 2. Otherwise `fail` raises `LoopLimit`, and `return` succeeds with `carry`.

The graph always runs at least once. The test comes after the round.

**Errors.** `LoopLimit`, and `ChildFailed` from a round that fails.

**Example.**

```vl state
node poll kind=loop uses=[in.job] sets=[]
  loop max=30 init={done=false,job=in.job} graph=poll_once until=(carry.done) exhausted=fail
  ok set=[] succeed=res.job
  err on=[*] class=poll next=stop
```

### Call

**Purpose.** Run another workflow.

**Grammar.**

```ebnf
Call = "call" Uses "  call mode=" ( "wait" | "start" ) " flow=" name " caps=" Names
       " to=" Duration " args=" Expr newline Retry Outcomes .
```

| Field | Type | Limits |
| --- | --- | --- |
| `mode` | `wait` runs the other workflow and uses its result. `start` starts it and goes on. | A mode that the host grants for `flow` |
| `flow` | A workflow alias. The contract binds it to one deployment. | |
| `caps` | [Names](#common-clauses) | Exactly the contract's set |
| `to` | For `wait`, the time for the called run to finish. For `start`, the time for it to be accepted. | |
| `args` | The called workflow's input type | |

**Static rules.**

1. Calls between deployments must not form a cycle, and a chain of `wait` calls is at most 16 deep. The host contract establishes both, or the program is refused with `E_CYCLE`.
2. With `wait`, `res` has the called workflow's result type. With `start`, `res` is `{run:str}`, the identity of the new run.

**Execution.** The called run has its own identity, input validation, history, deadline and budget. Its identity derives from this state's [operation key](#effects), so a lost response or a restart finds the same run and never starts a second one. An ordinary retry starts a new run, which needs the same permission as a [repeat](#retry).

| | `wait` | `start` |
| --- | --- | --- |
| Succeeds when | The called run succeeds | The called run is accepted |
| If this run is cancelled or times out | The called run is cancelled | The called run continues |
| If the called run fails | `ChildFailed`, with its code as `err.origin` | No effect here |

**Errors.** `ChildRefused` if the called workflow does not accept the run, `ChildFailed`, `Timeout` and `Socket`.

**Example.**

```vl state
node bill kind=call uses=[in.customer,total] sets=[invoice]
  call mode=wait flow=billing caps=[run] to=600s args={cents=v.total,customer=in.customer}
  retry none
  ok set=[invoice=res.invoice] next=ship
  err on=[*] class=billing next=stop
```

### Ask

**Purpose.** Suspend until a person answers.

**Grammar.**

```ebnf
Ask = "ask" Uses "  ask role=" name " caps=" Names " to=" Duration " value=" Expr newline Outcomes .
```

| Field | Type | Limits |
| --- | --- | --- |
| `role` | A role alias in the contract. It names who may answer. | |
| `caps` | [Names](#common-clauses) | Exactly the contract's set |
| `to` | How long to wait | |
| `value` | What the person is shown | The contract's question type |

**Static rules.** `res` has the answer type that the contract declares for `role` at this state.

**Execution.** Evaluate `value` once and record the open request with its deadline. The run suspends and holds no worker. An adapter outside the run shows the request to people who hold the role, as often as it likes. An answer is accepted only if all of these hold.

1. The request is open and its deadline has not come.
2. The host has authenticated a person, and the person holds the role.
3. The grant is still in force.
4. The answer fits the answer type.

Any other answer is refused and changes nothing. The first accepted answer closes the request. A "no" is an answer and takes the `ok` line. The answer of a model, a service account or the workflow itself is not a person's answer, and the host must not accept it.

The record holds a public identity for the person who answered. The program cannot read it. Replay uses the recorded answer and never asks again. A restart leaves an open request open, with its deadline unchanged.

**Errors.** `Timeout`.

**Example.**

```vl state
node approve kind=ask uses=[in.number] sets=[approved]
  ask role=release_owner caps=[approve] to=86400s value={pr=in.number}
  ok set=[approved=res.approved] next=gate
  err on=[*] class=approval next=stop
```

### Event

**Purpose.** Suspend until a matching event arrives from outside. When this workflow itself calls the service that will answer, use a [`task`](#task) with `mode=token`.

**Grammar.**

```ebnf
Event = "event" Uses "  event name=" name " caps=" Names " to=" Duration " key=" Expr newline Outcomes .
```

| Field | Type | Limits |
| --- | --- | --- |
| `name` | An event alias in the contract. It names one kind of event from one source. | |
| `caps` | [Names](#common-clauses) | Exactly the contract's set |
| `to` | How long to wait | |
| `key` | Which event of that kind | `str` of 1–256 bytes, or `unit` if the contract says any event will do |

**Static rules.** `res` has the payload type that the contract declares for `name`.

**Execution.** Evaluate `key` once, record the open wait and suspend.

1. An event matches if its tenant and alias are the same and its key has the same bytes. There are no patterns.
2. Only an event accepted after the wait is recorded can match. An earlier event is not kept. If the event could come first, open the wait in a branch of a [`parallel`](#parallel) before the step that causes it.
3. An event goes to every open wait that it matches. A wait takes the first event that matches and closes.
4. An event whose payload does not fit the payload type is refused at the edge and matches nothing.
5. The adapter authenticates the source. A workflow cannot send an event to itself or to another run.

**Errors.** `Timeout`.

**Example.**

```vl state
node deployed kind=event uses=[in.sha] sets=[]
  event name=deploy_finished caps=[read] to=3600s key=in.sha
  ok set=[] succeed=res.status
  err on=[*] class=deploy next=stop
```

### Observe

**Purpose.** Bring one fact that is not determined by the input into the run, and record it.

**Grammar.**

```ebnf
Observe = "observe" Uses "  observe kind=" ( "time" | "uuid" | "random" ) newline Outcomes .
```

| `kind` | Type of `res` | Value |
| --- | --- | --- |
| `time` | `instant` | The current UTC time in whole seconds |
| `uuid` | `str&len==36` | A random version 4 UUID in lower case |
| `random` | `int&>=0` | A uniform number from 0 through 2⁶³−1 |

**Static rules.** The host contract must permit this kind at this state, or it is `E_GRANT`.

**Execution.** Obtain the fact once, record it and continue. Replay uses the record. This is the only source of time, identity and randomness. To get many random numbers from one observation, use [`mix`](#numbers).

**Errors.** `TaskFailed` if the fact cannot be obtained.

**Example.**

```vl state
node draw kind=observe uses=[] sets=[winner:(int&>=0&<=99)]
  observe kind=random
  ok set=[winner=res%100] next=announce
  err on=[*] class=random next=stop
```

### Report_fail

**Purpose.** Send one report about an error and then end the graph in that error.

**Grammar.**

```ebnf
ReportFail = "report_fail" Uses "  report target=" name " caps=" Names " to=" Duration
             " value=" Expr newline .
```

| Field | Type | Limits |
| --- | --- | --- |
| `target` | A reporter alias in the contract | |
| `caps` | [Names](#common-clauses) | Exactly the contract's set |
| `to` | Time for the one attempt | |
| `value` | The contract's report type | |

**Static rules.** Only handler edges may lead here. `sets` must be empty.

**Execution.** Send the report once, without retry. Then end the graph in the original error, whether the report was delivered or not. Delivery is recorded separately.

**Errors.** The original error. A failure to report never replaces it.

**Example.**

```vl state
node alarm kind=report_fail uses=[in.order] sets=[]
  report target=oncall caps=[page] to=10s value={code=err.code,order=in.order}
```

## Execution

### Runs

A **run** is one execution of one admitted program on one input. It is in exactly one of these statuses.

| Status | Meaning | Final |
| --- | --- | --- |
| `running` | It has work in progress or is suspended | |
| `succeeded` | The root graph returned a result | Yes |
| `failed` | The root graph ended in a declared failure or an unhandled ordinary error | Yes |
| `cancelled` | An authorized caller cancelled it | Yes |
| `faulted` | A [hard fault](#hard-faults) ended it | Yes |

A final status never changes. A caller starts a run with an input and may give it a name. Within a deployment, the same name with the same input finds the existing run, and the same name with another input is refused.

Each graph invocation has its own frame, which holds its input, its slots, its current state and its counters. An invocation is identified by its **path**: the states and the branch, unit and round numbers that lead to it from the root.

### Steps

Execution proceeds in steps. A step reads the frame as it was, checks authority and budget, computes, and commits its record and its successor state together or not at all. Two steps of different branches or units may run in any order, because neither can see the other.

Given the same program, contract, input and recorded observations, the sequence of states, the values, the charges and the operations requested are the same on every implementation. Elapsed time and the order in which services answer are observations. They are recorded and replayed.

### Deadlines

1. Time is counted in whole seconds. The run's deadline is `to` seconds after its accepted start.
2. Every other deadline is the sooner of its own and those of everything that encloses it.
3. A deadline excludes its own instant. A result that arrives at the same second as the deadline has lost.
4. The run's deadline ends the run as `faulted` with `RunTimeout`. No handler sees it and no retry extends it.
5. Time spent stopped or restarting counts.

Events that carry the same second are handled in this order: hard fault, cancellation, the run's deadline, attempt timeout, heartbeat expiry, the end of a wait, everything else. Within one rank the recorded order of arrival decides.

### Cancellation

Cancelling a run revokes its tickets, closes its open waits and requests, and cancels its branches, its units and the runs it started with `mode=wait`. Jobs started in `sync` mode are asked to stop, within a bound. Cancelling cannot undo an effect that has happened.

### Evaluation and commit

A route's assignments and its exit are one step. If the state's operation succeeded and the step has committed, the operation is never performed again.

## Effects

An **effect** is an operation that leaves the run: a `task`, `http`, `call`, reader, writer, `ask`, `event` or report. The host contract says for each whether it **mutates**, that is, changes something outside.

### Operation identity

Every effect has an **operation key**. It is the [canonical encoding](#appendix-f-canonical-encoding) of this list.

```text
[tenant, deployment, run, path, state, role, operation, ordinal]
```

`path` is the invocation path, which includes the attempt number of every enclosing repeat. `operation` is the kind of effect. `ordinal` counts the staged units of a writer and is otherwise zero. The attempt number of the effect itself is not in the key. Every attempt sends the key and the same argument bytes.

### Intent and outcome

1. Before an attempt is dispatched, its key, arguments and attempt number are recorded as an **intent**. A recorded intent spends one send, whether or not the request left the machine.
2. An outcome counts only when it is recorded. The first outcome recorded for an attempt that is still live is the outcome.
3. After a crash, an intent without an outcome is **unresolved**. It shows that a request may have been sent. It shows nothing about what the service did.

### Repeating an effect

| Effect | `idem` | Retry |
| --- | --- | --- |
| Does not mutate | `none` | Allowed |
| Mutates, and the contract guarantees deduplication by key | `logical` | Allowed |
| Mutates, without that guarantee | `none` | Not allowed. A retrier or `ratelimit` line is `E_IDEM`. |

Deduplication means that the service performs the operation at most once for a key, returns the same recorded outcome to every repeat, and keeps that record for as long as the run could still repeat it. Any other value of `idem` is `E_IDEM`. An HTTP method proves nothing about deduplication.

### Unresolved effects

An unresolved mutation is settled by asking the adapter about its key.

| Answer | Meaning | What follows |
| --- | --- | --- |
| `Final(outcome)` | The operation was performed or refused, with this outcome | The outcome is recorded as if it had just arrived |
| `NoEffect` | No attempt so far has had or can have an effect | The error applies and the retry rules decide |
| `Pending` | Not settled | Ask again, within the contract's bound |
| Anything else | Unknown | The run ends as `faulted` with `Indeterminate` |

A mutation whose outcome is unknown is never sent again and never treated as handled. An effect that does not mutate may be sent again within its retry allowance.

## Errors

### Error names

These are the built-in ordinary errors.

| Name | Raised when |
| --- | --- |
| `Timeout` | An attempt, an `ask` or an `event` reached its deadline |
| `HbTimeout` | No heartbeat came within `hb` |
| `Socket` | The connection failed or broke before a final status |
| `TaskFailed` | The service reported a failure that has no declared code, or returned data that does not fit its declared type |
| `DataLimit` | External data, or an item alone in its batch, exceeded its size bound |
| `ReaderFail` | A source could not be pinned, was too long or held an invalid row |
| `WriterFail` | A writer confirmed that it published nothing |
| `ExceedTol` | A `map` exceeded its tolerated failures |
| `LoopLimit` | A `loop` with `exhausted=fail` used every round |
| `ChildFailed` | A child graph or a called run ended in failure |
| `ChildRefused` | A called workflow or a unit's run was not accepted |
| `100`–`599` | An HTTP status, by number |

A host contract may declare further names for an action. They must match `error_code`, and they must not repeat a name in this table or in the next.

There is no error for a failed expression, a missing field, an unmatched choice or a wrong type. An admitted program cannot produce one.

### Hard faults

A hard fault ends the run. No retry, handler or tolerance applies to it.

| Fault | Cause |
| --- | --- |
| `RunTimeout` | The run's deadline passed |
| `Cancelled` | An authorized cancellation. The status is `cancelled`. |
| `Revoked` | A grant the run depends on was withdrawn |
| `BudgetSpent` | A counter reached a host limit that the proof does not cover, such as the number of restarts |
| `Indeterminate` | The outcome of a mutation cannot be established |
| `Diverged` | Replay or stored state does not match the record |

Naming a hard fault in an `on=` list is `E_ERRORS`. This differs from a language in which a wildcard can catch everything. A program cannot continue past a fault whose consequences it cannot know.

### Propagation

1. An ordinary error is offered to `ratelimit`, then to the retriers, then to the handlers of the state where it happened.
2. The state a handler leads to ends the graph in failure, or supplies a fallback and goes on.
3. A graph that ends in failure raises `ChildFailed` at the state that ran it. In a `map`, it counts as a failed unit.
4. At the root, the run ends as `failed`, with the last `code` and `cause`.

## Durability

### History

A run's **history** is an append-only sequence of records. It begins with the identities of the program, the contract and the checker, and with the input. Each step, observation, intent, outcome, timer, ticket, accepted answer and terminal status is one record, written before anything can depend on it. The run's state is a function of its history and of nothing else.

An implementation may store snapshots and may discard records that a snapshot covers, if replay from the snapshot gives the same state and the same decisions.

### Resume

After a restart, an implementation reads the history, [re-checks admission](#when-the-check-runs), takes exclusive ownership of the run, settles [unresolved effects](#unresolved-effects) and continues. Recorded results are used and never requested again. Deadlines, spent attempts, spent rounds and charges keep their values. At most one owner can extend a history.

### Redrive

A redrive continues work that ended in `failed`, `cancelled` or `faulted`. A final status never changes, so a redrive starts a **successor run**.

1. The successor has the same program, contract identity and input as its predecessor, and its own identity. `ctx.run.redrives` is one greater.
2. It begins with the predecessor's history up to the states that did not complete. Completed states, branches, units and rounds keep their results and are not run again.
3. Each state that did not complete is entered again with the slots it had, with fresh attempts and fresh retry counts. In a `reduce` or a `loop` that is the step or round that did not complete.
4. The successor has a new deadline of `to` seconds and a new budget.
5. Every mutation the predecessor left unresolved must first be settled. If one cannot be, the redrive is refused.
6. A `fail` state fails again. To change what happens, change the program or the input and start a new run.

The contract says who may redrive, within how many seconds and how many times. A redrive outside those limits, or of a `succeeded` run, is refused with `E_REDRIVE`.

## The host contract

The **host contract** is the trusted half of a deployment. The host writes it, or a tool the host trusts. The author of a program never supplies it, and a checker must obtain it through a channel that the author cannot write to. This specification defines its content. Its file format belongs to the implementation.

| Part | Content |
| --- | --- |
| Identity | Tenant, deployment and the accepted checker identities |
| Program | The canonical source bytes that it approves |
| Types | Named types, in the language of [Types](#types). The input and result types of the root graph. |
| Trigger | The permitted [trigger](#triggers) and how its adapter builds the input |
| Grants | For each operation at each state: the alias, its mode, its capabilities, argument and result types, declared errors, credential alias, origin and methods, path type, limits for `to`, `hb` and `conc`, whether it mutates and whether it deduplicates |
| Flows | For each `flow` alias, the deployment it names and the modes allowed |
| People and events | For each `role`, who may answer and the answer type. For each event alias, the source and payload type. |
| Permissions | The states that may observe `time`, `uuid` or `random`, the loops that may use `exhausted=return`, and the composite states that may [repeat](#retry) effects |
| Error codes | The codes that `fail` may declare in public |
| Limits | The ceilings in the next table |
| Redrive | Who, how soon and how often |

### Limits

| Limit | Limit |
| --- | --- |
| Source bytes | Physical sends |
| Checker fuel and solver resource | Adapter operations, lookups included |
| Work units for a run | Child runs |
| `max_bytes` | Bytes of output |
| Memory | The run's deadline |
| Concurrent lanes | Loop rounds |
| Operations in progress | Restarts of a run |
| History records | Work and time for cleanup |
| History bytes | Accepted events |

Every limit must be present. Zero disables the resource.

### Grants

1. An operation is matched as a whole against one grant for its state. Parts of two grants never combine. No match is `E_GRANT`.
2. A grant for a state that does not exist, or that the program does not use, is `E_GRANT` too, so the contract and the program describe the same thing.
3. Authority is checked when an operation is dispatched, when its result arrives and when a run resumes.

### Public data

Every value in a program is public to the people who can read its history. A host type may be marked `derived` or `secret`. A program that uses such a type anywhere is refused with `E_SECRET`. Secrets reach a service only through a credential alias, which the adapter resolves. Programs cannot read a secret, test it, measure it or learn whether it exists.

### Program identity

A **deployment** binds five things.

1. The canonical source bytes.
2. The host contract.
3. The checker identity.
4. The adapter and worker identities that the contract names.
5. The [evidence](#evidence).

Identity is by bytes. Two programs that mean the same and differ in one byte are different programs, and approval of one is not approval of the other. Changing any of the five makes a new deployment. A run is pinned to the deployment it started with. A host may point an alias at a new deployment. Runs that have started do not move.

## Verification

A program runs only if a checker has proved that it cannot go wrong in the ways listed here. The proof is made for every input that the types allow, not for samples.

### Admission

The checker applies these phases in order. The first phase that fails decides the [diagnostic](#diagnostics).

| Phase | Decides | By |
| --- | --- | --- |
| 0. Framing | Size, encoding, edition and checker identity | Checker |
| 1. Grammar | The whole file matches `SourceFile`. Order and duplicates. | Checker |
| 2. Structure | Targets, acyclic graphs, ownership, reachability and handlers | Checker |
| 3. Data | Scope, types, records, patterns, `uses`, `sets` and `case` coverage | Checker |
| 4. Authority | Grants, capabilities, triggers, tokens, repeats, error lists and public data | Checker |
| 5. Proof | Every [verification condition](#verification-conditions) | Z3, on goals the checker generates |
| 6. Evidence | The plan to be run is the program that was checked | Checker |
| 7. Start | The input fits its effective type. Grants are still in force. Capacity is available. | Runtime |

In phase 7 an input that does not fit is `E_INPUT`, a withdrawn grant is `E_REVOKED` and missing capacity is `E_CAPACITY`. In each case no run starts.

Phases 0–6 depend only on the canonical source, the contract and the checker identity.

### Verification conditions

The checker walks every graph along every path, carrying the facts that hold there. At each point below it emits one **goal**: a set of premises and a conclusion.

| Condition | Goal at each place | Refusal |
| --- | --- | --- |
| Overflow | The result of every integer operation is an `int`. The result of every float operation is finite. | `E_OVERFLOW` |
| Division | Every divisor is not zero | `E_DIV_ZERO` |
| Index | `0 <= i < len(xs)` for every `xs[i]` and `set_at` | `E_INDEX` |
| Operand | The "Must be proved" column of every other built-in | `E_RANGE` |
| Type | Every value is in the type of the place that receives it: a slot, an annotated read, an argument, an input, a result, a `check` and a configured limit | `E_RANGE` |
| Merge | Where paths meet, the slot names and kinds agree, which the checker decides from the types. Every fact kept after the meeting point holds on each path into it. | `E_JOIN` |
| Exhaustiveness | Every alternative that the type of a `case` subject allows has an arm. The checker decides this from the type. | `E_CASE` |
| Liveness | Every route of a `choice` can be taken | `E_DEAD` |
| Size | Every value fits `max_bytes` | `E_LIMIT` |
| Count | Every list fits `max_items`. Every window fits `conc`. | `E_LIMIT` |
| Time limits | `hb < to`, and every limit is within its ceiling | `E_TIMEOUT` |
| Budget | The [worst case](#budgets) of each resource is within the contract's limit | `E_WORK` |
| Termination | Every loop and reduce has a counter that starts at its ceiling and falls by one each round | `E_UNPROVED` |

There is no goal for arithmetic that an author believes cannot happen. If the facts do not rule it out, the program must.

### Symbolic values

The checker represents each value by the symbols that matter for the goals.

| Value | Symbols and facts |
| --- | --- |
| `int`, `instant` | One integer variable with the bounds of its type |
| `bool` | One Boolean variable |
| A join of literals | One integer variable that ranges over the sorted literals |
| `str`, `bytes` | One integer variable for the byte length. The text itself is represented by a regular language that contains it. |
| `float` | An interval of binary64 endpoints. It has no solver variable. |
| record, tuple | The symbols of each member |
| `list`, `dict` | One integer variable for the length, and the symbols of one arbitrary item |
| `option`, `result`, `variant` | One integer variable for the alternative, and the symbols of each payload |

1. Two reads of one immutable value have the same symbols. Two calls of a service have different symbols.
2. The result of a service, a source, a person or a child graph is an arbitrary value of its declared type. Nothing else is assumed about it.
3. A child graph is checked once, for an arbitrary value of its input type. At the state that runs it, the checker uses its result type and, for accumulators, the change in each integer field along each path.

**Conditions.** On each route, in each arm, and in each operand that a guard protects, the guard is a premise and so are the negations of the earlier guards.

**Arithmetic outside the logic.** A product of two variables becomes a fresh variable between the least and greatest products of their bounds. Division by a constant becomes a fresh quotient and remainder with the defining equations. Division by a variable becomes a fresh quotient and remainder bounded by the operands. These replace an exact value by a range that contains it. They can cause a refusal and never an acceptance that is wrong.

**Floating point.** Goals about `float` values are decided by interval arithmetic with the exact rounding of binary64. They are not sent to Z3. A guard that compares a `float` with a constant narrows the interval where the guard holds.

**Text.** A goal that a text is in a type is two goals. One compares byte lengths. The other asks whether the regular language that represents the text is included in the type's patterns and literals, and it is decided by automata. A literal represents itself, `decimal` represents its spelling, `concat` joins languages, and a built-in without a rule represents every text within its length. A guard that is `matches`, or that compares a text with a literal, narrows the language where it holds.

**Other tests.** A test that none of these rules can express, such as `contains`, becomes a fresh Boolean variable. The same test on the same values has the same variable.

### Accumulators and carries

A fold, a `reduce` and a `loop` need a fact that holds before every round. The checker finds it in a fixed way. It tries these rules in order for each integer, each length and each list that the accumulator holds.

1. **Claimed.** If the seed is `check(e,type.T)`, the accumulator has type `T`. For a `loop` or `reduce` it has the declared type of `carry`. The goals are that the seed is in `T` and that the body maps `T` into `T`.
2. **Counted.** Let `k` be the number of rounds done. If on every path the body adds to the value an amount between constants `a` and `b`, then the value is between `seed + k·a` and `seed + k·b`, with `k` at most the greatest number of rounds less one when a round begins. The goal is the same as in rule 1, with this fact as a further premise.

If neither rule succeeds, the program is refused with `E_UNPROVED`. The author can supply a tighter type with `check`, change the computation or clamp the value.

For example, `foldl(xs,0,total,x,total+x.score)` with at most 100 scores in 0..100 satisfies rule 2 with `a = 0` and `b = 100`. The total is within 0..10000, and no sample was run to learn that.

### Maps of any size

A `map` is checked with one arbitrary item at an arbitrary position. Its obligations do not grow with the number of items. The checker relies on these facts, which the execution rules for [`map`](#map) establish and a runtime must preserve.

- Each item is in exactly one unit, and units are in order.
- The units are at all times divided into not started, in progress, finished and waiting, and committed. The committed units are a prefix.
- In progress and waiting together never exceed `conc`. Units start in order, so the oldest uncommitted unit always has a place and the map can always proceed.
- The failure count is the sum over the committed prefix.

### Budgets

The checker computes an upper bound for each resource in the contract's limits, in exact integers. It uses proved maxima for every length, count and computed limit. The comparison with the contract is a goal like any other.

| Construct | Additive resources, such as work, sends and history | Resources held at once, such as memory and lanes |
| --- | --- | --- |
| Sequence | The sum | The largest step, with everything still live |
| `choice` and handlers | The guards, then the costliest route | The largest route |
| An effect | One attempt times `max_sends`, with waits, heartbeats and lookups | One attempt, held until it is settled |
| `parallel` | The sum of the branches and the join | The sum of the branches, with the join |
| `map` | Reading, `max_items` times selection and processing, and writing | `conc` times one unit, with the committed results |
| `reduce`, `loop` | Rounds times one round | One round |
| A repeat | The whole operation times one plus the sum of `max` | One operation |

Cleanup, cancellation and the final record have a reserve that nothing else may use.

### The logic

Every goal sent to Z3 is a closed script in the SMT-LIB 2.6 language. Its logic is `QF_LIA`: quantifier-free linear arithmetic over the integers, with Boolean structure. The checker eliminates lists, records, text, floats and products as [described](#symbolic-values) before it writes the script. Validity in this logic is decidable.

To prove a conclusion, the script asserts the premises and the negation of the conclusion.

| Goal | Accepted answer | Meaning |
| --- | --- | --- |
| Proof | `unsat` | No value breaks the conclusion |
| Liveness | `sat` | Some value reaches the route |

A liveness goal is asked about ranges that contain the exact values. It can miss a dead route and never refuses a live one.

Every other answer refuses the program. That includes `unknown`, a resource limit, a crash, no answer and output that is not exactly one of the two words. For a proof goal, `sat` refuses with the code of its condition and may give a counterexample. `unknown` refuses with `E_UNPROVED`.

Premises that contradict each other prove anything. Before it relies on a path, the checker asks a liveness goal for the types at the start of each graph. Bottom there is `E_BOTTOM`.

### Determinism

The same program, contract and checker identity give the same verdict everywhere. These rules make that so.

1. **Checker identity.** The checker identity is a record of the edition, the checker's version and build digest, the exact Z3 version and the digest of the Z3 binary. Changing any of them makes a new identity. A host lists the identities it accepts.
2. **Scripts.** The goals, their order, the names of their symbols and the bytes of their scripts are functions of the canonical source and the contract.
3. **Process.** Each goal runs in a new solver process with no state from another goal. The process has no network, no files and one thread.
4. **Options.** Every script begins with these lines.

   ```text
   (set-option :auto_config false)
   (set-option :smt.random_seed 0)
   (set-option :sat.random_seed 0)
   (set-option :parallel.enable false)
   (set-option :timeout 4294967295)
   (set-option :rlimit 20000000)
   (set-logic QF_LIA)
   ```

5. **Resource limit.** The solver is stopped by `rlimit`, which counts its own steps and is the same on every machine. The timeout value above turns the wall-clock timeout off. If a watchdog ends the process because of elapsed time, there is no verdict, and the program is not admitted until the check is run again.
6. **Fuel.** The checker counts its own steps, goals and bytes against the contract's checker fuel. Running out is `E_UNPROVED`.

### Evidence

A successful check produces a record.

| Field | Content |
| --- | --- |
| Identities | Digests of the canonical source and the contract, and the checker identity |
| Goals | For each goal in order: its condition, its place in the source, the digest of its script, the answer and the `rlimit` count spent |
| Budgets | The proved worst case of every resource |
| Plan | The digest of the checked program in the form that the runtime executes |

Evidence records a check. It is not permission to skip one.

### When the check runs

The complete check, phases 0–6, runs at each of these points.

1. When a deployment is created.
2. Before every start of a run.
3. Before every resume and every redrive.

At points 2 and 3 the checker generates every goal again, compares the scripts' digests with the evidence, runs Z3 again and compares the answers. Any difference is `E_EVIDENCE`, and nothing runs. An implementation may keep the result of a check in memory for the life of the process that made it, if the source, the contract and the checker are the very bytes that process checked and nothing outside it can write to them. It must not accept a stored result from a disk, a network or another process.

### Diagnostics

A refusal produces one line of ASCII, at most 512 bytes, ending in LF.

```text
E@main.calculate:7:22 [E_DIV_ZERO] field=out rule=divisor
```

It gives the graph and state, the one-based line and byte column in the file as written, the code, the field and the rule. An unknown part is `-`. The first failing phase decides. Within it the lowest position wins, and then the code that is first in ASCII order. A counterexample, if the host has allowed a channel for it, is a value of the graph's input type.

A diagnostic never contains source literals, input data or secrets. A checker never changes a program. It may not propose a change that adds an effect, widens a limit or removes an obligation.

## Strictness

This chapter collects what stops an author from getting a program past the rules without obeying them. The author is assumed to be capable, fast and indifferent to intent, as a language model may be.

1. **The grammar is closed.** Every byte of a program is matched by a production. An unknown word, field, option or function is an error. There is no extension point, plug-in, include or pragma.
2. **There are no suppressions.** No annotation, comment, flag, option or environment variable turns off a check, lowers its severity or marks something as trusted. An `allow`, `ignore`, `assume`, `unsafe`, `any` or `todo` does not exist in the language.
3. **There are no warnings.** A program is admitted or refused.
4. **A claim is an obligation.** Types on reads and writes, `check` and `sets` are things the checker must prove. Nothing the author writes becomes a premise without proof.
5. **No default grants anything.** An absent line means less. An absent grant, an absent limit or an absent answer is a refusal. Data defaults can only choose a value the host allows.
6. **Narrowing only.** A source type is met with the host's type. No syntax joins a source type to a host type, so no program can widen its input, its result or a service's contract.
7. **The author supplies one file.** The contract, grants, limits, credentials, checker identity and evidence come from the host. A program cannot name, include or influence them. Evidence that comes with a program is ignored.
8. **Exact bytes.** Approval is for the canonical source bytes. Any change, however small, needs approval and a check again.
9. **Checked again, every time.** The check runs before every start, resume and redrive. A stored verdict is never enough.
10. **Nothing runs without passing.** There is no mode, environment or entry point that executes a program that has not been admitted under its contract. That includes test runs, previews and dry runs.
11. **Doubt refuses.** An unknown answer, a limit, a missing file or a mismatch is a refusal. There is no fallback to a weaker check.
12. **Every path is covered.** Errors must have handlers, `case` must cover every alternative and every route must be reachable. Code that cannot run is an error, so it cannot hide.
13. **Effects are visible.** Everything that leaves the run is a state of its own, with its capabilities written out. An expression cannot perform an effect.
14. **Silence is detected.** `uses` and `sets` must match exactly, so an unused input or a forgotten result is an error.
15. **Diagnostics do not teach evasion.** A diagnostic says which rule failed and where. It does not offer a way to remove the rule.

### What the guarantee covers

If a program is admitted and the runtime, the adapters and the host meet their obligations, then for every input of the effective type:

- every expression yields a value of its type, with no overflow, division by zero, bad index or missing case
- every run ends in a final status, within its deadline and its proved budget
- every operation the run performs is one that the contract grants at that state
- no mutation is sent again without deduplication or proof that it had no effect
- every ordinary error is handled, or ends the graph that had it.

### What the guarantee does not cover

- **Intent.** The checker proves that a program is safe under its contract. It does not prove that the program does what someone wanted. A program that returns `"declined"` for every request can be admitted. A stronger contract narrows this gap. Review closes more of it.
- **A weak contract.** If the host grants too much or declares a type that is too wide, the checker enforces the host's mistake.
- **The world outside.** A service can break its contract, a person can answer wrongly and a credential can be stolen. Responses are checked against their types and not against the truth.
- **The trusted base.** The guarantee rests on the checker, on Z3, on the runtime, on the adapters and on the machines they run on. An error in one of them can break it. Re-checking detects changed files and does not detect an error in the checker itself.
- **Success.** A proof of termination does not promise a good result or a fast one. A run may end in `Timeout`.
- **Physical side channels.** Timing, power and shared hardware are outside this specification.

## Conformance

### Checkers

A conforming checker:

1. admits a program only if it satisfies every rule of this specification under the given contract
2. refuses every other program with the code that this specification assigns
3. generates the goals of [Verification](#verification-conditions), sends them to the Z3 build in its identity under the rules of [Determinism](#determinism), and accepts only the stated answers
4. has no option that accepts a program it would otherwise refuse
5. names the edition it implements and refuses every other.

A tool that checks some phases and not others must say so, and must not call its result admission.

### Runtimes

A conforming runtime:

1. executes only admitted programs and runs the check at the [required points](#when-the-check-runs)
2. follows [Execution](#execution), [Effects](#effects), [Errors](#errors) and [Durability](#durability) exactly
3. validates all external data against its declared type before the program can see it
4. enforces every limit while running, even though the checker has proved it
5. preserves the order of `map` results and the facts in [Maps of any size](#maps-of-any-size)
6. never performs an effect before its intent is stored.

### Hosts

A conforming host keeps the contract where the author cannot write it, authenticates people, workers and event sources, and protects stored histories from change.

## Compatibility

A file whose header has no `edition` field is written for edition 1.5, permanently. Its bytes, its meaning and its identity do not change, and this edition does not reinterpret it. Its grammar and rules are in [Legacy forms](velvet-1/legacy-forms.md#flow-edition-15). A tool must not add or remove the field on its own, because that makes a different program.

To move a 1.5 file to this edition, add ` edition=1.6` after `v=1`, make the changes below and have the result approved as a new program.

| Edition 1.5 | Edition 1.6 |
| --- | --- |
| `map(xs,x+1)`, `filter(xs,x>0)` | `xs.map(x,x+1)`, `xs.filter(x,x>0)` |
| `fold(xs,z,x+a)`, with fixed names | `fold(xs,z,a,x,x+a)` |
| `ifelse(p,a,b)` | `p?a:b` |
| `match_option(o,n,s)`, `match_result(r,s,f)` | `case` |
| `xs.size()` | `len(xs)` |
| `tag(t)`, `payload(t,k)` | `case` |
| An arithmetic fault at run time raises `QueryEval` | The checker proves that it cannot happen |
| `at(t,i)` | `t[i]` |
| A route that can never be taken is allowed | `E_DEAD` |
| `hb` on `http` may be a time | `hb=none` |
| At most 10 operators on one path of an expression | At most 32 |
| `err` has `cause`, `class` and `code` | Also `origin` |
| A `sink id=...` line without `args` | `args` is required |
| A `child_run` map cannot read its parent | The selector, the batch input and the arguments are values from the parent |
| No comments, types, triggers, `reduce`, `call`, `ask`, `event` or `worker` mode | Added |
| A handler leads to `fail` or `report_fail` | Also to `pass` and `succeed` |

Other notations that share the `.vl` suffix are described in [Legacy forms](velvet-1/legacy-forms.md). None of them is Flow.

## Appendix A: Step Functions parity

These tables list every state, field, error name, context field and intrinsic function of the [Amazon States Language](https://states-language.net/spec.html) and of [AWS Step Functions](https://docs.aws.amazon.com/step-functions/latest/dg/concepts-amazon-states-language.html), and the Flow construct that does the same work. **Excluded** marks what Flow leaves out on purpose, with the reason.

### States

| ASL state | Flow |
| --- | --- |
| Pass | [`pass`](#pass) |
| Task | [`task`](#task), [`http`](#http), [`call`](#call) |
| Choice | [`choice`](#choice) |
| Wait | [`wait`](#wait) |
| Succeed | [`succeed`](#succeed), or `succeed=` on a route |
| Fail | [`fail`](#fail), or `fail=` on a route |
| Parallel | [`parallel`](#parallel) |
| Map, inline | [`map`](#map) with `mode=lane` |
| Map, distributed | [`map`](#map) with `mode=child_run` |

[`reduce`](#reduce), [`loop`](#loop), [`ask`](#ask), [`event`](#event), [`observe`](#observe) and [`report_fail`](#report_fail) have no ASL state of their own.

### State machine fields

| ASL field | Flow |
| --- | --- |
| `Comment` | A [comment](#comments) |
| `StartAt` | `root` in the header and `start` on a `graph` line |
| `States` | The `node` lines of a [graph](#graphs) |
| `Version` | `v=1` and `edition` |
| `TimeoutSeconds` | `to` in the header |
| `QueryLanguage` | Excluded. There is one expression language. |

### Fields common to several states

| ASL field | Flow |
| --- | --- |
| `Type` | `kind` |
| `Next` | `next=` on a [route](#routes) |
| `End` | `succeed=` on a route |
| `InputPath`, `Parameters`, `Arguments` | `args`, `arg`, `path`, `hdr`, `qry`, `body`, `value` or `key`, written as an expression over `in` and `v` |
| `ResultSelector`, `ResultPath`, `OutputPath`, `Output` | Expressions over `res` in `set` or `succeed` |
| `Result` | A literal in a `pass` route |
| `Assign` | `set=[...]` |
| `Retry`, `Catch` | [Retry](#retry) and [Outcomes](#outcomes) |

### Retry and Catch fields

| ASL field | Flow |
| --- | --- |
| `ErrorEquals` | `on=[...]` |
| `IntervalSeconds` | `int` |
| `MaxAttempts` | `max`. For 0, leave the retrier out. |
| `BackoffRate` | `bo`, to two decimals |
| `MaxDelaySeconds` | `cap` |
| `JitterStrategy` `FULL`, `NONE` | `jit=full`, `jit=none` |
| `Next` in a catcher | `next` on an `err` line, to a `pass`, `succeed`, `fail` or `report_fail` state |
| `Assign`, `Output`, `ResultPath` in a catcher | `set` or `succeed` in that state, reading `err` |

### Task fields

| ASL field or pattern | Flow |
| --- | --- |
| `Resource` | `act`, `target` or `flow`, bound by the contract |
| `Credentials` | The credential alias in the grant, or `secret` on `http` |
| `TimeoutSeconds`, `TimeoutSecondsPath` | `to`, as a number or a [computed limit](#common-clauses) |
| `HeartbeatSeconds`, `HeartbeatSecondsPath` | `hb`, likewise |
| Request response | `mode=req` |
| Run a job, `.sync` and `.sync:2` | `mode=sync` |
| Wait for a callback, `.waitForTaskToken` | `mode=token` |
| Activities, `GetActivityTask`, `SendTaskSuccess`, `SendTaskFailure`, `SendTaskHeartbeat` | `mode=worker`, and the ticket rules of [`task`](#task) |
| `startExecution` | `call` with `mode=start` |
| `startExecution.sync`, `startExecution.sync:2` | `call` with `mode=wait` |
| HTTP task: `ApiEndpoint` | `target` and `path` |
| HTTP task: `Method`, `Headers`, `QueryParameters`, `RequestBody` | `m`, `hdr`, `qry`, `body` |
| HTTP task: `Authentication`, `InvocationConfig`, `ConnectionArn` | `secret` |
| HTTP task: `Transform`, `RequestBodyEncoding`, `RequestEncodingOptions`, `ArrayFormat` | The body encoding in the contract for `target` |

### Choice fields and operators

| ASL | Flow |
| --- | --- |
| `Choices` | `when` lines |
| `Default` | `else` |
| `Condition`, `Variable` | `cond` |
| `And`, `Or`, `Not` | `&&`, `\|\|`, `!` |
| `StringEquals`, `StringEqualsPath`, `NumericEquals`, `NumericEqualsPath`, `BooleanEquals`, `BooleanEqualsPath`, `TimestampEquals`, `TimestampEqualsPath` | `==` |
| `StringLessThan`, `StringLessThanPath`, `NumericLessThan`, `NumericLessThanPath`, `TimestampLessThan`, `TimestampLessThanPath` | `<` |
| `StringGreaterThan`, `StringGreaterThanPath`, `NumericGreaterThan`, `NumericGreaterThanPath`, `TimestampGreaterThan`, `TimestampGreaterThanPath` | `>` |
| `StringLessThanEquals`, `StringLessThanEqualsPath`, `NumericLessThanEquals`, `NumericLessThanEqualsPath`, `TimestampLessThanEquals`, `TimestampLessThanEqualsPath` | `<=` |
| `StringGreaterThanEquals`, `StringGreaterThanEqualsPath`, `NumericGreaterThanEquals`, `NumericGreaterThanEqualsPath`, `TimestampGreaterThanEquals`, `TimestampGreaterThanEqualsPath` | `>=` |
| `StringMatches` | [`glob`](#text), or `matches` for a pattern |
| `IsPresent` | `is_some` on an optional field |
| `IsNull` | `x==null` |
| `IsNumeric`, `IsString`, `IsBoolean` | [`kind`](#general), on a join of kinds |
| `IsTimestamp` | `is_some(parse_instant(s))` |

### Wait and Fail fields

| ASL field | Flow |
| --- | --- |
| `Seconds`, `SecondsPath` | `wait dur=` |
| `Timestamp`, `TimestampPath` | `wait until=` |
| `Error`, `ErrorPath` | `err` |
| `Cause`, `CausePath` | `cause` |

### Parallel and Map fields

| ASL field | Flow |
| --- | --- |
| `Branches` | `branch` lines |
| `Items`, `ItemsPath` | `items value=`. Use `entries` for an object. |
| `ItemReader`, its `Resource`, `Arguments` and `Parameters` | `source` |
| `ReaderConfig`, `InputType` `JSON`, `JSONL`, `CSV`, `PARQUET` | `decode from=object format=` |
| `InputType` `MANIFEST` with `ManifestType` `ATHENA_DATA`, `S3_INVENTORY` | `decode from=athena`, `decode from=inventory` |
| `Transformation` `LOAD_AND_FLATTEN`, `NONE` | `decode from=listing`, or no `decode` line for the listing itself |
| `CSVHeaderLocation` `FIRST_ROW`, `GIVEN`, and `CSVHeaders` | `header=first`, `header=["a","b"]` |
| `CSVDelimiter` `COMMA`, `PIPE`, `SEMICOLON`, `SPACE`, `TAB` | `delim=` |
| `ItemsPointer` | `pointer=` |
| `MaxItems`, `MaxItemsPath` | `max_items`, which is a promise and refuses a longer source. To take only the first items, use `slice`, or a reader argument. |
| `ItemSelector`, and `Parameters` of a Map | `selector value=` |
| `ItemBatcher`, `MaxItemsPerBatch`, `MaxItemsPerBatchPath` | `batcher max_items=` |
| `MaxInputBytesPerBatch`, `MaxInputBytesPerBatchPath` | `batcher max_bytes=` |
| `BatchInput` | `batcher input=` |
| `ItemProcessor`, `Iterator` | `processor graph=` |
| `ProcessorConfig`, `Mode` `INLINE`, `DISTRIBUTED` | `mode=lane`, `mode=child_run` |
| `ExecutionType` `STANDARD` | `mode=child_run` |
| `ExecutionType` `EXPRESS` | Excluded. See [Exclusions](#exclusions). |
| `MaxConcurrency`, `MaxConcurrencyPath` | `conc`. There is no value for "unlimited". |
| `ToleratedFailureCount`, `ToleratedFailureCountPath` | `tol_cnt` |
| `ToleratedFailurePercentage`, `ToleratedFailurePercentagePath` | `tol_pct` |
| `ResultWriter`, its `Resource`, `Arguments` and `Parameters` | `sink` |
| `WriterConfig`, `Transformation` `NONE`, `COMPACT`, `FLATTEN` | `encode shape=full`, `compact`, `flat` |
| `OutputType` `JSON`, `JSONL` | `encode format=` |
| `Label` | `label` |

### Error names in ASL

| ASL error | Flow |
| --- | --- |
| `States.ALL` | `*`. It never matches a [hard fault](#hard-faults). |
| `States.Timeout` | `Timeout` for a state. `RunTimeout` for the run, which cannot be caught. |
| `States.HeartbeatTimeout` | `HbTimeout` |
| `States.TaskFailed` | `TaskFailed`. It matches only itself. For its use as a wildcard, write `*` after a `Timeout` line. |
| `States.Permissions` | `E_GRANT` before the run, `Revoked` during it. A refusal by the service is an error name that the contract declares. |
| `States.BranchFailed` | `ChildFailed` |
| `States.ExceedToleratedFailureThreshold` | `ExceedTol` |
| `States.ItemReaderFailed` | `ReaderFail` |
| `States.ResultWriterFailed` | `WriterFail` |
| `States.DataLimitExceeded` | `DataLimit` |
| `States.Http.Socket` | `Socket` |
| `States.Http.StatusCode.NNN` | The status, such as `503` or `500..599` |
| `States.NoChoiceMatched` | Cannot occur. `else` is required. |
| `States.QueryEvaluationError`, `States.ParameterPathFailure`, `States.ResultPathMatchFailure`, `States.IntrinsicFailure` | Cannot occur. The checker proves every expression total. |
| `States.Runtime` | Cannot occur in an admitted program. A damaged record is `Diverged`. |
| Names that a service or `Fail` defines | Error codes that the contract declares |

### Context object and reserved variables

| ASL | Flow |
| --- | --- |
| `$states.input` | `in` and the slots |
| `$states.result` | `res` |
| `$states.errorOutput`, with `Error` and `Cause` | `err.code` and `err.cause` |
| `Execution.Id`, `Execution.Name` | `ctx.run.id` |
| `Execution.Input` | `in` of the root graph, passed on as an argument where it is needed |
| `Execution.StartTime`, `State.EnteredTime`, `Execution.RedriveTime` | `observe kind=time` at the point that needs it |
| `Execution.RoleArn` | Excluded. Authority is not data. |
| `Execution.RedriveCount` | `ctx.run.redrives` |
| `State.Name` | `ctx.step.name` |
| `State.RetryCount` | `ctx.step.retry_count` |
| `StateMachine.Id`, `StateMachine.Name` | `ctx.flow.deployment`, `ctx.flow.name` |
| `Task.Token` | `ctx.task.token` |
| `Map.Item.Index`, `Map.Item.Value` | `index`, `item` |
| `Map.Item.Key` | `item.key`, after `entries` |
| `Map.Item.Source` | A field of the item type that the reader's contract declares |
| Variables | Slots |

### Intrinsic functions

| ASL intrinsic | Flow |
| --- | --- |
| `States.Format` | `format` |
| `States.StringToJson` | `parse_json`, into a declared type |
| `States.JsonToString` | `to_json` |
| `States.Array` | A list expression |
| `States.ArrayPartition` | `partition` |
| `States.ArrayContains` | `contains` |
| `States.ArrayRange` | `range`. Its end is not included, so add one step. |
| `States.ArrayGetItem` | `get`, or `xs[i]` with a proof |
| `States.ArrayLength` | `len` |
| `States.ArrayUnique` | `unique` |
| `States.Base64Encode`, `States.Base64Decode` | `encode64(utf8(s))`, `decode64` and then `text` |
| `States.Hash` | `hash` |
| `States.JsonMerge` | `merge`. Like the intrinsic, it is shallow. |
| `States.MathRandom` | `observe kind=random` and `%`, or `mix` from a seed |
| `States.MathAdd` | `+` |
| `States.StringSplit` | `split` |
| `States.UUID` | `observe kind=uuid` |

### Service features

| Step Functions feature | Flow |
| --- | --- |
| Execution name as idempotency key | The run's name. See [Runs](#runs). |
| Execution history and replay after failure | [Durability](#durability) |
| Redrive | [Redrive](#redrive) |
| Stop an execution | [Cancellation](#cancellation) |
| Nested executions | [`call`](#call) |
| Versions and aliases | [Deployments](#program-identity) |
| Schedules and event rules that start executions | [Triggers](#triggers) |
| Direct service integrations | Actions that the contract declares. This specification names no service. |
| `ValidateStateMachineDefinition` | [Admission](#admission) |
| Variables and JSONata | Slots and [Flow expressions](#expressions) |

### Exclusions

| Left out | Reason | Use instead |
| --- | --- | --- |
| A `Next` that goes back to an earlier state | Nothing bounds the number of rounds | `loop`, `map`, `reduce` or a retry |
| A `Catch` that leads straight to any state | The state would see slots that may not exist | A `pass` state that supplies them |
| Express workflows and the `EXPRESS` child type | They may run a step more than once without a record, which breaks the effect rules | `mode=lane` for short work |
| Unlimited concurrency | It has no budget | `conc` with a number |
| Running without a timeout | It has no end | `to` is required everywhere |
| JSONPath, `QueryLanguage` and dynamic paths | A second language, without static types | Flow expressions |
| Dynamic `Resource` | The called service would not be known before the run | One state for each service, behind a `choice` |
| Catching a run's own timeout, or a fault of the engine | The state after the fault is not known | A shorter `to` on the state |
| More than 1,000,000 items in one `map` | The limit of this edition. AWS accepts more from an object store. | A `map` over objects whose units each `map` over rows |
| `TestState` and mocked integrations | A tool and not a language feature. Nothing executes without [admission](#strictness). | |

## Appendix B: JSONata parity

These tables list every function of [JSONata](https://docs.jsonata.org/overview.html) and every function that Step Functions adds to it.

### Functions

| JSONata | Flow |
| --- | --- |
| `$string(x)` | `decimal`, `float_text` or `to_json`. Indented output is excluded, because it has no meaning for a program. |
| `$length` | `text_len` |
| `$substring(s,start,length)` | `substring(s,start,start+length)`. For a start counted from the end, subtract from `text_len(s)`. |
| `$substringBefore`, `$substringAfter` | `before`, `after` |
| `$uppercase`, `$lowercase` | `upper`, `lower` |
| `$trim` | `trim(squeeze(s))` |
| `$pad` | `pad_right`, and `pad_left` for a negative width |
| `$contains` | `includes`. For a pattern, `len(find_all(s,P,1))>0`. |
| `$split` | `split_text`, `split_matches`. For a limit, `slice` the result. |
| `$join` | `join` |
| `$match` | `find_all`. Capture groups are excluded. |
| `$replace` | `replace`, `replace_matches`. `$1` in a replacement is excluded with the groups. |
| `$eval` | **Excluded.** It runs text as code, so nothing could be proved about it. Use `parse_json` for data. |
| `$parse` | `parse_json` |
| `$base64encode`, `$base64decode` | `encode64`, `decode64` |
| `$encodeUrlComponent`, `$encodeUrl` | `uri_component`, `uri_text` |
| `$decodeUrlComponent`, `$decodeUrl` | `uri_decode`. It decodes every escape, also for `$decodeUrl`. |
| `$number` | `parse_int`, `parse_float`, `to_float` |
| `$abs`, `$floor`, `$ceil` | `abs`, `floor`, `ceil` |
| `$round` | `round`, `round_to`. Both round halves to even, as JSONata does. |
| `$power` | `pow` for integers. Fractional powers are excluded, because libraries do not agree on their last bits. |
| `$sqrt` | `sqrt` |
| `$random` | `observe kind=random`. For a seed, `mix`. |
| `$formatNumber` | `fixed`, `decimal`, `pad_left`. Picture strings are excluded. |
| `$formatBase` | `radix` |
| `$formatInteger`, `$parseInteger` | `decimal` and `parse_int`. Words, Roman numerals and picture strings are excluded, because they depend on a locale. |
| `$sum`, `$max`, `$min`, `$average` | `sum`, `max_of`, `min_of`, `average` |
| `$boolean` | Excluded. There is no truthiness. Write the comparison. |
| `$not` | `!` |
| `$exists` | `is_some`, `has` |
| `$count` | `len` |
| `$append` | `extend`, `append` |
| `$sort` | `sort`, `sort_by`, `sort_desc_by` |
| `$reverse` | `reverse` |
| `$shuffle` | `enumerate(xs).sort_by(e,mix(seed,e.index)).map(e,e.item)`, with a recorded seed |
| `$distinct` | `unique`, `distinct_by` |
| `$zip` | `zip`. For more lists, zip again. |
| `$keys`, `$lookup` | `keys`, `get`. For a record, apply `to_dict` first. |
| `$spread` | `entries` |
| `$merge` | `merge`. For a list, `foldl(ds,ds[0],acc,d,merge(acc,d))`. |
| `$sift` | `from_entries(entries(d).filter(e,p))` |
| `$each` | `entries(d).map(e,f)` |
| `$error` | `fail` |
| `$assert` | `check` for a proof, or a `choice` that leads to `fail` |
| `$type` | `kind` |
| `$now`, `$millis` | `observe kind=time`. Times are whole seconds. |
| `$fromMillis` | `from_epoch`, `instant_text`, `date_parts`. Picture strings are excluded. Build other formats with `format` and `pad_left`. |
| `$toMillis` | `parse_instant`, `epoch_seconds`, `from_parts` |
| `$map`, `$filter`, `$reduce` | `.map`, `.filter`, `foldl`. For the index, use `enumerate`. |
| `$single` | `only(xs.filter(x,p))` |
| `$partition`, `$range`, `$hash`, `$uuid` | `partition`, `range`, `hash`, `observe kind=uuid` |

### Operators

| JSONata | Flow |
| --- | --- |
| `a.b` | `a.b` |
| `xs.b` over a list | `xs.map(x,x.b)` |
| `xs[p]`, `xs[0]`, `xs[-1]` | `xs.filter(x,p)`, `first(xs)`, `last(xs)` |
| `xs^(k)`, `xs^(>k)` | `xs.sort_by(x,k)`, `xs.sort_desc_by(x,k)` |
| `xs{k: v}` | `xs.group_by(x,k)` |
| `*` | `values(d)`. On a record, name the fields. |
| `**`, `%` | Excluded. The type gives the path, and a name binds the parent. |
| `#$i`, `@$x` | `enumerate`, and the names that macros bind |
| `[1..5]` | `range(1,6,1)` |
| `&` | `concat` |
| `+ - * / %` | The same. Integer `/` is Euclidean, and floats have their own kind. |
| `= != < <= > >=` | `== != < <= > >=` |
| `and`, `or` | `&&`, `\|\|` |
| `x in xs` | `contains(xs,x)` |
| `p ? a : b`, `a ?: b`, `a ?? b` | `p?a:b`, `or_default` |
| `$x := e; ...` | `let(x,e,...)`, or a slot |
| `~> \| path \| update \|` | `xs.map(x,merge(x,{...}))` |
| `~>` | Nested calls, or macros one after another |
| `function($x){...}`, partial application, recursion | Excluded. A function value could hide an unbounded computation. Use macros, folds and graphs. |
| `/regex/` | A [pattern](#patterns) in a text literal |
| A missing value that disappears, and a list of one that becomes its item | Excluded. They change a result's type without notice. |

## Appendix C: Diagnostic codes

| Code | Phase | Meaning |
| --- | ---: | --- |
| `E_PROFILE` | 0 | The edition or the checker identity is not accepted |
| `E_SIZE` | 0 | A source limit is exceeded |
| `E_UTF8` | 0 | The bytes are not valid UTF-8 |
| `E_SYNTAX` | 1 | The text does not match the grammar |
| `E_ORDER` | 1 | Sorted entries are out of order |
| `E_DUPLICATE` | 1 | A name, field or entry appears twice |
| `E_TARGET` | 2 | A reference to a state or graph that does not exist |
| `E_CYCLE` | 2 | A cycle of states, graphs, types or called workflows |
| `E_OWNER` | 2 | A graph has more than one user |
| `E_ORPHAN` | 2 | A state or graph cannot be reached |
| `E_HANDLER` | 2 | No final `err on=[*]`, or a handler leads to a kind that cannot receive it, or a normal edge leads to a state that reads `err` |
| `E_UNKNOWN` | 3 | An unknown type, constant, field or function |
| `E_SCOPE` | 3 | A name is read where it is not in scope |
| `E_SHADOW` | 3 | A bound name repeats a live one |
| `E_TYPE` | 3 | A value or type of the wrong kind, an open type where a closed one is needed, or a type that cannot be determined |
| `E_BOTTOM` | 3 | A type has no values |
| `E_WIDEN` | 3 | The source asks for more than the host's type allows |
| `E_PATTERN` | 3 | A pattern is malformed, too large or matches the empty text where it must not |
| `E_DEFAULT` | 3 | A default is missing or ambiguous after meet |
| `E_CASE` | 3 | The arms of a `case` do not cover its subject exactly |
| `E_USES` | 3 | `uses` differs from what the state reads |
| `E_SETS` | 3 | `sets` differs from what the state writes, or a slot is written twice |
| `E_JOIN` | 3 | Paths that meet carry different slots or kinds |
| `E_GRANT` | 4 | No single grant covers the operation, or a grant has no use |
| `E_TRIGGER` | 4 | The contract does not carry the same trigger |
| `E_SECRET` | 4 | A program uses a type that is not public |
| `E_HEADER` | 4 | A forbidden HTTP header |
| `E_TOKEN` | 4 | The ticket is missing, misplaced or not allowed in this mode |
| `E_IDEM` | 4 | A mutation could be repeated without deduplication, or `idem` is wrong |
| `E_REPEAT` | 4 | A composite state repeats mutations without permission |
| `E_ERRORS` | 4 | An error list names an unknown code or a hard fault, overlaps, or has an entry that can never match |
| `E_OVERFLOW` | 5 | A number may not fit |
| `E_DIV_ZERO` | 5 | A divisor may be zero |
| `E_INDEX` | 5 | An index may be out of range |
| `E_RANGE` | 5 | A value may be outside its type or an operand outside its range |
| `E_DEAD` | 5 | A route can never be taken |
| `E_LIMIT` | 5 | A value, list or window may exceed its bound |
| `E_TIMEOUT` | 5 | A time limit may exceed its ceiling, or `hb` may not be shorter than `to` |
| `E_WORK` | 5 | The worst case exceeds the budget |
| `E_UNPROVED` | 5 | The checker could not decide within its rules and limits |
| `E_EVIDENCE` | 6 | The evidence does not match the program, the contract or the check |
| `E_INPUT` | 7 | The input is not in its effective type |
| `E_REVOKED` | 7 | A grant is no longer in force |
| `E_CAPACITY` | 7 | The runtime cannot reserve what the run needs |
| `E_REDRIVE` | 7 | The run may not be redriven |

## Appendix D: Worked programs

### A refund with approval

A shop asks for a refund. Small refunds go through. Larger ones wait up to a day for a support lead, and silence counts as a no. The payment service is called with retries and deduplication. Afterwards the ledger workflow is started and the customer is told, both at once.

```vl
wf v=1 edition=1.6 name=refund to=172800s max_bytes=65536 root=main
trigger kind=event type="shop.refund_requested"
type cents=int&>=0&<=1000000
type line={cents:cents,sku:str&len<=32}
type nothing=unit
type order_id=str&=~"[A-Z0-9]{1,40}"
type outcome="declined"|"refunded"
type posting={cents:total,order:order_id}
type refund={lines:list(line)&len>=1&len<=100,order:order_id}
type total=int&>=0&<=100000000
// The root graph. Each state does one thing.
graph main input=refund result=outcome start=add
node add kind=pass uses=[in.lines] sets=[amount:(total)]
  pass set=[amount=sum(in.lines.map(l,l.cents))] next=route
node route kind=choice uses=[amount] sets=[]
  when cond=(v.amount<=5000) set=[] next=small
  else set=[] next=approve
node small kind=pass uses=[] sets=[approved:(bool)]
  pass set=[approved=true] next=gate
node approve kind=ask uses=[amount,in.order] sets=[approved:(bool)]
  ask role=support_lead caps=[approve] to=86400s value={cents=v.amount,order=in.order}
  ok set=[approved=res.approved] next=gate
  err on=[Timeout] class=expired next=expire
  err on=[*] class=approval next=stop
node expire kind=pass uses=[] sets=[approved:(bool)]
  pass set=[approved=false] next=gate
node gate kind=choice uses=[approved] sets=[]
  when cond=(v.approved) set=[] next=pay
  else set=[] succeed="declined"
node pay kind=http uses=[amount,in.order] sets=[]
  http m=POST target=payments path="/refunds" caps=[refund] secret=payments_key to=20s hb=none idem=logical hdr={} qry={} body={cents=v.amount,order=in.order}
  retry on=[502..504,Socket,Timeout] max=3 int=2s bo=1.5 cap=10s jit=full
  ratelimit on=[429] wait=5s max_waits=3
  ok set=[] next=tell
  err on=[*] class=payments next=lost
node tell kind=parallel uses=[amount,in.order] sets=[]
  branch id=ledger graph=post arg={cents=v.amount,order=in.order}
  branch id=mail graph=notify arg=in.order
  ok set=[] succeed="refunded"
  err on=[*] class=followup next=noted
// The money has moved. A failed mail does not change that.
node noted kind=succeed uses=[] sets=[]
  succeed out="refunded"
node stop kind=fail uses=[] sets=[]
  fail err=err.code cause=err.cause
node lost kind=report_fail uses=[in.order] sets=[]
  report target=oncall caps=[page] to=10s value={code=err.code,order=in.order}
graph post input=posting result=nothing start=begin
node begin kind=call uses=[in] sets=[]
  call mode=start flow=ledger caps=[run] to=10s args=in
  retry none
  ok set=[] succeed=unit
  err on=[*] class=ledger next=stop
node stop kind=fail uses=[] sets=[]
  fail err=err.code cause=err.cause
graph notify input=order_id result=nothing start=send
node send kind=task uses=[in] sets=[]
  invoke mode=req act=send_mail caps=[mail] to=10s hb=none idem=none token=none args={order=in}
  retry none
  ok set=[] succeed=unit
  err on=[*] class=mail next=stop
node stop kind=fail uses=[] sets=[]
  fail err=err.code cause=err.cause
```

What the checker proves and why it holds:

| Obligation | Reason |
| --- | --- |
| The sum in `add` does not overflow and is a `total` | At most 100 lines of at most 1,000,000 cents |
| Both routes of `route` can be taken | `amount` may be 0 and may be 100,000,000 |
| `gate` receives `approved` on every path | `small`, `approve` and `expire` each write it, and `amount` exists on all three |
| `pay` may be retried | `idem=logical`, and the contract guarantees deduplication for `payments` |
| `send` is not retried | The mail service does not deduplicate. A retrier here would be `E_IDEM`. |
| Every path ends | No cycles, and every wait has a deadline |

`stop` and `lost` are separate because `approved` exists on the way to one and not to the other. If the machine stops after the payment was sent and before its answer was recorded, the runtime asks the adapter about the operation's key. It does not send the payment again without an answer.

### A nightly import

Each night a schedule starts a run over a CSV export. Rows are checked in batches of 50, each batch in a run of its own. Up to one percent of the rows may be lost to failed batches. The totals for each region are then posted to a ledger one after another, because each posting needs the balance that the one before it returned.

```vl
wf v=1 edition=1.6 name=nightly to=14400s max_bytes=67108864 root=main
trigger kind=schedule cron="30 2 * * *"
type amount=int&>=-1000000&<=1000000
type balance=int&>=-1000000000000&<=1000000000000
type batch={input:unit,items:list(row)&len>=1&len<=50}
type entry={region:region,sum:grand}
type grand=int&>=-100000000000&<=100000000000
type job={day:str&=~"\\d{4}-\\d{2}-\\d{2}"}
type part=int&>=-50000000&<=50000000
type posting={balance:balance,entry:entry}
type region="apac"|"emea"|"us"
type report={balance:balance,failed:int&>=0&<=100000}
type row={amount:amount,region:region}
type sums={apac:part,emea:part,us:part}
const regions=["apac","emea","us"]
graph main input=job result=report start=import
node import kind=map uses=[in.day] sets=[failed,parts]
  map mode=child_run label=rows max_items=100000 conc=500 tol_cnt=100000 tol_pct=1
  source id=exports caps=[read] to=60s args={key=concat("exports/",in.day,".csv")}
  decode from=object format=csv header=first delim=comma type=row
  selector value=item
  batcher max_items=50 max_bytes=65536 input=unit
  processor graph=tally
  sink collect
  ok set=[failed=res.count(r,!is_ok(r)),parts=res.flat_map(r,case(r,error(e):[],ok(s):[s]))] next=total
  err on=[*] class=import next=stop
node total kind=pass uses=[parts] sets=[entries:(list(entry)&len==3)]
  pass set=[entries=c.regions.map(g,{region=g,sum=clamp(sum(v.parts.map(p,case(g,"apac":p.apac,"emea":p.emea,"us":p.us))),-100000000000,100000000000)})] next=post
node post kind=reduce uses=[entries,failed] sets=[]
  reduce label=ledger max_items=3 init=0
  items value=v.entries
  selector value={balance=carry,entry=item}
  processor graph=book
  ok set=[] succeed={balance=res,failed=v.failed}
  err on=[*] class=ledger next=halt
node stop kind=fail uses=[] sets=[]
  fail err=err.code cause=err.cause
node halt kind=fail uses=[] sets=[]
  fail err=err.code cause=err.cause
graph tally input=batch result=sums start=add
node add kind=succeed uses=[in.items] sets=[]
  succeed out=let(by,c.regions.map(g,sum(in.items.filter(r,r.region==g).map(r,r.amount))),{apac=by[0],emea=by[1],us=by[2]})
graph book input=posting result=balance start=write
node write kind=task uses=[in] sets=[]
  invoke mode=req act=post_entry caps=[post] to=30s hb=none idem=logical token=none args=in
  retry on=[Socket,Timeout] max=5 int=1s bo=2 cap=30s jit=full
  ok set=[] succeed=res.balance
  err on=[*] class=ledger next=stop
node stop kind=fail uses=[] sets=[]
  fail err=err.code cause=err.cause
```

| Obligation | Reason |
| --- | --- |
| The object key is in the reader's path type | `in.day` matches `\d{4}-\d{2}-\d{2}`, so the key cannot contain `..` or an extra `/` |
| A regional sum in `tally` is a `part` | At most 50 rows of at most 1,000,000 either way |
| `by[0]`, `by[1]` and `by[2]` are in range | `map` keeps the length, and `c.regions` has three items |
| The sum in `total` does not overflow | At most 100,000 units of at most 50,000,000, which is 5 × 10¹² |
| The collected results fit `max_bytes` | At most 100,000 results of at most 466 logical bytes, a `problem` being the largest |
| `entries` has three items and each `sum` is a `grand` | `map` keeps the length, and `clamp` bounds the value |
| The `case` over `g` is complete | `region` has three literals and there are three arms |
| The import is bounded | At most 100,000 units, 500 at once, whatever the export holds |

An invalid row fails the read with `ReaderFail`, because it means the export is not what was agreed. A batch whose run fails adds its rows to the failure count. The `clamp` in `total` is the author's decision to make. Without it, `grand` would need a wider bound, and the checker would say so.

## Appendix E: Complete grammar

Every production of this specification, in one place. `SourceFile` is the start symbol for a program after [comment lines](#comments) are removed, and `pattern` for the content of a [pattern](#patterns).

```ebnf
newline      = "\n" .
unicode_char = /* any Unicode scalar value except U+0000…U+001F and U+007F */ .
lower        = "a" … "z" .
upper        = "A" … "Z" .
digit        = "0" … "9" .
nonzero      = "1" … "9" .

name           = lower { lower | digit | "_" } .
unsigned       = "0" | nonzero { digit } .
positive       = nonzero { digit } .
signed         = "0" | [ "-" ] positive .
decimal        = unsigned "." digit { digit } .
signed_decimal = [ "-" ] decimal .
seconds        = positive "s" .
factor         = positive [ "." digit [ digit ] ] .
text           = `"` { text_char | escape } `"` .
text_char      = /* any unicode_char except U+0022 and U+005C */ .
escape         = `\` ( `\` | `"` | "n" | "r" | "t" ) .
error_code     = upper { upper | lower | digit | "_" } | status [ ".." status ] .
status         = ( "1" | "2" | "3" | "4" | "5" ) digit digit .

SourceFile = Header [ Trigger ] { TypeDecl } { ConstDecl } Graph { Graph } .
Header     = "wf v=1 edition=1.6 name=" name " to=" seconds
             " max_bytes=" positive " root=" name newline .
Graph      = "graph " name " input=" name " result=" name " start=" name newline
             State { State } .
State      = "node " name " kind=" ( Pass | Choice | Wait | Succeed | Fail | Task | Http
           | Parallel | Map | Reduce | Loop | Call | Ask | Event | Observe | ReportFail ) .
Uses       = " uses=" Contracts " sets=" Contracts newline .
Contracts  = "[" [ Contract { "," Contract } ] "]" .
Contract   = name { "." name } [ ":(" Type ")" ] .

Route   = " set=[" [ Binding { "," Binding } ] "]" Exit .
Binding = name "=" Expr .
Exit    = " next=" name | " succeed=" Expr | " fail=" Expr " cause=" Expr .

Trigger = "trigger kind=manual" newline
        | "trigger kind=schedule cron=" text newline
        | "trigger kind=event type=" text newline
        | "trigger kind=webhook" newline .

TypeDecl    = "type " name "=" Type newline .
Type        = Alternative { "|" Alternative } .
Alternative = [ "*" ] Meet .
Meet        = TypeTerm { "&" TypeTerm } .
TypeTerm    = "_|_" | "_" | Kind | LiteralType | Bound | LengthBound | TextPattern
            | RecordType | ListType | DictType | TupleType | OptionType | ResultType
            | VariantType | name | "(" Type ")" .
Kind        = "bool" | "int" | "float" | "str" | "bytes" | "instant" | "null" | "unit" .
LiteralType = signed_decimal | signed | text | "true" | "false" .
Bound       = RelOp ( signed_decimal | signed | text | "." name ) .
LengthBound = "len" RelOp unsigned .
TextPattern = ( "=~" | "!~" ) text .
RecordType  = "{" [ "..." | FieldType { "," FieldType } [ ",..." ] ] "}" .
FieldType   = name [ "?" ] [ "@" text ] ":" Type .
ListType    = "list(" Type ")" .
DictType    = "dict(" Type "," Type ")" .
TupleType   = "tuple(" Type { "," Type } ")" .
OptionType  = "option(" Type ")" .
ResultType  = "result(" Type "," Type ")" .
VariantType = "variant(" name ":" Type { "," name ":" Type } ")" .
RelOp       = "==" | "!=" | "<=" | ">=" | "<" | ">" .

pattern     = branch { "|" branch } .
branch      = { piece } .
piece       = unit_match [ "*" | "+" | "?" | "{" unsigned [ "," [ unsigned ] ] "}" ] .
unit_match  = "." | class | "(" pattern ")" | pattern_esc | pattern_char .
class       = "[" [ "^" ] class_item { class_item } "]" .
class_item  = class_char [ "-" class_char ] | pattern_esc .
pattern_esc = `\` ( "d" | "w" | "s" | `\` | "." | "*" | "+" | "?" | "(" | ")" | "[" | "]"
            | "{" | "}" | "|" | "^" | "-" ) .
pattern_char = /* any unicode_char except . * + ? ( ) [ ] { } | \ */ .
class_char   = /* any unicode_char except ] \ ^ - */ .

ConstDecl = "const " name "=" Expr newline .

Expr        = OrExpr [ "?" Expr ":" Expr ] .
OrExpr      = AndExpr { "||" AndExpr } .
AndExpr     = CompareExpr { "&&" CompareExpr } .
CompareExpr = SumExpr [ RelOp SumExpr ] .
SumExpr     = ProductExpr { ( "+" | "-" ) ProductExpr } .
ProductExpr = UnaryExpr { ( "*" | "/" | "%" ) UnaryExpr } .
UnaryExpr   = ( "!" | "-" ) UnaryExpr | PostfixExpr .
PostfixExpr = Primary { Selector | Index | Macro } .
Selector    = "." name .
Index       = "[" Expr "]" .
Macro       = "." macro_name "(" name "," Expr ")" .
macro_name  = "all" | "count" | "distinct_by" | "exists" | "exists_one" | "filter" | "flat_map"
            | "group_by" | "map" | "max_by" | "min_by" | "sort_by" | "sort_desc_by" .
Primary     = Literal | Let | Fold | Case | Invocation | TypeArg | RecordExpr | ListExpr
            | "(" Expr ")" | name .
Literal     = decimal | unsigned | text | "true" | "false" | "null" | "unit" .
Let         = "let(" name "," Expr "," Expr ")" .
Fold        = ( "fold(" | "foldl(" ) Expr "," Expr "," name "," name "," Expr ")" .
Case        = "case(" Expr "," Arm { "," Arm } ")" .
Arm         = CasePattern ":" Expr .
CasePattern = text | name [ "(" name ")" ] .
Invocation       = name "(" [ Expr { "," Expr } ] ")" .
TypeArg     = "type." name .
RecordExpr  = "{" [ Binding { "," Binding } ] "}" .
ListExpr    = "[" [ Expr { "," Expr } ] "]" .

Names    = "[" [ name { "," name } ] "]" .
Quantity = positive | "(" Expr ")" .
Count    = unsigned | "(" Expr ")" .
Duration = seconds | "(" Expr ")s" .

Errors = "[*]" | "[" error_code { "," error_code } "]" .

Retry     = ( "  retry none" newline | Retrier { Retrier } ) [ RateLimit ] .
Retrier   = "  retry on=" Errors " max=" positive " int=" seconds " bo=" factor
            " cap=" seconds " jit=" ( "none" | "full" ) newline .
RateLimit = "  ratelimit on=" Errors " wait=" seconds " max_waits=" positive newline .
Repeat    = Retrier { Retrier } .

Outcomes = "  ok" Route newline Handler { Handler } .
Handler  = "  err on=" Errors " class=" name " next=" name newline .

Pass = "pass" Uses "  pass" Route newline .

Choice = "choice" Uses When { When } "  else" Route newline .
When   = "  when cond=(" Expr ")" Route newline .

Wait = "wait" Uses "  wait " ( "dur=" Expr | "until=" Expr ) " next=" name newline .

Succeed = "succeed" Uses "  succeed out=" Expr newline .

Fail = "fail" Uses "  fail err=" Expr " cause=" Expr newline .

Task = "task" Uses "  invoke mode=" ( "req" | "sync" | "token" | "worker" ) " act=" name
       " caps=" Names " to=" Duration " hb=" ( "none" | Duration )
       " idem=" ( "none" | "logical" ) " token=" ( "none" | "ctx.task.token" )
       " args=" Expr newline Retry Outcomes .

Http = "http" Uses "  http m=" ( "GET" | "HEAD" | "OPTIONS" | "PUT" | "POST" | "PATCH" | "DELETE" )
       " target=" name " path=" Expr " caps=" Names " secret=" name " to=" Duration
       " hb=none idem=" ( "none" | "logical" ) " hdr=" Expr " qry=" Expr " body=" Expr
       newline Retry Outcomes .

Parallel = "parallel" Uses Branch Branch { Branch } [ "  join record" newline ] [ Repeat ] Outcomes .
Branch   = "  branch id=" name " graph=" name " arg=" Expr newline .

Map       = "map" Uses "  map mode=" ( "lane" | "child_run" ) " label=" name " max_items=" positive
            " conc=" Quantity " tol_cnt=" Count " tol_pct=" Count newline
            Source Selection Batcher Processor Sink [ Repeat ] Outcomes .
Source    = "  items value=" Expr newline | Reader [ Decode ] .
Reader    = "  source id=" name " caps=" Names " to=" Duration " args=" Expr newline .
Decode    = "  decode from=" ( "object" | "listing" | "athena" | "inventory" ) " format=" Format
            " type=" name newline .
Format    = "json pointer=" text | "jsonl" | "parquet"
          | "csv header=" ( "first" | "[" text { "," text } "]" )
            " delim=" ( "comma" | "pipe" | "semicolon" | "space" | "tab" ) .
Selection = "  selector value=" Expr newline .
Batcher   = "  batcher none" newline
          | "  batcher max_items=" Quantity " max_bytes=" Quantity " input=" Expr newline .
Processor = "  processor graph=" name newline .
Sink      = "  sink collect" newline
          | "  sink id=" name " caps=" Names " to=" Duration " args=" Expr newline [ Encode ] .
Encode    = "  encode format=" ( "json" | "jsonl" ) " shape=" ( "full" | "compact" | "flat" ) newline .

Reduce = "reduce" Uses "  reduce label=" name " max_items=" positive " init=" Expr newline
         Source Selection Processor [ Repeat ] Outcomes .

Loop = "loop" Uses "  loop max=" positive " init=" Expr " graph=" name " until=(" Expr
       ") exhausted=" ( "fail" | "return" ) newline [ Repeat ] Outcomes .

Call = "call" Uses "  call mode=" ( "wait" | "start" ) " flow=" name " caps=" Names
       " to=" Duration " args=" Expr newline Retry Outcomes .

Ask = "ask" Uses "  ask role=" name " caps=" Names " to=" Duration " value=" Expr newline Outcomes .

Event = "event" Uses "  event name=" name " caps=" Names " to=" Duration " key=" Expr newline Outcomes .

Observe = "observe" Uses "  observe kind=" ( "time" | "uuid" | "random" ) newline Outcomes .

ReportFail = "report_fail" Uses "  report target=" name " caps=" Names " to=" Duration
             " value=" Expr newline .
```

## Appendix F: Canonical encoding

`W` is the canonical encoding of a value. It defines [cost](#cost), [operation keys](#operation-identity) and [`mix`](#numbers). Each value has one encoding. It begins with a one-byte tag. Numbers are big-endian. Lengths and counts are unsigned 32-bit integers.

| Tag, in hexadecimal | Value | Following bytes |
| --- | --- | --- |
| `00`, `01`, `02`, `03` | `null`, `false`, `true`, `unit` | None |
| `04` | `int` | Eight bytes, two's complement |
| `05` | `float` | Eight bytes, binary64 |
| `06` | `instant` | Eight bytes, seconds since 1970-01-01T00:00:00Z |
| `07` | `str` | Byte length, then UTF-8 |
| `08` | `bytes` | Byte length, then the bytes |
| `09` | `list` | Count, then each item |
| `0a` | tuple | Count, then each member |
| `0b` | record | Count, then each field name as a `str` and its value, in ASCII order of names |
| `0c` | `variant` | The alternative's name as a `str`, then the payload |
| `0d` | `none()` | None |
| `0e`, `0f`, `10` | `some`, `ok`, `error` | The payload |
| `11` | An administrative number, never part of a program's data | Eight bytes, unsigned |
| `12` | `dict` | Count, then each key and its value, in order of keys |

For example, `[1]` is `09 00 00 00 01 04 00 00 00 00 00 00 00 01`, which is 14 bytes. A decoder accepts exactly this form and refuses trailing bytes, other orders and duplicate keys.
