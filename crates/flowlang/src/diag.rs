//! Findings (spec: "Diagnostics" and Appendix C).

macro_rules! codes {
    ($($variant:ident $name:literal $phase:literal $fix:literal;)*) => {
        /// A diagnostic code of Appendix C.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub enum Code { $($variant,)* }
        impl Code {
            pub const ALL: &'static [Self] = &[$(Self::$variant,)*];
            #[must_use]
            pub const fn name(self) -> &'static str { match self { $(Self::$variant => $name,)* } }
            /// The phase that normally reports the code. `E_SIZE` is reported in 0 and 1.
            #[must_use]
            pub const fn phase(self) -> u8 { match self { $(Self::$variant => $phase,)* } }
            #[must_use]
            pub const fn fix(self) -> &'static str { match self { $(Self::$variant => $fix,)* } }
        }
    };
}
codes! {
    Contract "E_CONTRACT" 0 "ask_host";
    Profile "E_PROFILE" 0 "correct";
    Size "E_SIZE" 0 "split";
    Utf8 "E_UTF8" 0 "correct";
    Debt "E_DEBT" 0 "remove";
    Syntax "E_SYNTAX" 1 "correct";
    Duplicate "E_DUPLICATE" 1 "correct";
    Name "E_NAME" 1 "rename";
    Split "E_SPLIT" 1 "split";
    Target "E_TARGET" 2 "correct";
    Cycle "E_CYCLE" 2 "correct";
    Owner "E_OWNER" 2 "correct";
    Orphan "E_ORPHAN" 2 "remove";
    Handler "E_HANDLER" 2 "add_handler";
    Density "E_DENSITY" 2 "add_assertion";
    Format "E_FORMAT" 2 "format";
    Unknown "E_UNKNOWN" 3 "correct";
    Scope "E_SCOPE" 3 "correct";
    Shadow "E_SHADOW" 3 "rename";
    Type "E_TYPE" 3 "correct";
    Bottom "E_BOTTOM" 3 "add_bound";
    Unbounded "E_UNBOUNDED" 3 "add_bound";
    Unit "E_UNIT" 3 "rename";
    Unused "E_UNUSED" 3 "remove";
    Widen "E_WIDEN" 3 "fit_contract";
    Pattern "E_PATTERN" 3 "correct";
    Default "E_DEFAULT" 3 "correct";
    Case "E_CASE" 3 "correct";
    Uses "E_USES" 3 "correct";
    Sets "E_SETS" 3 "correct";
    Join "E_JOIN" 3 "correct";
    Grant "E_GRANT" 4 "fit_contract";
    Trigger "E_TRIGGER" 4 "fit_contract";
    Secret "E_SECRET" 4 "fit_contract";
    Header "E_HEADER" 4 "correct";
    Token "E_TOKEN" 4 "correct";
    Idem "E_IDEM" 4 "fit_contract";
    Repeat "E_REPEAT" 4 "fit_contract";
    Errors "E_ERRORS" 4 "correct";
    Unhandled "E_UNHANDLED" 4 "add_handler";
    Runtime "E_RUNTIME" 4 "fit_contract";
    Ratchet "E_RATCHET" 4 "restore";
    Assert "E_ASSERT" 5 "add_guard";
    Vacuous "E_VACUOUS" 5 "add_assertion";
    Narrow "E_NARROW" 5 "restore";
    Overflow "E_OVERFLOW" 5 "add_guard";
    DivZero "E_DIV_ZERO" 5 "add_guard";
    Index "E_INDEX" 5 "add_guard";
    Range "E_RANGE" 5 "add_guard";
    Dead "E_DEAD" 5 "remove";
    Limit "E_LIMIT" 5 "add_bound";
    Timeout "E_TIMEOUT" 5 "add_bound";
    Work "E_WORK" 5 "reduce";
    Unproved "E_UNPROVED" 5 "add_bound";
    Evidence "E_EVIDENCE" 6 "ask_host";
    Approval "E_APPROVAL" 7 "ask_host";
    Input "E_INPUT" 7 "fit_contract";
    Revoked "E_REVOKED" 7 "ask_host";
    Capacity "E_CAPACITY" 7 "ask_host";
    Redrive "E_REDRIVE" 7 "ask_host";
}

/// One refusal. `"-"` stands for an unknown part.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Finding {
    pub code: Code,
    /// `graph.state`, `graph` or `-`.
    pub at: String,
    /// Position in the file as written.
    pub span: crate::ast::Span,
    pub field: String,
    pub rule: String,
    /// The fact that must hold, as a Flow expression or type. Never a source text literal.
    pub need: String,
}

impl Finding {
    /// A finding with every optional part unknown.
    #[must_use]
    pub fn new(code: Code, span: crate::ast::Span) -> Self {
        let dash = || "-".to_owned();
        Self {
            code,
            at: dash(),
            span,
            field: dash(),
            rule: dash(),
            need: dash(),
        }
    }
}

/// Result of a phase. `Err` holds every finding of the first failing phase.
pub type Phase<T> = Result<T, Vec<Finding>>;
