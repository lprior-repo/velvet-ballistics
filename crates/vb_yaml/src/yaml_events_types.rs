#![forbid(unsafe_code)]

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum ScalarStyle {
    Plain,
    SingleQuoted,
    DoubleQuoted,
    Literal,
    Folded,
}

impl ScalarStyle {
    pub(crate) fn from_parser(style: saphyr_parser::ScalarStyle) -> Self {
        match style {
            saphyr_parser::ScalarStyle::Plain => Self::Plain,
            saphyr_parser::ScalarStyle::SingleQuoted => Self::SingleQuoted,
            saphyr_parser::ScalarStyle::DoubleQuoted => Self::DoubleQuoted,
            saphyr_parser::ScalarStyle::Literal => Self::Literal,
            saphyr_parser::ScalarStyle::Folded => Self::Folded,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EventSpan {
    pub start: usize,
    pub end: usize,
    pub line: usize,
    pub column: usize,
    pub end_line: usize,
    pub end_column: usize,
}

impl EventSpan {
    pub(crate) fn from_parser_span(span: saphyr_parser::Span) -> Self {
        Self {
            start: span.start.index(),
            end: span.end.index(),
            line: span.start.line(),
            column: span.start.col(),
            end_line: span.end.line(),
            end_column: span.end.col(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum YamlEvent {
    StreamStart {
        span: EventSpan,
    },
    StreamEnd {
        span: EventSpan,
    },
    DocumentStart {
        explicit: bool,
        span: EventSpan,
    },
    DocumentEnd {
        span: EventSpan,
    },
    Alias {
        anchor_id: usize,
        span: EventSpan,
    },
    Scalar {
        value: Box<str>,
        style: ScalarStyle,
        anchor_id: usize,
        tag: Option<Box<str>>,
        span: EventSpan,
    },
    SequenceStart {
        anchor_id: usize,
        tag: Option<Box<str>>,
        span: EventSpan,
    },
    SequenceEnd {
        span: EventSpan,
    },
    MappingStart {
        anchor_id: usize,
        tag: Option<Box<str>>,
        span: EventSpan,
    },
    MappingEnd {
        span: EventSpan,
    },
}

impl YamlEvent {
    #[must_use]
    pub fn span(&self) -> EventSpan {
        match self {
            Self::StreamStart { span }
            | Self::StreamEnd { span }
            | Self::DocumentStart { span, .. }
            | Self::DocumentEnd { span }
            | Self::Alias { span, .. }
            | Self::Scalar { span, .. }
            | Self::SequenceStart { span, .. }
            | Self::SequenceEnd { span }
            | Self::MappingStart { span, .. }
            | Self::MappingEnd { span } => *span,
        }
    }

    #[must_use]
    pub fn anchor_id(&self) -> usize {
        match self {
            Self::Scalar { anchor_id, .. }
            | Self::SequenceStart { anchor_id, .. }
            | Self::MappingStart { anchor_id, .. }
            | Self::Alias { anchor_id, .. } => *anchor_id,
            _ => 0,
        }
    }

    #[must_use]
    pub fn tag(&self) -> Option<&str> {
        match self {
            Self::Scalar { tag, .. }
            | Self::SequenceStart { tag, .. }
            | Self::MappingStart { tag, .. } => tag.as_deref(),
            _ => None,
        }
    }

    #[must_use]
    pub fn is_document_start(&self) -> bool {
        matches!(self, Self::DocumentStart { .. })
    }

    #[must_use]
    pub fn is_alias(&self) -> bool {
        matches!(self, Self::Alias { .. })
    }

    #[must_use]
    pub fn as_scalar(&self) -> Option<&str> {
        match self {
            Self::Scalar { value, .. } => Some(value.as_ref()),
            _ => None,
        }
    }
}
