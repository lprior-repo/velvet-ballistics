#![forbid(unsafe_code)]
//! Differential YAML event suite (§76.11 `yaml-events`).
//!
//! Oracle A is production `vb_yaml::parse_yaml_events`, which drives the
//! `saphyr_parser` event stream and converts it to `YamlEvent`.
//! Oracle B is an independent consumer of the same parser: `saphyr::MarkedYaml`
//! document trees, flattened back into the same event tokens by a walk that
//! does not share code with the production conversion.
//!
//! Compared tokens: stream/document/sequence/mapping structure and cooked
//! scalar text. Document `explicit` flags and scalar styles are not compared
//! because the tree oracle does not expose them.

use proptest::prelude::*;
use saphyr::{LoadableYamlNode, MarkedYaml, Scalar, YamlData};
use vb_yaml::{YamlEvent, parse_yaml_events};

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

#[derive(Debug, Clone, PartialEq, Eq)]
enum Tok {
    StreamStart,
    StreamEnd,
    DocStart,
    DocEnd,
    Scalar(String),
    SeqStart,
    SeqEnd,
    MapStart,
    MapEnd,
}

fn debug_err<T, E: std::fmt::Debug>(result: Result<T, E>) -> TestResult<T> {
    result.map_err(|error| Box::<dyn std::error::Error>::from(format!("{error:?}")))
}

fn production(text: &str) -> TestResult<Vec<Tok>> {
    let events = debug_err(parse_yaml_events(text))?;
    let mut tokens = Vec::with_capacity(events.len());
    for event in &events {
        let token = match event {
            YamlEvent::StreamStart { .. } => Tok::StreamStart,
            YamlEvent::StreamEnd { .. } => Tok::StreamEnd,
            YamlEvent::DocumentStart { .. } => Tok::DocStart,
            YamlEvent::DocumentEnd { .. } => Tok::DocEnd,
            YamlEvent::Scalar { value, .. } => Tok::Scalar(value.to_string()),
            YamlEvent::SequenceStart { .. } => Tok::SeqStart,
            YamlEvent::SequenceEnd { .. } => Tok::SeqEnd,
            YamlEvent::MappingStart { .. } => Tok::MapStart,
            YamlEvent::MappingEnd { .. } => Tok::MapEnd,
            YamlEvent::Alias { .. } => return Err("unexpected alias in differential corpus".into()),
            _ => return Err("unknown production event variant".into()),
        };
        tokens.push(token);
    }
    Ok(tokens)
}

fn flatten(node: &MarkedYaml<'_>, out: &mut Vec<Tok>) -> TestResult {
    match &node.data {
        YamlData::Value(Scalar::String(text)) => out.push(Tok::Scalar(text.to_string())),
        YamlData::Sequence(items) => {
            out.push(Tok::SeqStart);
            for item in items {
                flatten(item, out)?;
            }
            out.push(Tok::SeqEnd);
        }
        YamlData::Mapping(entries) => {
            out.push(Tok::MapStart);
            for (key, value) in entries.iter() {
                flatten(key, out)?;
                flatten(value, out)?;
            }
            out.push(Tok::MapEnd);
        }
        _ => return Err("reference corpus must contain only string scalars and containers".into()),
    }
    Ok(())
}

fn reference(text: &str) -> TestResult<Vec<Tok>> {
    let documents = debug_err(MarkedYaml::load_from_str(text))?;
    let mut tokens = vec![Tok::StreamStart];
    for document in &documents {
        tokens.push(Tok::DocStart);
        flatten(document, &mut tokens)?;
        tokens.push(Tok::DocEnd);
    }
    tokens.push(Tok::StreamEnd);
    Ok(tokens)
}

fn assert_agree(text: &str) -> TestResult {
    let left = production(text)?;
    let right = reference(text)?;
    assert_eq!(left, right, "event streams diverge for input {text:?}");
    Ok(())
}

