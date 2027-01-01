//! Flow values at the boundary of a run: a closed JSON document in, one out.
use super::error::{Check, FlowError, type_name};
use super::types::{fold, parts};
use core::fmt;
use std::collections::BTreeMap;
use vb_core::ids::SymbolId;
use vb_core::value_store::{ObjectField, ValueStore};
use vb_core::{CoreError, SlotValue};
use velvet_compiler::{Json, Ty};

/// A result that a finished run returned, checked against its declared type.
#[derive(Debug, Clone, PartialEq)]
pub enum FlowValue {
    /// Flow's unit and null. Their type tells them apart.
    Null,
    Bool(bool),
    Int(i64),
    Float(f64),
    Text(String),
    List(Vec<FlowValue>),
    Record(Vec<(String, FlowValue)>),
}

fn bad_input(path: &str, ty: &Ty) -> FlowError {
    let expected = match ty {
        Ty::Int(low, high) => format!("an int in {low}..{high}"),
        Ty::Text(low, high) => format!("a text of {low}..{high} bytes"),
        Ty::Exact(truth) => format!("the value {truth}"),
        Ty::Labels(labels) => format!("one of {}", labels.join(", ")),
        Ty::List(low, high, _) => format!("a list of {low}..{high} items"),
        Ty::Record(fields) => {
            let names: Vec<_> = fields.keys().map(String::as_str).collect();
            format!("a record with exactly the fields {}", names.join(", "))
        }
        _ => type_name(ty).to_owned(),
    };
    FlowError::Input {
        path: path.to_owned(),
        expected,
    }
}

fn store_error(error: &CoreError) -> FlowError {
    FlowError::Input {
        path: "in".into(),
        expected: format!("a value that one run can hold ({error})"),
    }
}

/// Stores input values. Equal texts share one entry, as the runtime compares entries.
pub(super) struct InputStore {
    pub(super) store: ValueStore,
    texts: BTreeMap<String, SymbolId>,
}

#[derive(Clone)]
struct Item<'a> {
    ty: &'a Ty,
    json: &'a Json,
    path: String,
}

impl InputStore {
    /// `store` already holds the texts of the plan.
    pub(super) fn new(store: ValueStore, texts: &[Box<str>]) -> Check<Self> {
        let mut known = BTreeMap::new();
        for (index, text) in texts.iter().enumerate() {
            let index = u32::try_from(index).map_err(|_| FlowError::Limit("texts"))?;
            known.insert(text.to_string(), SymbolId::new(index));
        }
        Ok(Self {
            store,
            texts: known,
        })
    }

    fn text(&mut self, text: &str) -> Result<SymbolId, CoreError> {
        if let Some(id) = self.texts.get(text) {
            return Ok(*id);
        }
        let id = self.store.insert_symbol(text)?;
        self.texts.insert(text.to_owned(), id);
        Ok(id)
    }

    pub(super) fn insert(&mut self, ty: &Ty, json: &Json) -> Check<SlotValue> {
        let root = Item {
            ty,
            json,
            path: "in".into(),
        };
        let value = fold(root, members, |item, inner| {
            let stored = self.leaf_or_group(&item, inner);
            stored.map_err(|error| store_error(&error))
        })?;
        value.ok_or(FlowError::Limit("input"))
    }

    fn leaf_or_group(
        &mut self,
        item: &Item<'_>,
        inner: Vec<SlotValue>,
    ) -> Result<SlotValue, CoreError> {
        match (item.ty, item.json) {
            (_, Json::Int(number)) => Ok(SlotValue::I64(*number)),
            (_, Json::Bool(truth)) => Ok(SlotValue::Bool(*truth)),
            (_, Json::Text(text)) => self.text(text).map(SlotValue::Symbol),
            (Ty::Record(fields), _) => {
                let mut stored = Vec::with_capacity(inner.len());
                for (name, value) in fields.keys().zip(inner) {
                    stored.push(ObjectField::clean(self.text(name)?, value));
                }
                let object = self.store.insert_object(stored.into_boxed_slice())?;
                Ok(SlotValue::Object(object))
            }
            (Ty::List(..), _) => {
                let list = self.store.insert_list(inner.into_boxed_slice())?;
                Ok(SlotValue::List(list))
            }
            _ => Ok(SlotValue::Null),
        }
    }
}

fn in_range(size: usize, low: i64, high: i64) -> bool {
    i64::try_from(size).is_ok_and(|size| low <= size && size <= high)
}

/// Check one input value against its type, and name the values inside it.
fn members<'a>(item: &Item<'a>) -> Check<Vec<Item<'a>>> {
    let (ty, path) = (item.ty, &item.path);
    let fits = match (ty, item.json) {
        (Ty::Int(low, high), Json::Int(number)) => low <= number && number <= high,
        (Ty::Bool, Json::Bool(_)) | (Ty::Unit | Ty::Null, Json::Null) => true,
        (Ty::Exact(expected), Json::Bool(truth)) => expected == truth,
        (Ty::Text(low, high), Json::Text(text)) => in_range(text.len(), *low, *high),
        (Ty::Labels(labels), Json::Text(text)) => labels.contains(text),
        (Ty::List(low, high, of), Json::Array(items)) if in_range(items.len(), *low, *high) => {
            let member = |(index, json)| Item {
                ty: of,
                json,
                path: format!("{path}[{index}]"),
            };
            return Ok(items.iter().enumerate().map(member).collect());
        }
        (Ty::Record(fields), Json::Object(given, _)) if fields.keys().eq(given.keys()) => {
            let member = |((name, ty), json)| Item {
                ty,
                json,
                path: format!("{path}.{name}"),
            };
            return Ok(fields.iter().zip(given.values()).map(member).collect());
        }
        _ => false,
    };
    if fits {
        Ok(Vec::new())
    } else {
        Err(bad_input(path, ty))
    }
}

