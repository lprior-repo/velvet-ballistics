//! The command line of the gate. Whatever is not understood is refused, not passed over.
pub(crate) const USAGE: &str =
    "usage: check-test-integrity.sh [--self-test | [--base REVISION] [--propose REVIEW BEAD]]";

#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Arguments {
    pub(crate) base: Option<String>,
    /// The review and the bead to print justification rows for.
    pub(crate) propose: Option<(String, String)>,
}

impl Arguments {
    pub(crate) fn parse(words: &[String]) -> Result<Self, String> {
        let mut out = Self::default();
        let mut rest = words;
        loop {
            rest = match rest {
                [] => return Ok(out),
                [flag, base, rest @ ..] if flag == "--base" && out.base.is_none() => {
                    out.base = Some(base.clone());
                    rest
                }
                [flag, review, bead, rest @ ..] if flag == "--propose" && out.propose.is_none() => {
                    out.propose = Some((review.clone(), bead.clone()));
                    rest
                }
                [word, ..] => return Err(format!("{word}: unknown, repeated or incomplete")),
            };
        }
    }
}
