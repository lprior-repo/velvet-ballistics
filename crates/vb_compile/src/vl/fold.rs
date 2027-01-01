//! A closed CEL expression fragment over a finite domain. No runtime parsing or host callbacks.
use super::SOURCE_BYTES;
type Checked<T> = Result<T, &'static str>;
const HEAD: &str = concat!(
    "wf name=fold start=f\n",
    "node f kind=fold uses=[] sets=[]\n",
    "  fold items=in.rows max="
);
const END: &str = ")\n  ok succeed=res\n";
const HOST: Range = Range(0, 64);
const LIMIT: u32 = 1_000_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Range(pub(super) u8, pub(super) u8);
impl Range {
    pub(super) fn meet(self, rhs: Self) -> Option<Self> {
        let a = crate::lattice::Constraint::integer(i64::from(self.0), i64::from(self.1));
        let b = crate::lattice::Constraint::integer(i64::from(rhs.0), i64::from(rhs.1));
        let (lo, hi) = a.meet(&b).bounds()?;
        Some(Self(u8::try_from(lo).ok()?, u8::try_from(hi).ok()?))
    }
    fn contains(self, x: u8) -> bool {
        (self.0..=self.1).contains(&x)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FoldValue {
    Count(u32),
    Bool(bool),
}

#[derive(Clone, Copy)]
enum Reducer {
    Count,
    All,
    Any,
}

/// Checked right fold. All fields are private so unchecked bytes cannot create a plan.
pub struct Fold {
    domain: Range,
    max: usize,
    predicate: u128,
    reducer: Reducer,
}

fn number(s: &str) -> Checked<u32> {
    if (s.len() > 1 && s.starts_with('0')) || !s.bytes().all(|c| c.is_ascii_digit()) {
        return Err("E_DECIMAL");
    }
    s.parse().map_err(|_| "E_DECIMAL")
}
fn byte(s: &str) -> Checked<u8> {
    u8::try_from(number(s)?).map_err(|_| "E_DOMAIN")
}
fn range(s: &str) -> Checked<Range> {
    let (lo, hi) = s.split_once("..").ok_or("E_RANGE")?;
    let requested = Range(byte(lo)?, byte(hi)?);
    let effective = HOST.meet(requested).ok_or("E_BOTTOM")?;
    if effective != requested {
        return Err("E_WIDEN");
    }
    Ok(effective)
}

fn matches_op(x: u8, op: &str, k: u8) -> Checked<bool> {
    match op {
        "==" => Ok(x == k),
        "!=" => Ok(x != k),
        ">=" => Ok(x >= k),
        "<=" => Ok(x <= k),
        ">" => Ok(x > k),
        "<" => Ok(x < k),
        _ => Err("E_OPERATOR"),
    }
}

pub(super) fn predicate(s: &str) -> Checked<u128> {
    let body = s.strip_prefix('x').ok_or("E_BINDING")?;
    let pos = body
        .find(|ch: char| ch.is_ascii_digit())
        .ok_or("E_LITERAL")?;
    let (op, literal) = body.split_at(pos);
    let k = byte(literal)?;
    if !HOST.contains(k) {
        return Err("E_LITERAL");
    }
    let mut mask = 0;
    for x in HOST.0..=HOST.1 {
        if matches_op(x, op, k)? {
            mask |= 1u128 << x;
        }
    }
    Ok(mask)
}

fn reducer(s: &str) -> Checked<(Reducer, u128)> {
    let (signature, step) = s.split_once(" step=(").ok_or("E_STEP")?;
    let (kind, suffix) = match signature {
        "u32 seed=0" => (Reducer::Count, "?a+1:a"),
        "bool seed=true" => (Reducer::All, "&&a"),
        "bool seed=false" => (Reducer::Any, "||a"),
        _ => return Err("E_SEED"),
    };
    let condition = step.strip_suffix(suffix).ok_or("E_STEP_TYPE")?;
    Ok((kind, predicate(condition)?))
}

/// Compile a typed fold over the review result stream.
///
/// # Errors
/// Rejects invalid or widened constraints, undeclared operations and mismatched accumulator types.
pub fn compile_fold(source: &[u8]) -> Result<Fold, &'static str> {
    if source.len() > SOURCE_BYTES {
        return Err("E_SIZE");
    }
    let text = std::str::from_utf8(source).map_err(|_| "E_UTF8")?;
    let body = text
        .strip_prefix(HEAD)
        .and_then(|s| s.strip_suffix(END))
        .ok_or("E_FRAME")?;
    let (limit, rest) = body.split_once(" item=u8[").ok_or("E_ITEMS")?;
    let max = number(limit)?;
    crate::lattice::check_positive(max, LIMIT)?;
    let (bounds, step) = rest.split_once("] acc=").ok_or("E_TYPE")?;
    let domain = range(bounds)?;
    let (reducer, predicate) = reducer(step)?;
    let max = usize::try_from(max).map_err(|_| "E_LIMIT")?;
    Ok(Fold {
        domain,
        max,
        predicate,
        reducer,
    })
}

impl Fold {
    #[must_use]
    pub const fn max_items(&self) -> usize {
        self.max
    }

    /// Evaluate from the right with the identity fixed by the accumulator type.
    ///
    /// # Errors
    /// Returns no value on an invalid element, excessive item count or arithmetic failure.
    pub fn execute(&self, input: &[u8]) -> Result<FoldValue, &'static str> {
        if input.len() > self.max {
            return Err("E_ITEMS");
        }
        if input.iter().any(|x| !self.domain.contains(*x)) {
            return Err("E_DOMAIN");
        }
        let mut acc = match self.reducer {
            Reducer::Count => FoldValue::Count(0),
            Reducer::All => FoldValue::Bool(true),
            Reducer::Any => FoldValue::Bool(false),
        };
        for &x in input.iter().rev() {
            let hit = self.predicate & (1u128 << x) != 0;
            acc = match (self.reducer, acc) {
                (Reducer::Count, FoldValue::Count(n)) => {
                    FoldValue::Count(n.checked_add(u32::from(hit)).ok_or("E_OVERFLOW")?)
                }
                (Reducer::All, FoldValue::Bool(v)) => FoldValue::Bool(hit && v),
                (Reducer::Any, FoldValue::Bool(v)) => FoldValue::Bool(hit || v),
                _ => return Err("E_TYPE"),
            };
        }
        Ok(acc)
    }
}
