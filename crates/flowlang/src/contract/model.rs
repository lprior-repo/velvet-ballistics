//! Closed-schema validation and the typed host-contract model.
//!
//! JSON owns structure and source locations. Flow text is parsed by `syntax_text`, never by a
//! second parser here. A missing required member, an unknown member, or a value of the wrong
//! kind is an `E_CONTRACT`; optional members are explicit in the documented schema.

use std::collections::BTreeMap;

use crate::ast::{Expr, Span, Type};
use crate::diag::Finding;

use super::json::{Json, Member};
use super::{at, error, syntax_text};

#[derive(Clone, Debug, PartialEq)]
pub struct Contract {
    pub identity: Identity,
    pub runtime: RuntimeProfile,
    pub conditions: Conditions,
    pub names: Names,
    pub types: Types,
    pub trigger: Trigger,
    pub grants: Vec<Grant>,
    pub flows: Vec<FlowGrant>,
    pub people: People,
    pub permissions: Permissions,
    pub error_codes: Vec<String>,
    pub limits: Limits,
    pub redrive: Redrive,
    pub digest: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Identity {
    pub tenant: String,
    pub deployment: String,
    pub checker_identities: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RuntimeProfile {
    Dag,
    Workflow,
}

impl RuntimeProfile {
    #[must_use]
    pub const fn word(self) -> &'static str {
        match self {
            Self::Dag => "dag",
            Self::Workflow => "workflow",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Conditions {
    pub requires: Vec<Condition>,
    pub ensures: Vec<Condition>,
    pub permit_narrowing: bool,
    pub kept_assertions: Vec<KeptAssertion>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Condition {
    pub text: String,
    pub span: Span,
    pub node: Expr,
}

#[derive(Clone, Debug, PartialEq)]
pub struct KeptAssertion {
    pub graph: String,
    pub state: String,
    pub kind: AssertionKind,
    pub text: String,
    pub span: Span,
    pub node: Expr,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AssertionKind {
    Requires,
    Ensures,
    Assert,
    Never,
    Expect,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Names {
    pub units: Vec<String>,
    pub assertion_density: u64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Types {
    pub declarations: Vec<TypeDecl>,
    pub root: RootTypes,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TypeDecl {
    pub name: String,
    pub visibility: Visibility,
    pub ty: Text<Type>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Visibility {
    Public,
    Sensitive,
    Secret,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RootTypes {
    pub input: String,
    pub result: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Text<T> {
    pub text: String,
    pub span: Span,
    pub node: T,
}

// AST nodes are not Eq because expressions contain floating-point spellings as strings only,
// but they intentionally retain PartialEq. Keep the text wrapper independent of that detail.
impl<T> Text<T> {
    #[must_use]
    pub fn new(text: String, span: Span, node: T) -> Self {
        Self { text, span, node }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Trigger {
    Manual,
    Webhook {
        input_type: String,
    },
    Event {
        event_type: String,
        input_type: String,
    },
    Schedule {
        cron: String,
        input_type: String,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Grant {
    pub alias: String,
    pub kind: OperationKind,
    pub states: States,
    pub modes: Vec<Mode>,
    pub capabilities: Vec<String>,
    pub args_type: Option<Text<Type>>,
    pub result_type: Option<Text<Type>>,
    pub errors: Vec<String>,
    pub credential: Option<String>,
    pub origin: Option<String>,
    pub methods: Vec<HttpMethod>,
    pub path_type: Option<Text<Type>>,
    pub to: Option<u64>,
    pub hb: Option<u64>,
    pub conc: Option<u64>,
    pub mutates: bool,
    pub uncertain: bool,
    pub deduplicates: Option<bool>,
    pub statuses: Vec<Status>,
    pub headers: Vec<Header>,
    pub undeclared: Option<Undeclared>,
    pub requires: Option<Condition>,
    pub ensures: Option<Condition>,
    pub accepts_sensitive: bool,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum States {
    AnyState,
    Listed(Vec<String>),
}

impl States {
    #[must_use]
    pub fn allows(&self, state: &str) -> bool {
        match self {
            Self::AnyState => true,
            Self::Listed(states) => states.iter().any(|candidate| candidate == state),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OperationKind {
    Task,
    Http,
    Call,
    Reader,
    Writer,
    Ask,
    Event,
    Report,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Req,
    Sync,
    Token,
    Worker,
    Wait,
    Start,
    Lane,
    ChildRun,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HttpMethod {
    Get,
    Post,
    Put,
    Patch,
    Delete,
    Head,
    Options,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Status {
    pub status: u16,
    pub body_type: Text<Type>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Header {
    pub name: String,
    pub field: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Undeclared {
    Drop,
    Refuse,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FlowGrant {
    pub alias: String,
    pub deployment: String,
    pub modes: Vec<FlowMode>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FlowMode {
    Wait,
    Start,
}

#[derive(Clone, Debug, PartialEq)]
pub struct People {
    pub roles: Vec<Role>,
    pub events: Vec<Event>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Role {
    pub alias: String,
    pub who: Vec<String>,
    pub answer_type: Text<Type>,
    pub question_type: Text<Type>,
    pub accepts_sensitive: bool,
    pub undeclared: Undeclared,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Event {
    pub alias: String,
    pub source: String,
    pub payload_type: Text<Type>,
    pub keeping_time: u64,
    pub greatest_count: u64,
    pub undeclared: Undeclared,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Permissions {
    pub observe: Vec<ObservePermission>,
    pub exhausted_return: Vec<String>,
    pub repeat: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ObservePermission {
    pub state: String,
    pub kind: ObserveKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ObserveKind {
    Time,
    Uuid,
    Random,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Limits {
    pub source_bytes: u64,
    pub checker_fuel: u64,
    pub solver_resource: u64,
    pub work_units: u64,
    pub max_bytes: u64,
    pub memory: u64,
    pub concurrent_lanes: u64,
    pub operations_in_progress: u64,
    pub history_records: u64,
    pub history_bytes: u64,
    pub kept_events: u64,
    pub retention_sensitive_data: u64,
    pub physical_sends: u64,
    pub adapter_operations: u64,
    pub child_runs: u64,
    pub bytes_of_output: u64,
    pub run_deadline: u64,
    pub loop_rounds: u64,
    pub restarts: u64,
    pub cleanup_work: u64,
    pub cleanup_time: u64,
    pub accepted_events: u64,
    pub longest_service_requested_delay: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Redrive {
    pub who: Vec<String>,
    pub within_seconds: u64,
    pub times: u64,
}

struct Object {
    span: Span,
    values: BTreeMap<String, Member>,
    path: String,
}

impl Object {
    fn new(value: Json, path: &str) -> Result<Self, Finding> {
        match value {
            Json::Object(span, values) => Ok(Self {
                span,
                values,
                path: path.to_owned(),
            }),
            other => Err(error(other.span(), path, "type", "object")),
        }
    }

    fn take(&mut self, key: &str) -> Option<Json> {
        self.values.remove(key).map(|member| member.value)
    }

    fn required(&mut self, key: &str) -> Result<Json, Finding> {
        self.take(key)
            .ok_or_else(|| error(self.span, &self.path, "missing", key))
    }

    fn optional(&mut self, key: &str) -> Option<Json> {
        self.take(key)
    }

    fn finish(self) -> Result<(), Finding> {
        if let Some((key, member)) = self.values.into_iter().next() {
            Err(error(
                member.key_span,
                &join(&self.path, &key),
                "unknown",
                "no such contract member",
            ))
        } else {
            Ok(())
        }
    }

    fn allow(self, allowed: &[&str]) -> Result<(), Finding> {
        for (key, member) in self.values {
            if !allowed.contains(&key.as_str()) {
                return Err(error(
                    member.key_span,
                    &join(&self.path, &key),
                    "unknown",
                    "not valid for this operation kind",
                ));
            }
        }
        Ok(())
    }
}

fn join(path: &str, key: &str) -> String {
    if path.is_empty() {
        key.to_owned()
    } else {
        format!("{path}.{key}")
    }
}

fn indexed(path: &str, index: usize) -> String {
    format!("{path}[{index}]")
}

fn string(value: Json, path: &str) -> Result<String, Finding> {
    match value {
        Json::Text(_, text) => Ok(text),
        other => Err(error(other.span(), path, "type", "string")),
    }
}

fn boolean(value: Json, path: &str) -> Result<bool, Finding> {
    match value {
        Json::Bool(_, value) => Ok(value),
        other => Err(error(other.span(), path, "type", "boolean")),
    }
}

fn integer(value: Json, path: &str) -> Result<u64, Finding> {
    match value {
        Json::Number(_, value) => Ok(value),
        other => Err(error(other.span(), path, "type", "unsigned integer")),
    }
}

fn array(value: Json, path: &str) -> Result<Vec<Json>, Finding> {
    match value {
        Json::Array(_, values) => Ok(values),
        other => Err(error(other.span(), path, "type", "array")),
    }
}

fn null(value: Json, path: &str) -> Result<(), Finding> {
    match value {
        Json::Null(_) => Ok(()),
        other => Err(error(other.span(), path, "type", "null")),
    }
}

fn strings(value: Json, path: &str, nonempty: bool) -> Result<Vec<String>, Finding> {
    let values = array(value, path)?;
    if nonempty && values.is_empty() {
        return Err(error(
            values_span(&values, path),
            path,
            "empty",
            "at least one string",
        ));
    }
    let mut output = Vec::with_capacity(values.len());
    for (index, value) in values.into_iter().enumerate() {
        output.push(string(value, &indexed(path, index))?);
    }
    unique(output, path)
}

fn values_span(values: &[Json], path: &str) -> Span {
    values
        .first()
        .map_or_else(|| Span::default(), Json::span)
        // The array's own location is more useful for an empty array; callers replace this
        // fallback when they have the value. This helper is only used for a nonempty check.
        .max_span(at(path, 0))
}

trait MaxSpan {
    fn max_span(self, other: Span) -> Span;
}
impl MaxSpan for Span {
    fn max_span(self, other: Span) -> Span {
        if (self.line, self.column) >= (other.line, other.column) {
            self
        } else {
            other
        }
    }
}

fn unique(values: Vec<String>, path: &str) -> Result<Vec<String>, Finding> {
    let mut seen = BTreeMap::<String, ()>::new();
    for value in values {
        if seen.insert(value.clone(), ()).is_some() {
            return Err(error(
                Span::default(),
                path,
                "repeated",
                "no repeated entry",
            ));
        }
    }
    Ok(seen.into_keys().collect())
}

fn required_string(object: &mut Object, key: &str) -> Result<String, Finding> {
    let path = join(&object.path, key);
    string(object.required(key)?, &path)
}

fn optional_string(object: &mut Object, key: &str) -> Result<Option<String>, Finding> {
    let path = join(&object.path, key);
    match object.optional(key) {
        Some(Json::Null(_)) => Ok(None),
        Some(value) => string(value, &path).map(Some),
        None => Ok(None),
    }
}

fn required_bool(object: &mut Object, key: &str) -> Result<bool, Finding> {
    let path = join(&object.path, key);
    boolean(object.required(key)?, &path)
}

fn optional_bool(object: &mut Object, key: &str, default: bool) -> Result<bool, Finding> {
    let path = join(&object.path, key);
    match object.optional(key) {
        Some(value) => boolean(value, &path),
        None => Ok(default),
    }
}

fn required_u64(object: &mut Object, key: &str) -> Result<u64, Finding> {
    let path = join(&object.path, key);
    integer(object.required(key)?, &path)
}

fn optional_u64(object: &mut Object, key: &str) -> Result<Option<u64>, Finding> {
    let path = join(&object.path, key);
    match object.optional(key) {
        Some(Json::Null(_)) => Ok(None),
        Some(value) => integer(value, &path).map(Some),
        None => Ok(None),
    }
}

fn required_type(object: &mut Object, key: &str) -> Result<Option<Text<Type>>, Finding> {
    let path = join(&object.path, key);
    match object.required(key)? {
        Json::Null(_) => Ok(None),
        value => syntax_text::type_text(value, &path).map(Some),
    }
}

fn optional_type(object: &mut Object, key: &str) -> Result<Option<Text<Type>>, Finding> {
    let path = join(&object.path, key);
    match object.optional(key) {
        Some(Json::Null(_)) | None => Ok(None),
        Some(value) => syntax_text::type_text(value, &path).map(Some),
    }
}

fn required_condition(object: &mut Object, key: &str) -> Result<Condition, Finding> {
    let path = join(&object.path, key);
    let value = object.required(key)?;
    let (text, span) = match &value {
        Json::Text(span, text) => (text.clone(), *span),
        other => {
            return Err(error(
                other.span(),
                &path,
                "type",
                "condition object or string",
            ));
        }
    };
    let node = syntax_text::expr_from_text(&text, span, &path)?;
    Ok(Condition { text, span, node })
}

fn optional_condition(object: &mut Object, key: &str) -> Result<Option<Condition>, Finding> {
    let path = join(&object.path, key);
    match object.optional(key) {
        Some(Json::Null(_)) | None => Ok(None),
        Some(value) => required_condition_value(value, &path).map(Some),
    }
}

fn required_condition_value(value: Json, path: &str) -> Result<Condition, Finding> {
    let (text, span) = match value {
        Json::Text(span, text) => (text, span),
        other => {
            return Err(error(
                other.span(),
                path,
                "type",
                "condition object or string",
            ));
        }
    };
    let node = syntax_text::expr_from_text(&text, span, path)?;
    Ok(Condition { text, span, node })
}

pub(crate) fn decode(value: Json, digest: String, source: &str) -> Result<Contract, Finding> {
    let _ = source; // JSON values already carry their locations; this argument keeps the boundary explicit.
    let mut root = Object::new(value, "contract")?;
    let identity = identity(root.required("identity")?)?;
    let runtime = runtime(root.required("runtime")?)?;
    let conditions = conditions(root.required("conditions")?)?;
    let names = names(root.required("names")?)?;
    let types = types(root.required("types")?)?;
    let trigger = trigger(root.required("trigger")?)?;
    let grants = grants(root.required("grants")?)?;
    let flows = flows(root.required("flows")?)?;
    let people = people(root.required("people")?)?;
    let permissions = permissions(root.required("permissions")?)?;
    let error_codes = strings(root.required("error_codes")?, "error_codes", false)?;
    let limits = limits(root.required("limits")?)?;
    let redrive = redrive(root.required("redrive")?)?;
    root.finish()?;
    validate(
        &types,
        &trigger,
        &grants,
        &flows,
        &people,
        &permissions,
        &error_codes,
        runtime,
        &redrive,
    )?;
    Ok(Contract {
        identity,
        runtime,
        conditions,
        names,
        types,
        trigger,
        grants,
        flows,
        people,
        permissions,
        error_codes,
        limits,
        redrive,
        digest,
    })
}

fn identity(value: Json) -> Result<Identity, Finding> {
    let mut object = Object::new(value, "identity")?;
    let result = Identity {
        tenant: required_string(&mut object, "tenant")?,
        deployment: required_string(&mut object, "deployment")?,
        checker_identities: strings(
            object.required("checker_identities")?,
            "identity.checker_identities",
            true,
        )?,
    };
    object.finish()?;
    Ok(result)
}

fn runtime(value: Json) -> Result<RuntimeProfile, Finding> {
    match string(value, "runtime")?.as_str() {
        "dag" => Ok(RuntimeProfile::Dag),
        "workflow" => Ok(RuntimeProfile::Workflow),
        _ => Err(error(
            Span::default(),
            "runtime",
            "value",
            "dag or workflow",
        )),
    }
}

fn conditions(value: Json) -> Result<Conditions, Finding> {
    let mut object = Object::new(value, "conditions")?;
    let requires = condition_list(object.optional("requires"), "conditions.requires")?;
    let ensures = condition_list(object.optional("ensures"), "conditions.ensures")?;
    let permit_narrowing = optional_bool(&mut object, "permit_narrowing", false)?;
    let kept_assertions = kept_assertions(object.optional("kept_assertions"))?;
    object.finish()?;
    Ok(Conditions {
        requires,
        ensures,
        permit_narrowing,
        kept_assertions,
    })
}

fn condition_list(value: Option<Json>, path: &str) -> Result<Vec<Condition>, Finding> {
    match value {
        None => Ok(Vec::new()),
        Some(value) => {
            let values = array(value, path)?;
            let mut output = Vec::with_capacity(values.len());
            for (index, value) in values.into_iter().enumerate() {
                output.push(required_condition_value(value, &indexed(path, index))?);
            }
            Ok(output)
        }
    }
}

fn kept_assertions(value: Option<Json>) -> Result<Vec<KeptAssertion>, Finding> {
    let Some(value) = value else {
        return Ok(Vec::new());
    };
    let values = array(value, "conditions.kept_assertions")?;
    let mut output = Vec::with_capacity(values.len());
    for (index, value) in values.into_iter().enumerate() {
        let path = indexed("conditions.kept_assertions", index);
        let mut object = Object::new(value, &path)?;
        let graph = required_string(&mut object, "graph")?;
        let state = required_string(&mut object, "state")?;
        let kind_path = join(&path, "kind");
        let kind = match required_string(&mut object, "kind")?.as_str() {
            "requires" => AssertionKind::Requires,
            "ensures" => AssertionKind::Ensures,
            "assert" => AssertionKind::Assert,
            "never" => AssertionKind::Never,
            "expect" => AssertionKind::Expect,
            _ => {
                return Err(error(
                    object.span,
                    &kind_path,
                    "value",
                    "requires, ensures, assert, never or expect",
                ));
            }
        };
        let condition = required_condition(&mut object, "text")?;
        object.finish()?;
        output.push(KeptAssertion {
            graph,
            state,
            kind,
            text: condition.text,
            span: condition.span,
            node: condition.node,
        });
    }
    Ok(output)
}

fn names(value: Json) -> Result<Names, Finding> {
    let mut object = Object::new(value, "names")?;
    let result = Names {
        units: strings(object.required("units")?, "names.units", false)?,
        assertion_density: required_u64(&mut object, "assertion_density")?,
    };
    object.finish()?;
    Ok(result)
}

fn types(value: Json) -> Result<Types, Finding> {
    let mut object = Object::new(value, "types")?;
    let declarations_value = object.required("declarations")?;
    let values = array(declarations_value, "types.declarations")?;
    let mut declarations = Vec::with_capacity(values.len());
    for (index, value) in values.into_iter().enumerate() {
        let path = indexed("types.declarations", index);
        let mut declaration = Object::new(value, &path)?;
        let name = required_string(&mut declaration, "name")?;
        let visibility_path = join(&path, "visibility");
        let visibility = match required_string(&mut declaration, "visibility")?.as_str() {
            "public" => Visibility::Public,
            "sensitive" => Visibility::Sensitive,
            "secret" => Visibility::Secret,
            _ => {
                return Err(error(
                    declaration.span,
                    &visibility_path,
                    "value",
                    "public, sensitive or secret",
                ));
            }
        };
        let ty = required_type(&mut declaration, "type")?.ok_or_else(|| {
            error(
                declaration.span,
                &join(&path, "type"),
                "type",
                "Flow type, not null",
            )
        })?;
        declaration.finish()?;
        declarations.push(TypeDecl {
            name,
            visibility,
            ty,
        });
    }
    let root_value = object.required("root")?;
    let mut root = Object::new(root_value, "types.root")?;
    let input = required_string(&mut root, "input")?;
    let result = required_string(&mut root, "result")?;
    root.finish()?;
    object.finish()?;
    Ok(Types {
        declarations,
        root: RootTypes { input, result },
    })
}

fn trigger(value: Json) -> Result<Trigger, Finding> {
    let mut object = Object::new(value, "trigger")?;
    let kind = required_string(&mut object, "kind")?;
    let result = match kind.as_str() {
        "manual" => Trigger::Manual,
        "webhook" => Trigger::Webhook {
            input_type: required_string(&mut object, "input_type")?,
        },
        "event" => Trigger::Event {
            event_type: required_string(&mut object, "event_type")?,
            input_type: required_string(&mut object, "input_type")?,
        },
        "schedule" => Trigger::Schedule {
            cron: required_string(&mut object, "cron")?,
            input_type: required_string(&mut object, "input_type")?,
        },
        _ => {
            return Err(error(
                object.span,
                "trigger.kind",
                "value",
                "manual, webhook, event or schedule",
            ));
        }
    };
    object.finish()?;
    Ok(result)
}

fn grants(value: Json) -> Result<Vec<Grant>, Finding> {
    let values = array(value, "grants")?;
    let mut output = Vec::with_capacity(values.len());
    for (index, value) in values.into_iter().enumerate() {
        output.push(grant(value, &indexed("grants", index))?);
    }
    unique_aliases(
        output.iter().map(|grant| grant.alias.clone()).collect(),
        "grants",
    )?;
    Ok(output)
}

fn grant(value: Json, path: &str) -> Result<Grant, Finding> {
    let span = value.span();
    let mut object = Object::new(value, path)?;
    let alias = required_string(&mut object, "alias")?;
    let kind_path = join(path, "kind");
    let kind = match required_string(&mut object, "kind")?.as_str() {
        "task" => OperationKind::Task,
        "http" => OperationKind::Http,
        "call" => OperationKind::Call,
        "reader" => OperationKind::Reader,
        "writer" => OperationKind::Writer,
        "ask" => OperationKind::Ask,
        "event" => OperationKind::Event,
        "report" => OperationKind::Report,
        _ => {
            return Err(error(
                object.span,
                &kind_path,
                "value",
                "one of the eight operation kinds",
            ));
        }
    };
    let states = states(object.required("states")?, &join(path, "states"))?;
    let modes = modes(object.optional("modes"), &join(path, "modes"), kind)?;
    let capabilities = strings(
        object.required("capabilities")?,
        &join(path, "capabilities"),
        false,
    )?;
    let args_type = required_type(&mut object, "args_type")?;
    let result_type = required_type(&mut object, "result_type")?;
    let errors = strings(object.required("errors")?, &join(path, "errors"), false)?;
    let credential = optional_string(&mut object, "credential")?;
    let origin = optional_string(&mut object, "origin")?;
    let methods = http_methods(object.optional("methods"), &join(path, "methods"))?;
    let path_type = optional_type(&mut object, "path_type")?;
    let to = optional_u64(&mut object, "to")?;
    let hb = optional_u64(&mut object, "hb")?;
    let conc = optional_u64(&mut object, "conc")?;
    let mutates = required_bool(&mut object, "mutates")?;
    let uncertain = required_bool(&mut object, "uncertain")?;
    let deduplicates = match object.optional("deduplicates") {
        Some(Json::Null(_)) | None => None,
        Some(value) => Some(boolean(value, &join(path, "deduplicates"))?),
    };
    let statuses = statuses(object.optional("statuses"), &join(path, "statuses"))?;
    let headers = headers(object.optional("headers"), &join(path, "headers"))?;
    let undeclared = undeclared(object.optional("undeclared"), &join(path, "undeclared"))?;
    let requires = optional_condition(&mut object, "requires")?;
    let ensures = optional_condition(&mut object, "ensures")?;
    let accepts_sensitive = optional_bool(&mut object, "accepts_sensitive", false)?;
    let allowed: &[&str] = match kind {
        OperationKind::Task => &[
            "alias",
            "kind",
            "states",
            "modes",
            "capabilities",
            "args_type",
            "result_type",
            "errors",
            "to",
            "hb",
            "mutates",
            "uncertain",
            "deduplicates",
            "undeclared",
            "requires",
            "ensures",
            "accepts_sensitive",
        ],
        OperationKind::Http => &[
            "alias",
            "kind",
            "states",
            "capabilities",
            "args_type",
            "result_type",
            "errors",
            "credential",
            "origin",
            "methods",
            "path_type",
            "to",
            "mutates",
            "uncertain",
            "deduplicates",
            "statuses",
            "headers",
            "undeclared",
            "requires",
            "ensures",
            "accepts_sensitive",
        ],
        OperationKind::Call => &[
            "alias",
            "kind",
            "states",
            "modes",
            "capabilities",
            "args_type",
            "result_type",
            "errors",
            "to",
            "mutates",
            "uncertain",
            "deduplicates",
            "requires",
            "ensures",
            "accepts_sensitive",
        ],
        OperationKind::Reader | OperationKind::Writer => &[
            "alias",
            "kind",
            "states",
            "capabilities",
            "args_type",
            "result_type",
            "errors",
            "to",
            "conc",
            "mutates",
            "uncertain",
            "deduplicates",
            "undeclared",
            "requires",
            "ensures",
            "accepts_sensitive",
        ],
        OperationKind::Ask | OperationKind::Event | OperationKind::Report => &[
            "alias",
            "kind",
            "states",
            "capabilities",
            "args_type",
            "result_type",
            "errors",
            "to",
            "mutates",
            "uncertain",
            "undeclared",
            "requires",
            "ensures",
            "accepts_sensitive",
        ],
    };
    object.allow(allowed)?;
    validate_grant(
        &kind,
        &modes,
        &credential,
        &origin,
        &methods,
        &path_type,
        &to,
        &hb,
        &conc,
        mutates,
        deduplicates,
        &statuses,
        &undeclared,
        span,
        path,
    )?;
    Ok(Grant {
        alias,
        kind,
        states,
        modes,
        capabilities,
        args_type,
        result_type,
        errors,
        credential,
        origin,
        methods,
        path_type,
        to,
        hb,
        conc,
        mutates,
        uncertain,
        deduplicates,
        statuses,
        headers,
        undeclared,
        requires,
        ensures,
        accepts_sensitive,
        span,
    })
}

#[allow(clippy::too_many_arguments)]
fn validate_grant(
    kind: &OperationKind,
    modes: &[Mode],
    credential: &Option<String>,
    origin: &Option<String>,
    methods: &[HttpMethod],
    path_type: &Option<Text<Type>>,
    to: &Option<u64>,
    hb: &Option<u64>,
    conc: &Option<u64>,
    mutates: bool,
    deduplicates: Option<bool>,
    statuses: &[Status],
    undeclared: &Option<Undeclared>,
    span: Span,
    path: &str,
) -> Result<(), Finding> {
    match kind {
        OperationKind::Task if modes.is_empty() || to.is_none() || hb.is_none() => {
            Err(error(span, path, "missing", "task modes, to and hb"))
        }
        OperationKind::Http
            if credential.is_none()
                || origin.is_none()
                || methods.is_empty()
                || path_type.is_none() =>
        {
            Err(error(
                span,
                path,
                "missing",
                "HTTP credential, origin, methods and path_type",
            ))
        }
        OperationKind::Call if modes.is_empty() || to.is_none() => {
            Err(error(span, path, "missing", "call modes and to"))
        }
        OperationKind::Reader | OperationKind::Writer if to.is_none() => {
            Err(error(span, path, "missing", "reader or writer deadline"))
        }
        OperationKind::Http
            if statuses
                .iter()
                .any(|status| (200..=299).contains(&status.status)) =>
        {
            Err(error(span, path, "status", "statuses outside 200-299"))
        }
        OperationKind::Http if !statuses.is_empty() && undeclared.is_none() => Err(error(
            span,
            path,
            "missing",
            "undeclared policy for HTTP data",
        )),
        _ if mutates && deduplicates.is_none() => Err(error(
            span,
            path,
            "missing",
            "deduplicates for a mutating operation",
        )),
        _ if *conc == Some(0) => Err(error(
            span,
            path,
            "limit",
            "conc must be positive when present",
        )),
        _ => Ok(()),
    }
}

fn states(value: Json, path: &str) -> Result<States, Finding> {
    match value {
        Json::Text(_span, text) if text == "*" => Ok(States::AnyState),
        Json::Text(span, _) => Err(error(
            span,
            path,
            "value",
            "* or an array of graph.state strings",
        )),
        value => {
            let value_span = value.span();
            let values = array(value, path)?;
            if values.is_empty() {
                return Err(error(value_span, path, "empty", "at least one state"));
            }
            let mut output = Vec::with_capacity(values.len());
            for (index, value) in values.into_iter().enumerate() {
                let text = string(value, &indexed(path, index))?;
                validate_state(&text, &indexed(path, index))?;
                output.push(text);
            }
            unique(output, path).map(States::Listed)
        }
    }
}

fn validate_state(state: &str, path: &str) -> Result<(), Finding> {
    let mut parts = state.split('.');
    let graph = parts.next().unwrap_or_default();
    let state = parts.next().unwrap_or_default();
    if graph.is_empty()
        || state.is_empty()
        || parts.next().is_some()
        || !valid_name(graph)
        || !valid_name(state)
    {
        Err(error(
            Span::default(),
            path,
            "state",
            "graph.state with Flow names",
        ))
    } else {
        Ok(())
    }
}

fn valid_name(text: &str) -> bool {
    let mut chars = text.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    (first == '_' || first.is_ascii_alphabetic())
        && chars.all(|ch| ch == '_' || ch.is_ascii_alphanumeric())
}

fn modes(value: Option<Json>, path: &str, kind: OperationKind) -> Result<Vec<Mode>, Finding> {
    let Some(value) = value else {
        return Ok(Vec::new());
    };
    let values = array(value, path)?;
    let mut output = Vec::with_capacity(values.len());
    for (index, value) in values.into_iter().enumerate() {
        let span = value.span();
        let text = string(value, &indexed(path, index))?;
        let mode = match text.as_str() {
            "req" => Mode::Req,
            "sync" => Mode::Sync,
            "token" => Mode::Token,
            "worker" => Mode::Worker,
            "wait" => Mode::Wait,
            "start" => Mode::Start,
            "lane" => Mode::Lane,
            "child_run" => Mode::ChildRun,
            _ => {
                return Err(error(
                    span,
                    &indexed(path, index),
                    "value",
                    "unknown operation mode",
                ));
            }
        };
        let legal = match kind {
            OperationKind::Task => {
                matches!(mode, Mode::Req | Mode::Sync | Mode::Token | Mode::Worker)
            }
            OperationKind::Call => matches!(mode, Mode::Wait | Mode::Start),
            OperationKind::Reader | OperationKind::Writer => {
                matches!(mode, Mode::Lane | Mode::ChildRun)
            }
            _ => false,
        };
        if !legal {
            return Err(error(
                span,
                &indexed(path, index),
                "mode",
                "mode not valid for this operation kind",
            ));
        }
        output.push(mode);
    }
    Ok(output)
}

fn http_methods(value: Option<Json>, path: &str) -> Result<Vec<HttpMethod>, Finding> {
    let Some(value) = value else {
        return Ok(Vec::new());
    };
    let values = array(value, path)?;
    let mut output = Vec::with_capacity(values.len());
    for (index, value) in values.into_iter().enumerate() {
        let span = value.span();
        let text = string(value, &indexed(path, index))?;
        let method = match text.as_str() {
            "GET" => HttpMethod::Get,
            "POST" => HttpMethod::Post,
            "PUT" => HttpMethod::Put,
            "PATCH" => HttpMethod::Patch,
            "DELETE" => HttpMethod::Delete,
            "HEAD" => HttpMethod::Head,
            "OPTIONS" => HttpMethod::Options,
            _ => {
                return Err(error(
                    span,
                    &indexed(path, index),
                    "method",
                    "an HTTP method",
                ));
            }
        };
        if output.contains(&method) {
            return Err(error(span, path, "repeated", "no repeated HTTP method"));
        }
        output.push(method);
    }
    Ok(output)
}

fn statuses(value: Option<Json>, path: &str) -> Result<Vec<Status>, Finding> {
    let Some(value) = value else {
        return Ok(Vec::new());
    };
    let values = array(value, path)?;
    let mut output = Vec::with_capacity(values.len());
    for (index, value) in values.into_iter().enumerate() {
        let path = indexed(path, index);
        let mut object = Object::new(value, &path)?;
        let status = required_u64(&mut object, "status")?;
        let status = u16::try_from(status).map_err(|_| {
            error(
                object.span,
                &join(&path, "status"),
                "range",
                "100 through 599",
            )
        })?;
        if !(100..=599).contains(&status) || (200..=299).contains(&status) {
            return Err(error(
                object.span,
                &join(&path, "status"),
                "status",
                "100-199 or 300-599",
            ));
        }
        let body_type = required_type(&mut object, "body_type")?.ok_or_else(|| {
            error(
                object.span,
                &join(&path, "body_type"),
                "type",
                "Flow type, not null",
            )
        })?;
        object.finish()?;
        output.push(Status { status, body_type });
    }
    Ok(output)
}

fn headers(value: Option<Json>, path: &str) -> Result<Vec<Header>, Finding> {
    let Some(value) = value else {
        return Ok(Vec::new());
    };
    let values = array(value, path)?;
    let mut output = Vec::with_capacity(values.len());
    for (index, value) in values.into_iter().enumerate() {
        let path = indexed(path, index);
        let mut object = Object::new(value, &path)?;
        let name = required_string(&mut object, "name")?;
        let field = required_string(&mut object, "field")?;
        if !valid_name(&field) {
            return Err(error(
                object.span,
                &join(&path, "field"),
                "field",
                "Flow field name",
            ));
        }
        object.finish()?;
        output.push(Header { name, field });
    }
    Ok(output)
}

fn undeclared(value: Option<Json>, path: &str) -> Result<Option<Undeclared>, Finding> {
    let Some(value) = value else {
        return Ok(None);
    };
    match string(value, path)?.as_str() {
        "drop" => Ok(Some(Undeclared::Drop)),
        "refuse" => Ok(Some(Undeclared::Refuse)),
        _ => Err(error(Span::default(), path, "value", "drop or refuse")),
    }
}

fn required_undeclared(value: Json, path: &str) -> Result<Undeclared, Finding> {
    undeclared(Some(value), path)?
        .ok_or_else(|| error(Span::default(), path, "type", "drop or refuse"))
}

fn flows(value: Json) -> Result<Vec<FlowGrant>, Finding> {
    let values = array(value, "flows")?;
    let mut output = Vec::with_capacity(values.len());
    for (index, value) in values.into_iter().enumerate() {
        let path = indexed("flows", index);
        let mut object = Object::new(value, &path)?;
        let alias = required_string(&mut object, "alias")?;
        let deployment = required_string(&mut object, "deployment")?;
        let modes = flow_modes(object.required("modes")?, &join(&path, "modes"))?;
        object.finish()?;
        output.push(FlowGrant {
            alias,
            deployment,
            modes,
        });
    }
    unique_aliases(
        output.iter().map(|flow| flow.alias.clone()).collect(),
        "flows",
    )?;
    Ok(output)
}

fn flow_modes(value: Json, path: &str) -> Result<Vec<FlowMode>, Finding> {
    let value_span = value.span();
    let values = array(value, path)?;
    if values.is_empty() {
        return Err(error(value_span, path, "empty", "at least one flow mode"));
    }
    let mut output = Vec::with_capacity(values.len());
    for (index, value) in values.into_iter().enumerate() {
        let span = value.span();
        let mode = match string(value, &indexed(path, index))?.as_str() {
            "wait" => FlowMode::Wait,
            "start" => FlowMode::Start,
            _ => return Err(error(span, &indexed(path, index), "mode", "wait or start")),
        };
        if output.contains(&mode) {
            return Err(error(span, path, "repeated", "no repeated flow mode"));
        }
        output.push(mode);
    }
    Ok(output)
}

fn people(value: Json) -> Result<People, Finding> {
    let mut object = Object::new(value, "people")?;
    let roles_value = object.required("roles")?;
    let role_values = array(roles_value, "people.roles")?;
    let mut roles = Vec::with_capacity(role_values.len());
    for (index, value) in role_values.into_iter().enumerate() {
        let path = indexed("people.roles", index);
        let mut role = Object::new(value, &path)?;
        let alias = required_string(&mut role, "alias")?;
        let who = strings(role.required("who")?, &join(&path, "who"), true)?;
        let answer_type = required_type(&mut role, "answer_type")?.ok_or_else(|| {
            error(
                role.span,
                &join(&path, "answer_type"),
                "type",
                "Flow type, not null",
            )
        })?;
        let question_type = required_type(&mut role, "question_type")?.ok_or_else(|| {
            error(
                role.span,
                &join(&path, "question_type"),
                "type",
                "Flow type, not null",
            )
        })?;
        let accepts_sensitive = required_bool(&mut role, "accepts_sensitive")?;
        let undeclared =
            required_undeclared(role.required("undeclared")?, &join(&path, "undeclared"))?;
        role.finish()?;
        roles.push(Role {
            alias,
            who,
            answer_type,
            question_type,
            accepts_sensitive,
            undeclared,
        });
    }
    unique_aliases(
        roles.iter().map(|role| role.alias.clone()).collect(),
        "people.roles",
    )?;
    let events_value = object.required("events")?;
    let event_values = array(events_value, "people.events")?;
    let mut events = Vec::with_capacity(event_values.len());
    for (index, value) in event_values.into_iter().enumerate() {
        let path = indexed("people.events", index);
        let mut event = Object::new(value, &path)?;
        let alias = required_string(&mut event, "alias")?;
        let source = required_string(&mut event, "source")?;
        let payload_type = required_type(&mut event, "payload_type")?.ok_or_else(|| {
            error(
                event.span,
                &join(&path, "payload_type"),
                "type",
                "Flow type, not null",
            )
        })?;
        let keeping_time = required_u64(&mut event, "keeping_time")?;
        let greatest_count = required_u64(&mut event, "greatest_count")?;
        let undeclared =
            required_undeclared(event.required("undeclared")?, &join(&path, "undeclared"))?;
        event.finish()?;
        events.push(Event {
            alias,
            source,
            payload_type,
            keeping_time,
            greatest_count,
            undeclared,
        });
    }
    unique_aliases(
        events.iter().map(|event| event.alias.clone()).collect(),
        "people.events",
    )?;
    object.finish()?;
    Ok(People { roles, events })
}

fn permissions(value: Json) -> Result<Permissions, Finding> {
    let mut object = Object::new(value, "permissions")?;
    let observe_value = object.required("observe")?;
    let observe_values = array(observe_value, "permissions.observe")?;
    let mut observe = Vec::with_capacity(observe_values.len());
    for (index, value) in observe_values.into_iter().enumerate() {
        let path = indexed("permissions.observe", index);
        let mut entry = Object::new(value, &path)?;
        let state = required_string(&mut entry, "state")?;
        validate_state(&state, &join(&path, "state"))?;
        let kind = match required_string(&mut entry, "kind")?.as_str() {
            "time" => ObserveKind::Time,
            "uuid" => ObserveKind::Uuid,
            "random" => ObserveKind::Random,
            _ => {
                return Err(error(
                    entry.span,
                    &join(&path, "kind"),
                    "kind",
                    "time, uuid or random",
                ));
            }
        };
        entry.finish()?;
        observe.push(ObservePermission { state, kind });
    }
    let exhausted_return = state_list(
        object.required("exhausted_return")?,
        "permissions.exhausted_return",
    )?;
    let repeat = state_list(object.required("repeat")?, "permissions.repeat")?;
    object.finish()?;
    Ok(Permissions {
        observe,
        exhausted_return,
        repeat,
    })
}

fn state_list(value: Json, path: &str) -> Result<Vec<String>, Finding> {
    let values = array(value, path)?;
    let mut output = Vec::with_capacity(values.len());
    for (index, value) in values.into_iter().enumerate() {
        let text = string(value, &indexed(path, index))?;
        validate_state(&text, &indexed(path, index))?;
        output.push(text);
    }
    unique(output, path)
}

fn limits(value: Json) -> Result<Limits, Finding> {
    let mut object = Object::new(value, "limits")?;
    macro_rules! limit {
        ($name:ident) => {
            required_u64(&mut object, stringify!($name))?
        };
    }
    let result = Limits {
        source_bytes: limit!(source_bytes),
        checker_fuel: limit!(checker_fuel),
        solver_resource: limit!(solver_resource),
        work_units: limit!(work_units),
        max_bytes: limit!(max_bytes),
        memory: limit!(memory),
        concurrent_lanes: limit!(concurrent_lanes),
        operations_in_progress: limit!(operations_in_progress),
        history_records: limit!(history_records),
        history_bytes: limit!(history_bytes),
        kept_events: limit!(kept_events),
        retention_sensitive_data: limit!(retention_sensitive_data),
        physical_sends: limit!(physical_sends),
        adapter_operations: limit!(adapter_operations),
        child_runs: limit!(child_runs),
        bytes_of_output: limit!(bytes_of_output),
        run_deadline: limit!(run_deadline),
        loop_rounds: limit!(loop_rounds),
        restarts: limit!(restarts),
        cleanup_work: limit!(cleanup_work),
        cleanup_time: limit!(cleanup_time),
        accepted_events: limit!(accepted_events),
        longest_service_requested_delay: limit!(longest_service_requested_delay),
    };
    object.finish()?;
    Ok(result)
}

fn redrive(value: Json) -> Result<Redrive, Finding> {
    let mut object = Object::new(value, "redrive")?;
    let result = Redrive {
        who: strings(object.required("who")?, "redrive.who", true)?,
        within_seconds: required_u64(&mut object, "within_seconds")?,
        times: required_u64(&mut object, "times")?,
    };
    object.finish()?;
    Ok(result)
}

fn unique_aliases(values: Vec<String>, path: &str) -> Result<(), Finding> {
    unique(values, path).map(|_| ())
}

fn validate(
    types: &Types,
    trigger: &Trigger,
    grants: &[Grant],
    flows: &[FlowGrant],
    people: &People,
    permissions: &Permissions,
    error_codes: &[String],
    runtime: RuntimeProfile,
    redrive: &Redrive,
) -> Result<(), Finding> {
    let declared: BTreeMap<&str, Visibility> = types
        .declarations
        .iter()
        .map(|declaration| (declaration.name.as_str(), declaration.visibility))
        .collect();
    if declared.len() != types.declarations.len() {
        return Err(error(
            Span::default(),
            "types.declarations",
            "repeated",
            "unique type names",
        ));
    }
    for name in [&types.root.input, &types.root.result] {
        if !declared.contains_key(name.as_str()) {
            return Err(error(
                Span::default(),
                "types.root",
                "unknown",
                "declared root type",
            ));
        }
    }
    match trigger {
        Trigger::Webhook { input_type }
        | Trigger::Event { input_type, .. }
        | Trigger::Schedule { input_type, .. } => {
            if !declared.contains_key(input_type.as_str()) {
                return Err(error(
                    Span::default(),
                    "trigger.input_type",
                    "unknown",
                    "declared input type",
                ));
            }
        }
        Trigger::Manual => {}
    }
    if let Trigger::Schedule { cron, .. } = trigger {
        validate_cron(cron)?;
    }
    for grant in grants {
        for error in &grant.errors {
            validate_error(error, "grants.errors")?;
        }
        if grant.mutates && grant.deduplicates == Some(false) && grant.uncertain { /* uncertainty never authorizes retry; no extra grant rule here. */
        }
    }
    for flow in flows {
        if !valid_name(&flow.alias) || flow.deployment.is_empty() {
            return Err(error(
                Span::default(),
                "flows",
                "name",
                "Flow alias and deployment",
            ));
        }
    }
    for code in error_codes {
        validate_error(code, "error_codes")?;
    }
    for permission in &permissions.observe {
        let _ = permission;
    }
    if runtime == RuntimeProfile::Dag && redrive.times != 0 {
        return Err(error(
            Span::default(),
            "redrive.times",
            "runtime",
            "zero for DAG",
        ));
    }
    let _ = people;
    Ok(())
}

fn validate_cron(cron: &str) -> Result<(), Finding> {
    let fields: Vec<&str> = cron.split_whitespace().collect();
    if fields.len() != 5 {
        return Err(error(
            Span::default(),
            "trigger.cron",
            "cron",
            "five fields",
        ));
    }
    for (index, field) in fields.iter().enumerate() {
        let (low, high) = match index {
            0 => (0, 59),
            1 => (0, 59),
            2 => (1, 31),
            3 => (1, 12),
            _ => (0, 6),
        };
        if field.is_empty() || field.contains("..") || field.split(',').any(|part| part.is_empty())
        {
            return Err(error(
                Span::default(),
                "trigger.cron",
                "cron",
                "valid cron field",
            ));
        }
        for part in field.split(',') {
            let base = part.split('/').next().unwrap_or_default();
            if base == "*" {
                continue;
            }
            let bounds: Vec<&str> = base.split('-').collect();
            if bounds.len() > 2
                || bounds.iter().any(|number| {
                    number
                        .parse::<u64>()
                        .map_or(true, |number| number < low || number > high)
                })
            {
                return Err(error(
                    Span::default(),
                    "trigger.cron",
                    "cron",
                    "field range",
                ));
            }
        }
    }
    Ok(())
}

fn validate_error(code: &str, path: &str) -> Result<(), Finding> {
    const BUILTINS: &[&str] = &[
        "Timeout",
        "HbTimeout",
        "Socket",
        "Uncertain",
        "TaskFailed",
        "DataLimit",
        "ReaderFail",
        "WriterFail",
        "ExceedTol",
        "LoopLimit",
        "Unexpected",
        "ChildFailed",
        "ChildRefused",
    ];
    const FAULTS: &[&str] = &[
        "RunTimeout",
        "Cancelled",
        "Revoked",
        "BudgetSpent",
        "Indeterminate",
        "Diverged",
        "AssertFailed",
    ];
    if BUILTINS.contains(&code) || FAULTS.contains(&code) {
        return Err(error(
            Span::default(),
            path,
            "error",
            "host error codes must not repeat built-ins or faults",
        ));
    }
    if code.contains("..") {
        let mut bounds = code.split("..");
        let low = bounds.next().unwrap_or_default().parse::<u16>();
        let high = bounds.next().unwrap_or_default().parse::<u16>();
        if bounds.next().is_some()
            || low
                .as_ref()
                .map_or(true, |value| !(100..=599).contains(value))
            || high
                .as_ref()
                .map_or(true, |value| !(100..=599).contains(value))
            || matches!((&low, &high), (Ok(low), Ok(high)) if low > high)
        {
            return Err(error(
                Span::default(),
                path,
                "error",
                "HTTP status range 100..599",
            ));
        }
        return Ok(());
    }
    let mut chars = code.chars();
    let Some(first) = chars.next() else {
        return Err(error(Span::default(), path, "error", "error_code"));
    };
    if !(first.is_ascii_uppercase() || first.is_ascii_digit())
        || !chars.all(|ch| ch == '_' || ch.is_ascii_alphanumeric())
    {
        return Err(error(Span::default(), path, "error", "error_code"));
    }
    Ok(())
}

// Keep the location helper used by diagnostics and the JSON reader in one place.
#[allow(dead_code)]
fn location(source: &str, offset: usize) -> Span {
    at(source, offset)
}
