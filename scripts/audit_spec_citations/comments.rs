//! The comment text of every line, with each way to cite a line written as `file.rs:1-3`.
use super::extract::is_comment_line;

/// Other ways to write the colon between a file and its lines.
const COLONS: &[&str] = &[
    "#L",
    ", line ",
    " line ",
    ", lines ",
    " lines ",
    " at line ",
];

pub fn comment_lines(lines: &[String]) -> Vec<String> {
    let mut depth = 0usize;
    let texts = lines.iter().map(|line| {
        let whole = is_comment_line(line) && depth == 0;
        if whole {
            line.clone()
        } else {
            comment_in(line, &mut depth)
        }
    });
    texts.map(|text| with_colons(&text)).collect()
}

/// What stands behind `//` or between `/*` and `*/`. `depth` counts the blocks still open.
fn comment_in(line: &str, depth: &mut usize) -> String {
    let mut out = String::new();
    let mut quoted = false;
    let mut characters = line.chars().peekable();
    while let Some(character) = characters.next() {
        match (character, characters.peek().copied()) {
            ('/', Some('*')) if !quoted => {
                characters.next();
                *depth = depth.saturating_add(1);
                out.push(' ');
            }
            ('*', Some('/')) if *depth > 0 => {
                characters.next();
                *depth = depth.saturating_sub(1);
                out.push(' ');
            }
            _ if *depth > 0 => out.push(character),
            ('/', Some('/')) if !quoted => {
                characters.next();
                out.extend(characters.by_ref());
            }
            ('\\', Some(_)) if quoted => {
                characters.next();
            }
            // A quote in single quotes is a character and opens no string.
            ('\'', Some('"')) if !quoted => {
                characters.next();
            }
            ('"', _) => quoted = !quoted,
            _ => {}
        }
    }
    out
}

fn with_colons(text: &str) -> String {
    let mut parts = text.split(".rs");
    let mut out = parts.next().unwrap_or_default().to_owned();
    for part in parts {
        out.push_str(".rs");
        let numbers = COLONS
            .iter()
            .find_map(|colon| part.strip_prefix(colon))
            .filter(|rest| rest.starts_with(|first: char| first.is_ascii_digit()));
        match numbers {
            Some(rest) => {
                out.push(':');
                out.push_str(&rest.replacen("-L", "-", 1));
            }
            None => out.push_str(part),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::comment_lines;

    fn texts(source: &str) -> Vec<String> {
        let lines = source.lines().map(str::to_owned).collect::<Vec<_>>();
        let texts = comment_lines(&lines);
        texts.iter().map(|text| text.trim().to_owned()).collect()
    }

    #[test]
    fn every_kind_of_comment_is_read_and_no_code() {
        assert_eq!(
            texts(
                "/* a.rs:1\n b.rs:2 */ c.rs:3\nlet x = \"d.rs:4 // e.rs:5\"; // f.rs:6\nlet q = '\"'; // g.rs:7"
            ),
            ["a.rs:1", "b.rs:2", "f.rs:6", "g.rs:7"]
        );
    }

    #[test]
    fn every_way_to_name_a_line_is_a_citation() {
        assert_eq!(
            texts("// a.rs#L1-L3\n// a.rs line 12\n// a.rs, lines 1-3 b.rs#L2\n// a.rs lines up"),
            [
                "// a.rs:1-3",
                "// a.rs:12",
                "// a.rs:1-3 b.rs:2",
                "// a.rs lines up"
            ]
        );
    }
}
