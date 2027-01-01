use super::*;
const ORDINARY: &[&str] = &[
    "Timeout",
    "HbTimeout",
    "Socket",
    "TaskFailed",
    "ReaderFail",
    "WriterFail",
    "ExceedTol",
    "LoopLimit",
    "QueryEval",
    "DataLimit",
    "ChildFailed",
];
const HARD: &[&str] = &[
    "Indeterminate",
    "Cancelled",
    "Deadline",
    "Revoked",
    "BudgetExhausted",
    "ReplayDivergence",
];

fn status(s: &str) -> R<u32> {
    let n = s.parse::<u32>().map_err(|_| "E_STATUS")?;
    need(s.len() == 3 && (100..600).contains(&n), "E_STATUS")?;
    Ok(n)
}

impl Context<'_, '_> {
    pub(super) fn errors(&self) -> R<()> {
        let mut prev = "";
        let errors = self.host.key("errors")?.array()?;
        need(errors.len() <= 256, "E_ERRORS")?;
        for value in errors {
            let code = value.text()?;
            need(
                code.len() <= 64
                    && code.starts_with(|c: char| c.is_ascii_uppercase())
                    && code.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_'),
                "E_ERROR",
            )?;
            need(
                prev < code && !ORDINARY.contains(&code) && !HARD.contains(&code),
                "E_ERROR",
            )?;
            prev = code;
        }
        Ok(())
    }

    fn valid_error(&self, code: &str) -> R<()> {
        let declared = self.host.key("errors")?.array()?;
        need(
            ORDINARY.contains(&code)
                || declared.iter().any(|v| v.text() == Ok(code))
                || status(code).is_ok(),
            "E_ERROR",
        )
    }

    pub(super) fn failure(&mut self, code: &str, cause: &str, env: &Env) -> R<()> {
        let t = self.eval(code, env)?;
        need(self.eval(cause, env)?.subset(&Ty::Text(0, 256)), "E_CAUSE")?;
        if code == "err.code" && env.contains_key("err") {
            return Ok(());
        }
        let Ty::Labels(labels) = t else {
            return Err("E_ERROR");
        };
        need(!labels.is_empty(), "E_ERROR")?;
        for key in labels {
            self.valid_error(&key)?;
        }
        Ok(())
    }

    pub(super) fn handlers(&self, handlers: &[(&str, &str, &str)]) -> R<()> {
        let mut seen = BTreeSet::new();
        for (codes, _, _) in handlers {
            self.codes(codes, &mut seen)?;
        }
        Ok(())
    }

    fn codes(&self, raw: &str, seen: &mut BTreeSet<String>) -> R<()> {
        need(!seen.contains("*"), "E_CATCH")?;
        if raw == "[*]" {
            seen.insert("*".into());
            return Ok(());
        }
        let list = fields(wrap(raw, '[', ']')?)?;
        need(!list.is_empty(), "E_CATCH")?;
        let mut prev = "";
        for code in list {
            need(prev < code, "E_ORDER")?;
            prev = code;
            if let Some((a, b)) = code.split_once("..") {
                let (first, last) = (status(a)?, status(b)?);
                need(first <= last, "E_RANGE")?;
                for n in first..=last {
                    need(seen.insert(n.to_string()), "E_SHADOW")?;
                }
            } else {
                self.valid_error(code)?;
                need(seen.insert(code.to_owned()), "E_SHADOW")?;
            }
        }
        Ok(())
    }

    pub(super) fn attempts(&self, n: &Node<'_>, delay: &mut i64) -> R<i64> {
        let mut seen = BTreeSet::new();
        let (mut count, mut rate) = (0, 0);
        for raw in &n.retry {
            need(rate == 0 && n.retry.len() <= 65, "E_RATE")?;
            let (kind, args) = call(raw)?;
            match (kind, args.as_slice()) {
                ("retry", [codes, max, interval, bo, cap, jitter]) => {
                    self.codes(codes, &mut seen)?;
                    count = counts::add(count, pos(max)?)?;
                    need(count <= i64::from(u32::MAX), "E_RETRIES")?;
                    sec(interval)?;
                    *delay = counts::add(
                        *delay,
                        sec(cap)?.checked_mul(pos(max)?).ok_or("E_OVERFLOW")?,
                    )?;
                    pos(bo)?;
                    need(matches!(*jitter, "none" | "full"), "E_JITTER")?;
                }
                ("rate", [codes, wait, max]) => {
                    self.codes(codes, &mut BTreeSet::new())?;
                    *delay = counts::add(
                        *delay,
                        sec(wait)?.checked_mul(pos(max)?).ok_or("E_OVERFLOW")?,
                    )?;
                    rate = pos(max)?;
                    need(rate <= 100, "E_RATE")?;
                }
                _ => return Err("E_RETRY"),
            }
        }
        counts::add(count, rate)
    }
}
