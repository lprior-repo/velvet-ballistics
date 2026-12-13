use syn::{Expr, Path, UseTree};

pub(super) fn path_tail(path: &Path) -> String {
    path.segments
        .last()
        .map_or_else(String::new, |seg| seg.ident.to_string())
}

pub(super) fn call_tail(expr: &Expr) -> Option<(String, String)> {
    let Expr::Call(call) = expr else {
        return None;
    };
    let Expr::Path(path) = &*call.func else {
        return None;
    };
    let mut rev = path.path.segments.iter().rev();
    let (tail, base) = (rev.next(), rev.next());
    Some((base?.ident.to_string(), tail?.ident.to_string()))
}

pub(super) fn use_words(tree: &UseTree) -> Vec<String> {
    match tree {
        UseTree::Path(branch) => vec![branch.ident.to_string()]
            .into_iter()
            .chain(use_words(&branch.tree))
            .collect(),
        UseTree::Name(name) => vec![name.ident.to_string()],
        UseTree::Rename(rename) => vec![rename.ident.to_string()],
        UseTree::Glob(_) => Vec::new(),
        UseTree::Group(group) => group.items.iter().flat_map(use_words).collect(),
    }
}