#[test]
fn handwritten_corpus_block_flow_multidoc_and_scalar_styles() -> TestResult {
    let corpus = [
        "plain",
        "\"quoted value\"",
        "'single quoted'",
        "''",
        "\"\"",
        "'~'",
        "\"null\"",
        "'Null'",
        "'NULL'",
        "[]",
        "{}",
        "[a, b, [c, d]]",
        "{k1: v1, k2: [x, 'y'], k3: {z: w}}",
        "key: value\nother: 'two'\nlist:\n  - one\n  - \"two\"\n  - [three]\n",
        "top:\n  nested:\n    deep: leaf\n",
        "literal: |\n  line one\n  line two\n",
        "folded: >\n  folded\n  text\n",
        "# comment only\nname: value # trailing\n",
        "- a\n- b\n- c\n",
        "\"esc\\tape\\n\": \"\\u0041\"\n",
    ];
    assert_eq!(parse_yaml_events(""), Err(vb_yaml::YamlError::EmptySource));
    assert_eq!(
        parse_yaml_events("{k1: v1, k2: [x, y], k3: {z: w}}"),
        Err(vb_yaml::YamlError::AmbiguousScalar { scalar: "y".into() })
    );
    let multiple = "---\nfirst: 1\n---\nsecond: 2\n";
    let count = debug_err(MarkedYaml::load_from_str(multiple))?.len();
    assert_eq!(count, 2);
    assert_eq!(
        parse_yaml_events(multiple),
        Err(vb_yaml::YamlError::MultipleDocuments { count })
    );
    for text in corpus {
        assert_agree(text)?;
    }
    Ok(())
}

#[derive(Debug, Clone)]
enum Node {
    Scalar(String),
    Seq(Vec<Node>),
    Map(Vec<(String, Node)>),
}

fn node_strategy() -> impl Strategy<Value = Node> {
    let leaf = "[a-zA-Z0-9 _-]{0,8}".prop_map(Node::Scalar);
    leaf.prop_recursive(3, 24, 4, |inner| {
        prop_oneof![
            prop::collection::vec(inner.clone(), 0..4).prop_map(Node::Seq),
            prop::collection::btree_map("[a-zA-Z][a-zA-Z0-9]{0,6}", inner, 0..4)
                .prop_map(|entries| Node::Map(entries.into_iter().collect())),
        ]
    })
}

fn render_flow(node: &Node, out: &mut String) {
    match node {
        Node::Scalar(text) => {
            out.push('"');
            out.push_str(text);
            out.push('"');
        }
        Node::Seq(items) => {
            out.push('[');
            for (index, item) in items.iter().enumerate() {
                if index > 0 {
                    out.push_str(", ");
                }
                render_flow(item, out);
            }
            out.push(']');
        }
        Node::Map(entries) => {
            out.push('{');
            for (index, (key, value)) in entries.iter().enumerate() {
                if index > 0 {
                    out.push_str(", ");
                }
                out.push('"');
                out.push_str(key);
                out.push_str("\": ");
                render_flow(value, out);
            }
            out.push('}');
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn generated_flow_documents_produce_identical_event_streams(node in node_strategy()) {
        let mut text = String::new();
        render_flow(&node, &mut text);
        let left = production(&text).map_err(|error| TestCaseError::fail(error.to_string()))?;
        let right = reference(&text).map_err(|error| TestCaseError::fail(error.to_string()))?;
        prop_assert_eq!(left, right);
    }

    #[test]
    fn generated_plain_scalar_documents_produce_identical_event_streams(
        words in prop::collection::vec("k[a-z0-9]{0,7}", 0..6)
    ) {
        let text = words
            .iter()
            .enumerate()
            .map(|(index, word)| format!("item{index}: {word}\n"))
            .collect::<String>();
        if words.is_empty() {
            prop_assert_eq!(parse_yaml_events(&text), Err(vb_yaml::YamlError::EmptySource));
        } else {
            let left = production(&text).map_err(|error| TestCaseError::fail(error.to_string()))?;
            let right = reference(&text).map_err(|error| TestCaseError::fail(error.to_string()))?;
            prop_assert_eq!(left, right);
        }
    }
}
