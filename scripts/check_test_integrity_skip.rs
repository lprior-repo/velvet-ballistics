use super::check_test_integrity_assertions::scopes;
use super::check_test_integrity_paths::{has_ignore_or_skip, is_behavior_test_path, is_test_path};

/// Answers whether the added line with this number switches a test off.
pub(crate) struct SkipRule {
    whole_file: bool,
    ignore_lines: Vec<usize>,
    pub(crate) attribute_only: bool,
    test_lines: Vec<std::ops::RangeInclusive<usize>>,
}

impl SkipRule {
    pub(crate) fn new(path: &str, text: &str) -> Self {
        let line = |offset: usize| {
            text.get(..offset)
                .map_or(1, |head| head.matches('\n').count().saturating_add(1))
        };
        let test_lines = scopes(path, text)
            .into_iter()
            .map(|scope| line(scope.start)..=line(scope.end))
            .collect();
        let whole_file = is_behavior_test_path(path);
        let ignore_lines = super::check_test_ownership::lexer_tokens(text)
            .windows(3)
            .filter(|tokens| {
                super::check_test_integrity_assertions::starts(tokens, &["#", "[", "ignore"])
            })
            .filter_map(|tokens| tokens.last().map(|token| line(token.start)))
            .collect();
        Self {
            ignore_lines,
            whole_file,
            attribute_only: !whole_file && is_test_path(path),
            test_lines,
        }
    }

    pub(crate) fn covers(&self, line: usize) -> bool {
        self.whole_file || self.test_lines.iter().any(|lines| lines.contains(&line))
    }

    pub(crate) fn skips(&self, line: usize, text: &str) -> bool {
        if self.attribute_only {
            return text.contains("#[ignore");
        }
        self.covers(line) && (has_ignore_or_skip(text) || self.ignore_lines.contains(&line))
    }
}

pub(crate) fn hunk_start(header: &str) -> Option<usize> {
    let added = header
        .split_whitespace()
        .find_map(|word| word.strip_prefix('+'))?;
    added.split(',').next()?.parse().ok()
}
