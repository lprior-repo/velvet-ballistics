//! Syntax tree of a Flow program, one node for each production of Appendix E.
//! Every phase reads this tree. Positions refer to the file as written.

/// Line and column in bytes, counted from one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Span {
    pub line: u32,
    pub column: u32,
}

/// A name, type name (without `#`), capability or similar token with its place.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Name {
    pub text: String,
    pub span: Span,
}

/// `SourceFile`. Comments are kept only for the formatter.
#[derive(Clone, Debug, PartialEq)]
pub struct Program {
    pub header: Header,
    pub trigger: Trigger,
    pub types: Vec<TypeDecl>,
    pub consts: Vec<ConstDecl>,
    pub graphs: Vec<Graph>,
    pub comments: Vec<Comment>,
}

/// Text after `//`, and the number of the source line it stands on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Comment {
    pub line: u32,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Header {
    pub name: Name,
    pub runtime: Runtime,
    pub to_seconds: u64,
    pub max_bytes: u64,
    pub root: Name,
    pub span: Span,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Runtime {
    Dag,
    Workflow,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Trigger {
    pub kind: TriggerKind,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TriggerKind {
    Manual,
    Schedule(String),
    Event(String),
    Webhook,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TypeDecl {
    pub name: Name,
    pub ty: Type,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ConstDecl {
    pub name: Name,
    pub value: Expr,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Graph {
    pub name: Name,
    pub input: Name,
    pub result: Name,
    pub start: Name,
    pub requires: Vec<Assertion>,
    pub ensures: Vec<Assertion>,
    pub states: Vec<State>,
    pub span: Span,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Claim {
    Requires,
    Ensures,
    Assert,
    Never,
    Expect,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Assertion {
    pub claim: Claim,
    pub cond: Expr,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub struct State {
    pub name: Name,
    pub uses: Vec<Contract>,
    pub sets: Vec<Contract>,
    /// `assert` and `never` lines in source order.
    pub asserts: Vec<Assertion>,
    pub kind: StateKind,
    pub span: Span,
}

/// One entry of `uses` or `sets`: a dotted path and an optional annotation.
#[derive(Clone, Debug, PartialEq)]
pub struct Contract {
    pub path: Vec<Name>,
    pub ty: Option<Type>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Route {
    pub set: Vec<Binding>,
    pub exit: Exit,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Binding {
    pub name: Name,
    pub value: Expr,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Exit {
    Next(Name),
    Succeed(Expr),
    Fail { err: Expr, cause: Expr },
}

#[derive(Clone, Debug, PartialEq)]
pub struct When {
    pub cond: Expr,
    pub route: Route,
}

/// A span token, kept in milliseconds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Millis(pub u64);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TimeUnit {
    Seconds,
    Millis,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Duration {
    Literal(Millis),
    Computed(Expr, TimeUnit),
}

/// `Quantity` or `Count`.
#[derive(Clone, Debug, PartialEq)]
pub enum Quantity {
    Literal(u64),
    Computed(Expr),
}

/// An error list. `All` is `[*]`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Errors {
    All,
    Listed(Vec<ErrorCode>),
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ErrorCode {
    Named(Name),
    Status(u16, Span),
    StatusRange(u16, u16, Span),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Retrier {
    pub on: Errors,
    pub max: u64,
    pub interval: Millis,
    /// Backoff factor in hundredths, so `1.5` is 150.
    pub backoff_hundredths: u64,
    pub cap: Millis,
    pub full_jitter: bool,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RateLimit {
    pub on: Errors,
    pub wait: Millis,
    pub max_waits: u64,
    pub full_jitter: bool,
    pub span: Span,
}

/// `Retry`. Empty retriers are `retry none`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Retry {
    pub retriers: Vec<Retrier>,
    pub rate_limit: Option<RateLimit>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Handler {
    pub on: Errors,
    pub class: Name,
    pub next: Name,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Outcomes {
    pub ok: Route,
    pub handlers: Vec<Handler>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum StateKind {
    Pass(Route),
    Choice {
        whens: Vec<When>,
        otherwise: Route,
    },
    WaitFor {
        dur: Expr,
        next: Name,
    },
    WaitUntil {
        until: Expr,
        next: Name,
    },
    Succeed(Expr),
    Fail {
        err: Expr,
        cause: Expr,
    },
    Task(Box<Task>),
    Http(Box<Http>),
    Parallel(Box<Parallel>),
    Map(Box<Map>),
    Reduce(Box<Reduce>),
    Loop(Box<Loop>),
    Call(Box<Call>),
    Ask(Box<Ask>),
    Event(Box<Event>),
    Observe {
        kind: ObserveKind,
        outcomes: Outcomes,
    },
    ReportFail {
        target: Name,
        caps: Vec<Name>,
        to: Duration,
        value: Expr,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TaskMode {
    Req,
    Sync,
    Token,
    Worker,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Task {
    pub mode: TaskMode,
    pub act: Name,
    pub caps: Vec<Name>,
    pub to: Duration,
    pub hb: Option<Duration>,
    pub idem_logical: bool,
    pub token: bool,
    pub args: Expr,
    pub retry: Retry,
    pub expects: Vec<Assertion>,
    pub outcomes: Outcomes,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Method {
    Get,
    Head,
    Options,
    Put,
    Post,
    Patch,
    Delete,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Http {
    pub method: Method,
    pub target: Name,
    pub path: Expr,
    pub caps: Vec<Name>,
    pub secret: Name,
    pub to: Duration,
    pub idem_logical: bool,
    pub headers: Expr,
    pub query: Expr,
    pub body: Expr,
    pub retry: Retry,
    pub expects: Vec<Assertion>,
    pub outcomes: Outcomes,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Join {
    List,
    Record,
    First,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Branch {
    pub id: Name,
    pub graph: Name,
    pub arg: Expr,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Parallel {
    pub branches: Vec<Branch>,
    pub join: Join,
    pub settle: bool,
    pub repeat: Vec<Retrier>,
    pub outcomes: Outcomes,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Source {
    Items(Expr),
    Reader {
        id: Name,
        caps: Vec<Name>,
        to: Duration,
        args: Box<Expr>,
        decode: Option<Decode>,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DecodeFrom {
    Object,
    Listing,
    Athena,
    Inventory,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Decode {
    pub from: DecodeFrom,
    pub format: Format,
    pub ty: Name,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Format {
    Json {
        pointer: String,
    },
    Jsonl,
    Parquet,
    /// `header == None` is `header=first`.
    Csv {
        header: Option<Vec<String>>,
        delim: Delim,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Delim {
    Comma,
    Pipe,
    Semicolon,
    Space,
    Tab,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Batcher {
    pub max_items: Quantity,
    pub max_bytes: Quantity,
    pub input: Expr,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    Full,
    Compact,
    Flat,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Sink {
    Collect,
    Writer {
        id: Name,
        caps: Vec<Name>,
        to: Duration,
        args: Box<Expr>,
        encode: Option<Encode>,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Encode {
    pub jsonl: bool,
    pub shape: Shape,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Map {
    pub child_run: bool,
    pub label: Name,
    pub max_items: u64,
    pub conc: Quantity,
    pub tol_cnt: Quantity,
    pub tol_pct: Quantity,
    pub source: Source,
    pub selector: Expr,
    pub batcher: Option<Batcher>,
    pub processor: Name,
    pub sink: Sink,
    pub repeat: Vec<Retrier>,
    pub outcomes: Outcomes,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Reduce {
    pub label: Name,
    pub max_items: u64,
    pub init: Expr,
    pub source: Source,
    pub selector: Expr,
    pub processor: Name,
    pub repeat: Vec<Retrier>,
    pub outcomes: Outcomes,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Loop {
    pub max: u64,
    pub init: Expr,
    pub graph: Name,
    pub until: Expr,
    pub exhausted_return: bool,
    pub repeat: Vec<Retrier>,
    pub outcomes: Outcomes,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Call {
    pub start: bool,
    pub flow: Name,
    pub caps: Vec<Name>,
    pub to: Duration,
    pub args: Expr,
    pub retry: Retry,
    pub expects: Vec<Assertion>,
    pub outcomes: Outcomes,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Ask {
    pub role: Name,
    pub caps: Vec<Name>,
    pub to: Duration,
    pub value: Expr,
    pub expects: Vec<Assertion>,
    pub outcomes: Outcomes,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Event {
    pub name: Name,
    pub caps: Vec<Name>,
    pub to: Duration,
    pub since_run: bool,
    pub key: Expr,
    pub expects: Vec<Assertion>,
    pub outcomes: Outcomes,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ObserveKind {
    Time,
    Uuid,
    Random,
}

/// A written type. Parentheses are not kept.
#[derive(Clone, Debug, PartialEq)]
pub struct Type {
    pub node: TypeNode,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub enum TypeNode {
    /// At least two alternatives, or one that is marked.
    Join(Vec<Alternative>),
    /// At least two terms.
    Meet(Vec<Type>),
    Bottom,
    Top,
    Kind(Kind),
    Sized(SizedInt),
    Literal(Scalar),
    Bound(RelOp, BoundValue),
    Len(RelOp, u64),
    /// `=~`, or `!~` when `negated`.
    Pattern {
        negated: bool,
        text: String,
    },
    Record {
        members: Vec<Member>,
        open: bool,
    },
    List(Box<Type>),
    Dict(Box<Type>, Box<Type>),
    Tuple(Vec<Type>),
    Option(Box<Type>),
    Result(Box<Type>, Box<Type>),
    Variant(Vec<(Name, Type)>),
    Named(Name),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Alternative {
    pub default: bool,
    pub ty: Type,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Kind {
    Bool,
    Int,
    Float,
    String,
    Bytes,
    Instant,
    Null,
    Unit,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SizedInt {
    Int8,
    Int16,
    Int32,
    Int64,
    Uint8,
    Uint16,
    Uint32,
    Rune,
}

/// A scalar literal in a type. Decimals keep their canonical spelling.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Scalar {
    Int(i64),
    Decimal(String),
    Text(String),
    Bool(bool),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BoundValue {
    Scalar(Scalar),
    Sibling(Name),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum RelOp {
    Eq,
    Ne,
    Le,
    Ge,
    Lt,
    Gt,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Member {
    Embed(Name),
    Field {
        name: Name,
        presence: Presence,
        wire: Option<String>,
        ty: Type,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Presence {
    /// `name:T`
    Plain,
    /// `name?:T`
    Optional,
    /// `name!:T`
    Supplied,
}

/// An expression. Parentheses are not kept: the formatter writes those the parse needs.
#[derive(Clone, Debug, PartialEq)]
pub struct Expr {
    pub node: ExprNode,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ExprNode {
    /// Magnitude of an integer token. `-9223372036854775808` is `Neg` of 2^63.
    Int(u64),
    /// Canonical spelling of a decimal token.
    Decimal(String),
    Text(String),
    Bool(bool),
    Null,
    Unit,
    /// `in`, `out`, `v`, `c`, `res`, `err`, `ctx`, `item`, `index`, `carry` or a bound name.
    Name(String),
    /// `#T` as an argument.
    TypeArg(Name),
    Not(Box<Expr>),
    Neg(Box<Expr>),
    Binary(BinOp, Box<Expr>, Box<Expr>),
    If(Box<Expr>, Box<Expr>, Box<Expr>),
    Select(Box<Expr>, Name),
    Index(Box<Expr>, Box<Expr>),
    Macro {
        on: Box<Expr>,
        op: MacroOp,
        bind: Name,
        body: Box<Expr>,
    },
    Let {
        bind: Name,
        value: Box<Expr>,
        body: Box<Expr>,
    },
    Fold {
        left: bool,
        list: Box<Expr>,
        seed: Box<Expr>,
        acc: Name,
        item: Name,
        body: Box<Expr>,
    },
    Case {
        subject: Box<Expr>,
        arms: Vec<Arm>,
    },
    Call {
        name: Name,
        args: Vec<Expr>,
    },
    Record(Vec<Binding>),
    List(Vec<Expr>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum BinOp {
    Or,
    And,
    Rel(RelOp),
    Add,
    Sub,
    Mul,
    Div,
    Rem,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MacroOp {
    All,
    Count,
    DistinctBy,
    Exists,
    ExistsOne,
    Filter,
    FlatMap,
    GroupBy,
    Map,
    MaxBy,
    MinBy,
    SortBy,
    SortDescBy,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Arm {
    pub pattern: CasePattern,
    pub value: Expr,
}

#[derive(Clone, Debug, PartialEq)]
pub enum CasePattern {
    Text(String, Span),
    Alternative { name: Name, bind: Option<Name> },
}
