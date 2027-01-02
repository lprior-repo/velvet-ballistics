//! Assertion count output, ruling 11 of the build guide.

use std::fmt::Write as _;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct GraphCounts {
    pub(crate) graph: String,
    pub(crate) states: u64,
    pub(crate) requires: u64,
    pub(crate) ensures: u64,
    pub(crate) expect: u64,
    /// The `assert` claim, including `never`.
    pub(crate) assert: u64,
}

/// One compact JSON line. The phase supplies graphs already in canonical order.
#[must_use]
pub(crate) fn render(graphs: &[GraphCounts]) -> String {
    let mut output = String::from("{\"counts\":[");
    for (index, graph) in graphs.iter().enumerate() {
        if index != 0 {
            output.push(',');
        }
        output.push_str("{\"graph\":\"");
        push_string(&mut output, &graph.graph);
        if write!(
            output,
            "\",\"states\":{},\"requires\":{},\"ensures\":{},\"expect\":{},\"assert\":{}}}",
            graph.states, graph.requires, graph.ensures, graph.expect, graph.assert
        )
        .is_err()
        {
            return String::new();
        }
    }
    output.push_str("]}\n");
    output
}

fn push_string(output: &mut String, text: &str) {
    for character in text.chars() {
        if write_character(output, character).is_err() {
            return;
        }
    }
}

fn write_character(output: &mut String, character: char) -> std::fmt::Result {
    match character {
        '"' => {
            output.push_str("\\\"");
            Ok(())
        }
        '\\' => {
            output.push_str("\\\\");
            Ok(())
        }
        '\n' => {
            output.push_str("\\n");
            Ok(())
        }
        '\r' => {
            output.push_str("\\r");
            Ok(())
        }
        '\t' => {
            output.push_str("\\t");
            Ok(())
        }
        c if c <= '\u{1f}' || c == '\u{7f}' => write!(output, "\\u{:04x}", u32::from(c)),
        c if !c.is_ascii() => {
            let mut units = [0_u16; 2];
            for unit in c.encode_utf16(&mut units) {
                write!(output, "\\u{unit:04x}")?;
            }
            Ok(())
        }
        c => {
            output.push(c);
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{GraphCounts, render};

    #[test]
    fn renders_the_ruled_example_and_preserves_graph_order() {
        let graphs = vec![GraphCounts {
            graph: "main".to_owned(),
            states: 3,
            requires: 1,
            ensures: 1,
            expect: 0,
            assert: 2,
        }];
        assert_eq!(
            render(&graphs),
            "{\"counts\":[{\"graph\":\"main\",\"states\":3,\"requires\":1,\"ensures\":1,\"expect\":0,\"assert\":2}]}\n"
        );
    }

    #[test]
    fn escapes_graph_names_as_ascii_json() {
        let graphs = vec![GraphCounts {
            graph: "a\"é".to_owned(),
            states: 0,
            requires: 0,
            ensures: 0,
            expect: 0,
            assert: 0,
        }];
        let output = render(&graphs);
        assert!(output.is_ascii());
        assert!(output.contains("a\\\"\\u00e9"));
    }
}
