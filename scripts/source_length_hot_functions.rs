mod check_test_ownership;
mod gate_fixture;
mod production_graph;
mod source_length_hot_functions_cases;

use production_graph::{Graph, Source};
use std::io::Read;
use std::path::Path;

const LIMIT: usize = 25;

fn logical_lines(source: &str, start: usize, end: usize) -> usize {
    source
        .get(start..end)
        .map_or_else(String::new, str::to_owned)
        .lines()
        .filter(|line| {
            let line = line.trim();
            !line.is_empty() && !line.starts_with("//") && line != "{" && line != "}"
        })
        .count()
}

fn function_body_open<'a>(tokens: impl Iterator<Item = &'a str>, start: usize) -> Option<usize> {
    let mut parentheses = 0usize;
    let mut brackets = 0usize;
    let mut angles = 0usize;
    let mut braces = 0usize;
    let mut previous_dash = false;
    for (index, token) in tokens.enumerate().skip(start) {
        match token {
            "(" => parentheses = parentheses.saturating_add(1),
            ")" => parentheses = parentheses.saturating_sub(1),
            "[" => brackets = brackets.saturating_add(1),
            "]" => brackets = brackets.saturating_sub(1),
            "<" if parentheses == 0 && brackets == 0 && braces == 0 => {
                angles = angles.saturating_add(1);
            }
            ">" if angles > 0
                && !previous_dash
                && parentheses == 0
                && brackets == 0
                && braces == 0 =>
            {
                angles = angles.saturating_sub(1);
            }
            "{" => {
                if parentheses == 0 && brackets == 0 && angles == 0 && braces == 0 {
                    return Some(index);
                }
                braces = braces.saturating_add(1);
            }
            "}" if braces > 0 => braces = braces.saturating_sub(1),
            ";" if parentheses == 0 && brackets == 0 && angles == 0 && braces == 0 => {
                return None;
            }
            _ => {}
        }
        previous_dash = token == "-";
    }
    None
}

struct Long {
    path: String,
    name: String,
    first: usize,
    last: usize,
    count: usize,
}

impl Long {
    fn row(&self) -> String {
        let Self {
            path,
            name,
            first,
            last,
            count,
        } = self;
        format!("{path}|{name}|{first}|{last}|{count}")
    }
}

/// Every production function in the hot files that is longer than the limit.
fn long_functions(graph: &Graph, hot_files: &[&str]) -> Vec<Long> {
    let sources = hot_files
        .iter()
        .filter_map(|path| graph.production.get(*path).map(|source| (*path, source)));
    sources
        .flat_map(|(path, source)| long_functions_in(path, source))
        .collect()
}

fn long_functions_in(path: &str, source: &Source) -> Vec<Long> {
    let tokens = check_test_ownership::lexer_tokens(&source.text);
    let mut out = Vec::new();
    for (index, token) in tokens.iter().enumerate() {
        if token.text != "fn" || source.is_test(token.start) {
            continue;
        }
        let words = tokens.iter().map(|item| item.text.as_str());
        let Some(name) = tokens.get(index.saturating_add(1)) else {
            continue;
        };
        let Some(open) = function_body_open(words, index.saturating_add(2)) else {
            continue;
        };
        let Some(end) = check_test_ownership::body_end(&tokens, open) else {
            continue;
        };
        let count = logical_lines(&source.text, token.start, end);
        if count > LIMIT {
            let (first, last) = (source.line(token.start), source.line(end));
            out.push(Long {
                path: path.to_owned(),
                name: name.text.clone(),
                first,
                last,
                count,
            });
        }
    }
    out
}

/// A hot file that does not exist, or no hot file at all, means that the list is wrong.
fn unreadable(root: &Path, hot_files: &[&str]) -> Option<String> {
    if hot_files.is_empty() {
        return Some("the list of hot files is empty".to_owned());
    }
    let missing = hot_files.iter().find(|path| !root.join(path).is_file())?;
    Some(format!("{missing} is listed as hot but does not exist"))
}

fn main() -> Result<(), String> {
    if !check_test_ownership::self_test() || !source_length_hot_functions_cases::run() {
        return Err("self-test failed".to_owned());
    }
    let root = Path::new(".");
    if std::env::args().any(|argument| argument == "--graph") {
        let graph = production_graph::load(root)?;
        let production = graph.production.keys();
        production.for_each(|path| println!("production {path}"));
        let test_only = graph.test_only.iter();
        test_only.for_each(|path| println!("test-only {path}"));
        return Ok(());
    }
    let mut input = String::new();
    std::io::stdin()
        .read_to_string(&mut input)
        .map_err(|error| error.to_string())?;
    let hot_files = input
        .lines()
        .filter(|line| line.ends_with(".rs"))
        .collect::<Vec<_>>();
    if let Some(problem) = unreadable(root, &hot_files) {
        return Err(problem);
    }
    let found = long_functions(&production_graph::load(root)?, &hot_files);
    for long in &found {
        println!("{}", long.row());
        let Long {
            path,
            name,
            first,
            last,
            count,
        } = long;
        eprintln!(
            "FAIL {path}:{first} {name} ends at {last}: {count} logical lines (limit {LIMIT})"
        );
    }
    if found.is_empty() {
        println!(
            "hot functions: {} files, none longer than {LIMIT} logical lines",
            hot_files.len()
        );
        return Ok(());
    }
    std::process::exit(1);
}
