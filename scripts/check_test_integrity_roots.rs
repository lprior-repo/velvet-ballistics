use super::check_test_integrity_commands::{git_output, jj_output};
use super::{RootInfo, Vcs};
use std::path::{Path, PathBuf};

pub(crate) fn root_dir() -> Result<RootInfo, String> {
    if let Ok(text) = git_output(&["rev-parse", "--show-toplevel"], Path::new(".")) {
        return Ok(RootInfo {
            path: PathBuf::from(text.trim()),
            vcs: Vcs::Git,
        });
    }
    jj_output(&["workspace", "root"], Path::new(".")).map(|text| RootInfo {
        path: PathBuf::from(text.trim()),
        vcs: Vcs::Jj,
    })
}

/// The revision to compare with. A base that cannot be found is an
/// error, because comparing with the checked-out commit itself would hide committed changes.
pub(crate) fn chosen_base(
    root: &Path,
    argument: Option<String>,
    vcs: Vcs,
) -> Result<String, String> {
    let environment = std::env::var("TEST_INTEGRITY_BASE").ok();
    if let Some(base) = argument
        .or(environment)
        .filter(|base| !base.trim().is_empty())
    {
        return Ok(base);
    }
    if vcs == Vcs::Jj {
        return Err(no_base("a jj workspace has no default base"));
    }
    merge_base(root)
}

/// Where the branch left main, or for a commit of main what main was before it.
pub(crate) fn merge_base(root: &Path) -> Result<String, String> {
    let base = git_output(&["merge-base", "origin/main", "HEAD"], root)
        .map(|text| text.trim().to_owned())
        .map_err(|error| no_base(&format!("no merge base with origin/main ({error})")))?;
    let head = resolve_base_hash(root, "HEAD", Vcs::Git)?;
    if base != head {
        return Ok(base);
    }
    let parent = git_output(&["rev-parse", "--verify", "--quiet", "HEAD^1"], root);
    parent
        .map(|text| text.trim().to_owned())
        .map_err(|_| no_base("HEAD is part of origin/main and has no parent here"))
}

fn no_base(reason: &str) -> String {
    format!("{reason}; name the base with --base or TEST_INTEGRITY_BASE")
}

pub(crate) fn validate_base_revision(root: &Path, base: &str, vcs: Vcs) -> Result<(), String> {
    if base.trim().is_empty() {
        return Err("empty base revision".to_owned());
    }
    match vcs {
        Vcs::Git => {
            let commit = format!("{base}^{{commit}}");
            git_output(&["rev-parse", "--verify", &commit], root).map(|_| ())
        }
        Vcs::Jj => {
            jj_output(&["log", "--no-graph", "-r", base, "-T", "commit_id"], root).map(|_| ())
        }
    }
    .map_err(|error| format!("invalid base revision {base:?}: {error}"))
}

pub(crate) fn resolve_base_hash(root: &Path, base: &str, vcs: Vcs) -> Result<String, String> {
    validate_base_revision(root, base, vcs)?;
    match vcs {
        Vcs::Git => {
            let commit = format!("{base}^{{commit}}");
            let hash = git_output(&["rev-parse", "--verify", &commit], root)?
                .trim()
                .to_owned();
            if hash.is_empty() {
                return Err(format!("could not resolve base {base:?} to a commit hash"));
            }
            Ok(hash)
        }
        Vcs::Jj => {
            let hash = jj_output(&["log", "--no-graph", "-r", base, "-T", "commit_id"], root)?
                .trim()
                .to_owned();
            if hash.is_empty() {
                return Err(format!("could not resolve base {base:?} to a commit hash"));
            }
            Ok(hash)
        }
    }
}
