//! Which source files of the workspace a shipped build contains.
//!
//! A file is test code only if every way to reach it goes through a test item. Its name
//! does not matter, and a file that nothing declares counts as production.
use super::check_test_ownership::{all_edges, lexer_tokens, test_scopes};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fs;
use std::ops::Range;
use std::path::{Path, PathBuf};

type Edges = BTreeMap<PathBuf, Vec<PathBuf>>;

/// The crate of the test tools is never shipped.
const NOT_SHIPPED: &str = "crates/workspace_tests/";

pub(crate) struct Source {
    pub(crate) text: String,
    test_scopes: Vec<Range<usize>>,
}

impl Source {
    pub(crate) fn is_test(&self, offset: usize) -> bool {
        self.test_scopes.iter().any(|scope| scope.contains(&offset))
    }

    /// Whether the file holds code and all of it is test code.
    fn is_test_code(&self) -> bool {
        let tokens = lexer_tokens(&self.text);
        !tokens.is_empty() && tokens.iter().all(|token| self.is_test(token.start))
    }

    pub(crate) fn line(&self, offset: usize) -> usize {
        self.text
            .get(..offset)
            .map_or(1, |head| head.matches('\n').count().saturating_add(1))
    }
}

pub(crate) struct Graph {
    pub(crate) files: usize,
    /// Production files by their path relative to the repository.
    pub(crate) production: BTreeMap<String, Source>,
    /// Files of shipped crates whose code only test builds contain.
    pub(crate) test_only: Vec<String>,
}

pub(crate) fn load(root: &Path) -> Result<Graph, String> {
    let root = root
        .canonicalize()
        .map_err(|error| format!("{}: {error}", root.display()))?;
    let mut sources = BTreeMap::new();
    let mut edges = Edges::new();
    let mut incoming = BTreeSet::new();
    for file in source_files(&root)? {
        let text = read(&file)?;
        let test_scopes = test_scopes(&text);
        let source = Source { text, test_scopes };
        let mut children = Vec::new();
        for edge in all_edges(&source.text) {
            let candidates = edge.candidates(&file).into_iter();
            let found = candidates
                .filter_map(|path| path.canonicalize().ok())
                .find(|path| path.starts_with(&root));
            let Some(child) = found else { continue };
            incoming.insert(child.clone());
            if !source.is_test(edge.offset) {
                children.push(child);
            }
        }
        edges.insert(file.clone(), children);
        sources.insert(file, source);
    }
    let files = sources.len();
    let roots = sources
        .keys()
        .filter(|file| !incoming.contains(*file))
        .cloned();
    let reached = reach(roots.collect(), &edges);
    let mut production = BTreeMap::new();
    let mut test_only = Vec::new();
    for (file, source) in sources {
        let relative = file.strip_prefix(&root).ok().and_then(Path::to_str);
        let Some(relative) = relative.filter(|path| !path.starts_with(NOT_SHIPPED)) else {
            continue;
        };
        if reached.contains(&file) && !source.is_test_code() {
            production.insert(relative.to_owned(), source);
        } else {
            test_only.push(relative.to_owned());
        }
    }
    if production.is_empty() && test_only.is_empty() {
        return Err("no source file of a shipped crate was found".to_owned());
    }
    Ok(Graph {
        files,
        production,
        test_only,
    })
}

fn read(file: &Path) -> Result<String, String> {
    fs::read_to_string(file).map_err(|error| format!("read {}: {error}", file.display()))
}

fn source_files(root: &Path) -> Result<Vec<PathBuf>, String> {
    let mut pending = Vec::new();
    for entry in entries(&root.join("crates"))? {
        let source = entry.join("src");
        if source.is_dir() {
            pending.push(source);
        }
    }
    let mut files = Vec::new();
    let mut visited = 0usize;
    while let Some(directory) = pending.pop() {
        visited = visited.saturating_add(1);
        if visited > 20_000 {
            return Err("source traversal exceeded 20000 directories".to_owned());
        }
        for path in entries(&directory)? {
            if path.is_dir() && !path.is_symlink() {
                pending.push(path);
            } else if path.extension().is_some_and(|extension| extension == "rs") {
                files.push(path);
            }
        }
    }
    Ok(files)
}

fn entries(directory: &Path) -> Result<Vec<PathBuf>, String> {
    fs::read_dir(directory)
        .and_then(|entries| {
            entries
                .map(|entry| entry.map(|entry| entry.path()))
                .collect()
        })
        .map_err(|error| format!("read {}: {error}", directory.display()))
}

fn reach(seeds: Vec<PathBuf>, edges: &Edges) -> BTreeSet<PathBuf> {
    let mut reached = BTreeSet::new();
    let mut pending = VecDeque::from(seeds);
    while let Some(path) = pending.pop_front() {
        if reached.insert(path.clone())
            && let Some(children) = edges.get(&path)
        {
            pending.extend(children.iter().cloned());
        }
    }
    reached
}