/// Read a result out of the store of its finished run.
pub(super) fn read(ty: &Ty, value: SlotValue, store: &ValueStore) -> Check<FlowValue> {
    let result = fold(
        (ty, value),
        |(ty, value)| inner_values(ty, *value, store),
        |(ty, value), inner| group(ty, value, inner, store),
    )?;
    result.ok_or_else(|| wrong(ty))
}

fn wrong(ty: &Ty) -> FlowError {
    FlowError::Result(type_name(ty).to_owned())
}

fn inner_values<'a>(
    ty: &'a Ty,
    value: SlotValue,
    store: &ValueStore,
) -> Check<Vec<(&'a Ty, SlotValue)>> {
    match (ty, value) {
        (Ty::List(_, _, item), SlotValue::List(id)) => {
            let items = store.list(id).map_err(|_| wrong(ty))?;
            Ok(items.iter().map(|value| (&**item, *value)).collect())
        }
        (Ty::Record(fields), SlotValue::Object(id)) => {
            let stored = store.object(id).map_err(|_| wrong(ty))?;
            if stored.len() != fields.len() {
                return Err(wrong(ty));
            }
            let mut inner = Vec::with_capacity(fields.len());
            for (name, ty) in fields.keys().zip(parts(ty)) {
                let held = stored
                    .iter()
                    .find(|field| store.symbol(field.key) == Ok(name.as_str()));
                inner.push((ty, held.ok_or_else(|| wrong(ty))?.value));
            }
            Ok(inner)
        }
        _ => Ok(Vec::new()),
    }
}

fn group(ty: &Ty, value: SlotValue, inner: Vec<FlowValue>, store: &ValueStore) -> Check<FlowValue> {
    let (result, fits) = match (ty, value) {
        (Ty::Int(low, high), SlotValue::I64(number)) => {
            let fits = *low <= number && number <= *high;
            (FlowValue::Int(number), fits)
        }
        (Ty::Bool, SlotValue::Bool(truth)) => (FlowValue::Bool(truth), true),
        (Ty::Exact(expected), SlotValue::Bool(truth)) => {
            (FlowValue::Bool(truth), truth == *expected)
        }
        (Ty::Float, SlotValue::F64(number)) => (FlowValue::Float(number.get()), true),
        (Ty::Unit | Ty::Null, SlotValue::Null) => (FlowValue::Null, true),
        (Ty::Text(low, high), SlotValue::Symbol(id)) => {
            let text = store.symbol(id).map_err(|_| wrong(ty))?;
            let fits = in_range(text.len(), *low, *high);
            (FlowValue::Text(text.to_owned()), fits)
        }
        (Ty::Labels(labels), SlotValue::Symbol(id)) => {
            let text = store.symbol(id).map_err(|_| wrong(ty))?.to_owned();
            let fits = labels.contains(&text);
            (FlowValue::Text(text), fits)
        }
        (Ty::List(low, high, _), SlotValue::List(_)) => {
            let fits = in_range(inner.len(), *low, *high);
            (FlowValue::List(inner), fits)
        }
        (Ty::Record(fields), SlotValue::Object(_)) => {
            let names = fields.keys().cloned();
            (FlowValue::Record(names.zip(inner).collect()), true)
        }
        _ => return Err(wrong(ty)),
    };
    if fits { Ok(result) } else { Err(wrong(ty)) }
}

enum Piece<'a> {
    Value(&'a FlowValue),
    Mark(&'static str),
    Key(&'a str),
}

/// One line of JSON. Record fields keep the order of their type.
impl fmt::Display for FlowValue {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut pending = vec![Piece::Value(self)];
        while let Some(piece) = pending.pop() {
            match piece {
                Piece::Mark(mark) => out.write_str(mark)?,
                Piece::Key(key) => write!(out, "\"{key}\":")?,
                Piece::Value(Self::Null) => out.write_str("null")?,
                Piece::Value(Self::Bool(truth)) => write!(out, "{truth}")?,
                Piece::Value(Self::Int(number)) => write!(out, "{number}")?,
                Piece::Value(Self::Float(number)) => write!(out, "{number:?}")?,
                Piece::Value(Self::Text(text)) => quote(out, text)?,
                Piece::Value(Self::List(items)) => {
                    out.write_str("[")?;
                    pending.push(Piece::Mark("]"));
                    for (index, item) in items.iter().enumerate().rev() {
                        pending.push(Piece::Value(item));
                        pending.push(Piece::Mark(if index == 0 { "" } else { "," }));
                    }
                }
                Piece::Value(Self::Record(fields)) => {
                    out.write_str("{")?;
                    pending.push(Piece::Mark("}"));
                    for (index, (key, item)) in fields.iter().enumerate().rev() {
                        pending.extend([Piece::Value(item), Piece::Key(key)]);
                        pending.push(Piece::Mark(if index == 0 { "" } else { "," }));
                    }
                }
            }
        }
        Ok(())
    }
}

fn quote(out: &mut fmt::Formatter<'_>, text: &str) -> fmt::Result {
    out.write_str("\"")?;
    for c in text.chars() {
        match c {
            '"' => out.write_str("\\\"")?,
            '\\' => out.write_str("\\\\")?,
            '\n' => out.write_str("\\n")?,
            '\r' => out.write_str("\\r")?,
            '\t' => out.write_str("\\t")?,
            c if c.is_control() => write!(out, "\\u{:04x}", u32::from(c))?,
            c => write!(out, "{c}")?,
        }
    }
    out.write_str("\"")
}
