//! Which source files of the workspace a shipped build contains.
//!
//! A file is test code only if every way to reach it goes through a test item. Its name
//! does not matter, and a file that nothing declares counts as production. A file outside
//! `src` that a source file pulls in belongs to the build as well, and so does a build script.
use super::check_test_ownership::{all_edges, lexer_tokens, test_scopes};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fs;
use std::ops::Range;
use std::path::{Path, PathBuf};

type Edges = BTreeMap<PathBuf, Vec<PathBuf>>;
type Loaded = BTreeMap<PathBuf, Source>;

/// The crate of the test tools is never shipped.
const NOT_SHIPPED: &str = "crates/workspace_tests/";

pub(crate) struct Source {
    pub(crate) text: String,
    test_scopes: Vec<Range<usize>>,
    /// The crates whose library or binaries hold this file. A build script is in none.
    pub(crate) crates: BTreeSet<String>,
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
    let (seeds, scripts) = seeds(&root)?;
    let (mut sources, edges, incoming) = load_sources(&root, seeds.iter().chain(&scripts))?;
    let mut reached = reach(scripts, &edges);
    for (name, roots) in roots_by_crate(&root, &seeds, &incoming) {
        for file in reach(roots, &edges) {
            if let Some(source) = sources.get_mut(&file) {
                source.crates.insert(name.clone());
            }
            reached.insert(file);
        }
    }
    let files = sources.len();
    let mut production = BTreeMap::new();
    let mut test_only = Vec::new();
    for (file, source) in sources {
        let Some(relative) = file.strip_prefix(&root).ok().and_then(Path::to_str) else {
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

/// Reads the files and whatever they pull in, wherever in the repository that lies.
fn load_sources<'a>(
    root: &Path,
    first: impl Iterator<Item = &'a PathBuf>,
) -> Result<(Loaded, Edges, BTreeSet<PathBuf>), String> {
    let mut sources = Loaded::new();
    let mut edges = Edges::new();
    let mut incoming = BTreeSet::new();
    let mut pending = first.cloned().collect::<VecDeque<_>>();
    while let Some(file) = pending.pop_front() {
        if sources.contains_key(&file) {
            continue;
        }
        let text = read(&file)?;
        let source = Source {
            test_scopes: test_scopes(&text),
            crates: BTreeSet::new(),
            text,
        };
        let mut children = Vec::new();
        for edge in all_edges(&source.text) {
            let candidates = edge.candidates(&file).into_iter();
            let found = candidates
                .filter_map(|path| path.canonicalize().ok())
                .find(|path| path.starts_with(root) && path.is_file());
            let Some(child) = found else { continue };
            incoming.insert(child.clone());
            pending.push_back(child.clone());
            if !source.is_test(edge.offset) {
                children.push(child);
            }
        }
        edges.insert(file.clone(), children);
        sources.insert(file, source);
    }
    Ok((sources, edges, incoming))
}

/// The files of each shipped crate that no other file pulls in.
fn roots_by_crate(
    root: &Path,
    seeds: &[PathBuf],
    incoming: &BTreeSet<PathBuf>,
) -> BTreeMap<String, Vec<PathBuf>> {
    let mut out = BTreeMap::<String, Vec<PathBuf>>::new();
    for file in seeds.iter().filter(|file| !incoming.contains(*file)) {
        let name = file
            .strip_prefix(root.join("crates"))
            .ok()
            .and_then(|inner| inner.iter().next())
            .and_then(|name| name.to_str());
        if let Some(name) = name {
            out.entry(name.to_owned()).or_default().push(file.clone());
        }
    }
    out
}

fn read(file: &Path) -> Result<String, String> {
    fs::read_to_string(file).map_err(|error| format!("read {}: {error}", file.display()))
}

/// Every source file and every build script of the shipped crates.
fn seeds(root: &Path) -> Result<(Vec<PathBuf>, Vec<PathBuf>), String> {
    let mut pending = Vec::new();
    let mut scripts = Vec::new();
    for entry in entries(&root.join("crates"))? {
        if entry.starts_with(root.join(NOT_SHIPPED)) {
            continue;
        }
        let (source, script) = (entry.join("src"), entry.join("build.rs"));
        if source.is_dir() {
            pending.push(source);
        }
        if script.is_file() {
            scripts.push(script);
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
    Ok((files, scripts))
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
