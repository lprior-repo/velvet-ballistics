//! Check actual stored rows before accepting structural coverage.
use super::*;
const BAD: &str = "E_OBLIGATION";
impl Proof {
    pub(crate) fn edge_at(&self, index: usize, predecessor: i64, successor: i64) -> Check<()> {
        need(index.checked_add(1) == Some(self.count()), BAD)?;
        let g = self.entries.get(index).ok_or(BAD)?;
        let [lower, upper] = g.rows.as_slice() else {
            return Err(BAD);
        };
        need(predecessor >= 0 && predecessor < successor, BAD)?;
        need(
            g.goal == [-1, -1, 1]
                && upper.as_slice() == [predecessor, -1, 0]
                && lower.as_slice() == [successor.checked_neg().ok_or(BAD)?, 0, 1],
            BAD,
        )
    }
    pub(crate) fn budgets(
        &self,
        start: usize,
        limits: &crate::Json,
        values: &[(&str, i64)],
    ) -> Check<()> {
        let tail = self.entries.get(start..).ok_or(BAD)?;
        need(tail.len() == values.len() && !tail.is_empty(), BAD)?;
        for (g, &(name, value)) in tail.iter().zip(values) {
            let limit = limits.key(name)?.int()?;
            let rows = [vec![0, 1], vec![value, -1]];
            need(0 <= value && value <= limit && g.goal == [limit, -1], BAD)?;
            need(
                g.rows.len() == 2 && rows.iter().all(|r| g.rows.contains(r)),
                BAD,
            )?;
        }
        Ok(())
    }
}
impl Proof {
    pub(crate) fn post_at(&self, start: usize, (a, b, c, d): (i64, i64, i64, i64)) -> Check<()> {
        let bounds = self.entries.get(start..).ok_or(BAD)?;
        let mut required = vec![vec![b, -1]];
        if let Some(min) = a.checked_neg() {
            required.push(vec![min, 1]);
        }
        required.sort_unstable();
        let mut expected = Vec::new();
        if let Some(lower) = c.checked_neg() {
            expected.push([lower, 1]);
        }
        expected.push([d, -1]);
        need(
            bounds.len() == expected.len()
                && bounds
                    .iter()
                    .zip(expected)
                    .all(|(g, row)| g.rows == required && g.goal == row),
            BAD,
        )
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn weaker_goal_is_still_a_failure() -> Check<()> {
        let mut p = Proof::new(10000)?;
        let inputs: &[&[i64]] = &[&[-1, 0, 1], &[0, -1, 0]];
        p.goal("edge", inputs, &[0, -1, 1])?;
        need(p.edge_at(0, 0, 1).is_err(), "E_TEST")?;
        p.goal("edge", inputs, &[-1, -1, 1])?;
        need(p.edge_at(0, 0, 1).is_err(), "E_TEST")?;
        p.edge_at(1, 0, 1)
    }
    #[test]
    fn omitted_and_weakened_limits() -> Check<()> {
        let mut p = Proof::new(10000)?;
        let policy = crate::Json::parse(r#"{"work":2,"bytes":5}"#)?;
        let expected = [("work", 1), ("bytes", 3)];
        p.goal("work", &[&[1, -1], &[0, 1]], &[2, -1])?;
        need(p.budgets(0, &policy, &expected).is_err(), "E_TEST")?;
        p.goal("bytes", &[&[3, -1], &[0, 1]], &[6, -1])?;
        need(p.budgets(0, &policy, &expected).is_err(), "E_TEST")
    }
}
