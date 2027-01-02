use crate::{
    ast::{Comment, Span},
    diag::{Code, Finding, Phase},
};

use super::{
    Source,
    lexer::{add, finding, size, sorted, syntax},
};

const MAX_SOURCE_BYTES: usize = 1_048_576;
const MAX_LINE_BYTES: usize = 256;
const MAX_FINDINGS: usize = 64;

pub(crate) fn frame_impl(bytes: &[u8]) -> Phase<Source> {
    let mut findings = Vec::new();
    if bytes.len() > MAX_SOURCE_BYTES {
        findings.push(size(
            Span { line: 1, column: 1 },
            "source is at most 1048576 bytes",
        ));
        return Err(findings);
    }
    let text = match std::str::from_utf8(bytes) {
        Ok(text) => text,
        Err(error) => {
            let (line, column) = position(bytes, error.valid_up_to());
            findings.push(finding(
                Code::Utf8,
                Span { line, column },
                "-",
                "source is UTF-8 without a byte order mark",
                "valid UTF-8",
            ));
            return Err(findings);
        }
    };
    if text.starts_with('\u{feff}') {
        findings.push(finding(
            Code::Utf8,
            Span { line: 1, column: 1 },
            "-",
            "no byte order mark",
            "UTF-8 without BOM",
        ));
    }

    let mut canonical = String::with_capacity(text.len());
    let mut comments = Vec::new();
    for (index, line) in text.split_inclusive('\n').enumerate() {
        let line_number = u32::try_from(index).unwrap_or(u32::MAX).saturating_add(1);
        let content = line.strip_suffix('\n').unwrap_or(line);
        if line.len() > MAX_LINE_BYTES {
            add(
                &mut findings,
                size(
                    Span {
                        line: line_number,
                        column: 1,
                    },
                    "line including LF is at most 256 bytes",
                ),
            );
        }
        for (offset, ch) in content.char_indices() {
            if ch <= '\u{1f}' || ch == '\u{7f}' {
                let column = u32::try_from(offset).unwrap_or(u32::MAX).saturating_add(1);
                add(
                    &mut findings,
                    syntax(
                        Span {
                            line: line_number,
                            column,
                        },
                        "control characters are forbidden outside escapes",
                    ),
                );
            }
        }

        if content.starts_with("//") {
            if line_number == 1 {
                add(
                    &mut findings,
                    syntax(Span { line: 1, column: 1 }, "header is the first line"),
                );
            }
            let comment = content.strip_prefix("//").unwrap_or(content);
            if has_debt_marker(comment) {
                add(
                    &mut findings,
                    finding(
                        Code::Debt,
                        Span {
                            line: line_number,
                            column: 1,
                        },
                        "comment",
                        "unfinished work marker",
                        "comment contains no debt marker",
                    ),
                );
            }
            comments.push(Comment {
                line: line_number,
                text: comment.to_owned(),
            });
            continue;
        }
        if let Some(offset) = content.find("//") {
            let column = u32::try_from(offset).unwrap_or(u32::MAX).saturating_add(1);
            add(
                &mut findings,
                syntax(
                    Span {
                        line: line_number,
                        column,
                    },
                    "comment is a whole line beginning in column one",
                ),
            );
        }
        canonical.push_str(line);
    }

    check_edition(text, &mut findings);
    if findings.is_empty() {
        Ok(Source {
            text: canonical,
            comments,
        })
    } else {
        sorted(&mut findings);
        findings.truncate(MAX_FINDINGS);
        Err(findings)
    }
}

fn has_debt_marker(comment: &str) -> bool {
    comment
        .split(|ch: char| !(ch.is_ascii_alphanumeric() || ch == '_'))
        .any(|word| matches!(word, "TODO" | "FIXME" | "HACK" | "XXX"))
}

fn check_edition(text: &str, findings: &mut Vec<Finding>) {
    let Some(header) = text.split_inclusive('\n').next() else {
        findings.push(syntax(Span { line: 1, column: 1 }, "header is present"));
        return;
    };
    let Some(start) = header.find("edition=") else {
        findings.push(finding(
            Code::Profile,
            Span { line: 1, column: 1 },
            "edition",
            "edition is exactly 1.6",
            "1.6",
        ));
        return;
    };
    let value = header
        .get(start.saturating_add("edition=".len())..)
        .and_then(|rest| rest.split([' ', '\n']).next())
        .unwrap_or("");
    if value != "1.6" {
        let column = u32::try_from(start).unwrap_or(u32::MAX).saturating_add(1);
        findings.push(finding(
            Code::Profile,
            Span { line: 1, column },
            "edition",
            "edition is exactly 1.6",
            "1.6",
        ));
    }
}

fn position(bytes: &[u8], offset: usize) -> (u32, u32) {
    let mut line = 1_u32;
    let mut column = 1_u32;
    for byte in bytes.iter().take(offset) {
        if *byte == b'\n' {
            line = line.saturating_add(1);
            column = 1;
        } else {
            column = column.saturating_add(1);
        }
    }
    (line, column)
}

#[cfg(test)]
mod tests {
    use super::*;

    const HEADER: &str =
        "wf v=1 edition=1.6 name=demo runtime=workflow to=1s max_bytes=1024 root=main\n";

    #[test]
    fn accepts_loose_layout_and_strips_comments() {
        let input = format!("{HEADER}// explanation\n\ntrigger kind=manual  \n");
        let Ok(source) = frame_impl(input.as_bytes()) else {
            assert!(false, "valid framing refused");
            return;
        };
        assert_eq!(source.text, format!("{HEADER}\ntrigger kind=manual  \n"));
        assert_eq!(source.comments.first().map(|comment| comment.line), Some(2));
    }

    #[test]
    fn refuses_limits_encoding_controls_comments_and_debt() {
        assert!(frame_impl(&vec![b' '; MAX_SOURCE_BYTES.saturating_add(1)]).is_err());
        assert!(frame_impl(&[0xff]).is_err());
        assert!(frame_impl(format!("{HEADER}// TODO: finish\n").as_bytes()).is_err());
        assert!(frame_impl(format!("{HEADER}  // indented\n").as_bytes()).is_err());
        assert!(frame_impl(format!("{HEADER}\t\n").as_bytes()).is_err());
        assert!(frame_impl(format!("{}\n", "x".repeat(MAX_LINE_BYTES)).as_bytes()).is_err());
        assert!(frame_impl(b"\xef\xbb\xbf").is_err());
    }

    #[test]
    fn refuses_wrong_or_missing_edition() {
        let wrong = HEADER.replacen("edition=1.6", "edition=1.5", 1);
        let errors = frame_impl(wrong.as_bytes());
        assert!(
            errors.is_err_and(|findings| findings
                .iter()
                .any(|finding| finding.code == Code::Profile))
        );
        assert!(frame_impl(b"trigger kind=manual\n").is_err());
    }
}
