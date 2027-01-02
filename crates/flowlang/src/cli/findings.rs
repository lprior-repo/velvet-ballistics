//! Deterministic JSON Lines rendering of "Diagnostics".

use std::fmt::Write as _;

use crate::diag::Finding;

pub(crate) const MAX_FINDINGS: usize = 64;
pub(crate) const MAX_LINE_BYTES: usize = 1_024;

/// Sort by source position then code and emit at most 64 complete ASCII JSON lines.
///
/// Returns `None` if any finding cannot be represented within the specified line limit.
#[must_use]
pub(crate) fn render(findings: &[Finding]) -> Option<String> {
    let mut ordered: Vec<&Finding> = findings.iter().collect();
    ordered.sort_by(|left, right| {
        left.span
            .cmp(&right.span)
            .then_with(|| left.code.cmp(&right.code))
    });
    let mut output = String::new();
    for finding in ordered.into_iter().take(MAX_FINDINGS) {
        let line = one(finding)?;
        if line.len() > MAX_LINE_BYTES || !line.is_ascii() {
            return None;
        }
        output.push_str(&line);
        output.push('\n');
    }
    Some(output)
}

fn one(finding: &Finding) -> Option<String> {
    let mut line = String::from("{\"edition\":\"1.6\",\"code\":\"");
    line.push_str(finding.code.name());
    line.push_str("\",\"at\":\"");
    push_json_string(&mut line, &finding.at)?;
    write!(
        line,
        "\",\"line\":{},\"column\":{},\"field\":\"",
        finding.span.line, finding.span.column
    )
    .ok()?;
    push_json_string(&mut line, &finding.field)?;
    line.push_str("\",\"rule\":\"");
    push_json_string(&mut line, &finding.rule)?;
    line.push_str("\",\"need\":\"");
    push_json_string(&mut line, &finding.need)?;
    line.push_str("\",\"fix\":\"");
    line.push_str(finding.code.fix());
    line.push_str("\"}");
    Some(line)
}

fn push_json_string(output: &mut String, text: &str) -> Option<()> {
    for character in text.chars() {
        match character {
            '"' => output.push_str("\\\""),
            '\\' => output.push_str("\\\\"),
            '\u{08}' => output.push_str("\\b"),
            '\u{0c}' => output.push_str("\\f"),
            '\n' => output.push_str("\\n"),
            '\r' => output.push_str("\\r"),
            '\t' => output.push_str("\\t"),
            c if c <= '\u{1f}' || c == '\u{7f}' => {
                write!(output, "\\u{:04x}", u32::from(c)).ok()?;
            }
            c if !c.is_ascii() => {
                let mut units = [0_u16; 2];
                for unit in c.encode_utf16(&mut units) {
                    write!(output, "\\u{unit:04x}").ok()?;
                }
            }
            c => output.push(c),
        }
    }
    Some(())
}

#[cfg(test)]
mod tests {
    use crate::{
        ast::Span,
        diag::{Code, Finding},
    };

    use super::{MAX_FINDINGS, render};

    fn finding(code: Code, line: u32) -> Finding {
        Finding::new(code, Span { line, column: 1 })
    }

    #[test]
    fn renders_the_spec_example_with_every_key_in_order() {
        let mut finding = Finding::new(
            Code::DivZero,
            Span {
                line: 12,
                column: 34,
            },
        );
        finding.at = "main.calculate".to_owned();
        finding.field = "out".to_owned();
        finding.rule = "divisor".to_owned();
        finding.need = "in.divisor!=0".to_owned();
        assert_eq!(
            render(&[finding]).as_deref(),
            Some(
                "{\"edition\":\"1.6\",\"code\":\"E_DIV_ZERO\",\"at\":\"main.calculate\",\"line\":12,\"column\":34,\"field\":\"out\",\"rule\":\"divisor\",\"need\":\"in.divisor!=0\",\"fix\":\"add_guard\"}\n"
            )
        );
    }

    #[test]
    fn sorts_by_position_then_code_and_caps_at_sixty_four() {
        let mut findings = vec![finding(Code::Syntax, 2), finding(Code::Utf8, 1)];
        findings.extend((0..MAX_FINDINGS).map(|_| finding(Code::Size, 3)));
        let output = render(&findings).unwrap_or_default();
        assert_eq!(output.lines().count(), MAX_FINDINGS);
        assert!(output.starts_with("{\"edition\":\"1.6\",\"code\":\"E_UTF8\""));
        assert!(
            output
                .lines()
                .nth(1)
                .is_some_and(|line| line.contains("E_SYNTAX"))
        );
    }

    #[test]
    fn escapes_controls_and_non_ascii_without_source_literal_leaks() {
        let mut finding = finding(Code::Syntax, 1);
        finding.at = "main.\"state\"\\\n\u{1f}é".to_owned();
        let output = render(&[finding]).unwrap_or_default();
        assert!(output.is_ascii());
        assert!(output.contains("main.\\\"state\\\"\\\\\\n\\u001f\\u00e9"));
    }

    #[test]
    fn refuses_an_oversized_line_instead_of_truncating_json() {
        let mut finding = finding(Code::Syntax, 1);
        finding.need = "x".repeat(1_024);
        assert_eq!(render(&[finding]), None);
    }
}
