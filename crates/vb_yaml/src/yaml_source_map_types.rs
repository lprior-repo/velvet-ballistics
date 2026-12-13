#![forbid(unsafe_code)]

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

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SemanticSourceMap {
    spans: Vec<(String, SourceSpan)>,
}

impl SemanticSourceMap {
    pub(crate) fn push(&mut self, path: String, span: SourceSpan) {
        self.spans.push((path, span));
    }

    #[must_use]
    pub fn span_for_path(&self, path: &str) -> Option<SourceSpan> {
        self.spans
            .iter()
            .find_map(|(candidate, span)| if candidate == path { Some(*span) } else { None })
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
