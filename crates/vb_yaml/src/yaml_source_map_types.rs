#![forbid(unsafe_code)]

use std::collections::HashMap;

/// Half-open UTF-8 byte range in BOM-stripped input. Lines are one-based;
/// columns are zero-based Unicode scalar counts from the parser.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SourceSpan {
    pub start_offset: usize,
    pub end_offset: usize,
    pub start_line: usize,
    pub start_col: usize,
    pub end_line: usize,
    pub end_col: usize,
}

impl SourceSpan {
    #[must_use]
    pub const fn new(
        start_offset: usize,
        end_offset: usize,
        start_line: usize,
        start_col: usize,
        end_line: usize,
        end_col: usize,
    ) -> Self {
        Self {
            start_offset,
            end_offset,
            start_line,
            start_col,
            end_line,
            end_col,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PathPart<'a> {
    Key(&'a str),
    Index(usize),
}

// Node zero is the root. Each edge stores only its immediate component,
// so a large ancestor key is never copied into all its descendants.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SemanticSourceMap {
    spans: Vec<SourceSpan>,
    keys: HashMap<usize, HashMap<Box<str>, usize>>,
    indices: HashMap<(usize, usize), usize>,
}

impl SemanticSourceMap {
    pub(super) fn push(&mut self, span: SourceSpan) -> usize {
        let id = self.spans.len();
        self.spans.push(span);
        id
    }

    pub(super) fn push_key(&mut self, parent: usize, key: Box<str>, span: SourceSpan) -> usize {
        let id = self.push(span);
        self.keys.entry(parent).or_default().insert(key, id);
        id
    }

    pub(super) fn push_index(&mut self, parent: usize, index: usize, span: SourceSpan) -> usize {
        let id = self.push(span);
        self.indices.insert((parent, index), id);
        id
    }

    pub(super) fn child(&self, parent: usize, part: PathPart<'_>) -> Option<usize> {
        match part {
            PathPart::Key(key) => self.keys.get(&parent)?.get(key).copied(),
            PathPart::Index(index) => self.indices.get(&(parent, index)).copied(),
        }
    }

    /// Unambiguous lookup for keys containing literal dots or brackets.
    #[must_use]
    pub fn span_for_parts(&self, parts: &[PathPart<'_>]) -> Option<SourceSpan> {
        let node = parts
            .iter()
            .try_fold(0, |parent, part| self.child(parent, *part))?;
        self.spans.get(node).copied()
    }

    /// Resolve the conventional `$.key[0]` notation by components.
    #[must_use]
    pub fn span_for_path(&self, path: &str) -> Option<SourceSpan> {
        let mut rest = path.strip_prefix('$')?;
        let mut node = 0;
        while !rest.is_empty() {
            if let Some(key) = rest.strip_prefix('.') {
                let (name, tail) = key.split_at(key.find(['.', '[']).unwrap_or(key.len()));
                node = self.child(node, PathPart::Key(name))?;
                rest = tail;
            } else {
                let (digits, tail) = rest.strip_prefix('[')?.split_once(']')?;
                if !digits.bytes().all(|b| b.is_ascii_digit())
                    || (digits.len() > 1 && digits.starts_with('0'))
                {
                    return None;
                }
                node = self.child(node, PathPart::Index(digits.parse().ok()?))?;
                rest = tail;
            }
        }
        self.spans.get(node).copied()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceMap {
    pub(crate) spans: Vec<SourceSpan>,
}

impl SourceMap {
    #[must_use]
    pub fn new() -> Self {
        Self { spans: Vec::new() }
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.spans.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.spans.is_empty()
    }

    #[must_use]
    pub fn span_for_node(&self, node_index: u32) -> Option<SourceSpan> {
        usize::try_from(node_index)
            .ok()
            .and_then(|i| self.spans.get(i).copied())
    }

    pub fn iter(&self) -> impl Iterator<Item = (u32, SourceSpan)> + '_ {
        self.spans
            .iter()
            .enumerate()
            .filter_map(|(i, span)| match u32::try_from(i) {
                Ok(index) => Some((index, *span)),
                Err(_) => None,
            })
    }
}

impl Default for SourceMap {
    fn default() -> Self {
        Self::new()
    }
}
