use super::locations::{index, original_lines};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

pub(in super::super) fn locations(root: &Path) -> Result<String, String> {
    render(&super::claims(root)?, |prefix| {
        let (name, relative) = prefix.split_once('/').ok_or("missing crate path")?;
        let path = root.join("crates").join(name).join("src").join(relative);
        std::fs::read_to_string(&path).map_err(|e| format!("cannot read {}: {e}", path.display()))
    })
}

fn render(
    claims: &str,
    mut read: impl FnMut(&str) -> Result<String, String>,
) -> Result<String, String> {
    let mut files = BTreeMap::<_, BTreeSet<_>>::new();
    let mut rows = Vec::new();
    for row in claims.lines() {
        let (_, id) = row.split_once('\t').ok_or("missing census ID")?;
        let (prefix, _) = id.split_once("::").ok_or("missing census source")?;
        files.entry(prefix).or_default().insert(id);
        rows.push((row, id));
    }
    let mut lines = BTreeMap::new();
    for (prefix, ids) in files {
        let source = read(prefix)?;
        let Ok(file) = index(&source, prefix) else {
            continue;
        };
        for id in ids {
            if let Ok(found) = original_lines(&file, &[id]) {
                lines.extend(found);
            }
        }
    }
    Ok(rows
        .into_iter()
        .filter_map(|(row, id)| lines.get(id).map(|line| format!("{row}\t{line}\n")))
        .collect())
}

#[cfg(test)]
mod tests {
    use super::render;

    #[test]
    fn one_read_per_file_retains_only_exact_rows_in_claim_order() -> Result<(), String> {
        let claims = concat!(
            "r1\tc/a.rs::Store < T >::write\n",
            "r2\tc/b.rs::Sink::write\n",
            "r3\tc/a.rs::Store < T >::write\n",
            "r4\tc/a.rs::duplicate\n",
            "r5\tc/a.rs::Other::write\n",
            "r6\tc/b.rs::missing\n",
        );
        let mut reads = Vec::new();
        let output = render(claims, |path| {
            reads.push(path.to_owned());
            match path {
                "c/a.rs" => Ok(
                    "impl<T> Store<T> {\nfn write() {}\n}\nfn duplicate() {}\nfn duplicate() {}"
                        .into(),
                ),
                "c/b.rs" => Ok("trait Sink {\n#[cfg(kani)] fn write() {}\nfn write() {}\n}".into()),
                _ => Err(path.into()),
            }
        })?;
        if reads != ["c/a.rs", "c/b.rs"] {
            return Err(format!("unexpected file reads: {reads:?}"));
        }
        let expected = "r1\tc/a.rs::Store < T >::write\t2\nr2\tc/b.rs::Sink::write\t3\nr3\tc/a.rs::Store < T >::write\t2\n";
        if output != expected {
            return Err(format!("expected {expected:?}, got {output:?}"));
        }
        Ok(())
    }

    #[test]
    fn io_error_refuses_partial_output() {
        let result = render("r\tc/a.rs::ok\nr\tc/b.rs::missing\n", |path| {
            if path == "c/a.rs" {
                Ok("fn ok() {}".into())
            } else {
                Err("read failed".into())
            }
        });
        assert_eq!(result, Err("read failed".to_owned()));
    }
}
