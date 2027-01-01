use super::{Check, Proof, need};
use std::fmt::Write;

fn count(n: usize) -> Check<[u8; 4]> {
    Ok(u32::try_from(n).map_err(|_| "E_SIZE")?.to_be_bytes())
}
fn list(out: &mut Vec<u8>, n: usize) -> Check<()> {
    out.push(9);
    out.extend(count(n)?);
    Ok(())
}
fn nat(out: &mut Vec<u8>, n: u32) {
    out.push(17);
    out.extend(u64::from(n).to_be_bytes());
}
pub(crate) fn blob(out: &mut Vec<u8>, data: &[u8]) -> Check<()> {
    let n = out
        .len()
        .checked_add(data.len())
        .and_then(|x| x.checked_add(4))
        .ok_or("E_SIZE")?;
    need(n <= 33_554_432, "E_SIZE")?;
    out.extend(count(data.len())?);
    out.extend(data);
    Ok(())
}
impl Proof {
    pub fn trace(&self) -> &[u8] {
        &self.trace
    }
    pub fn goals(&self) -> Check<Vec<u8>> {
        let mut out = b"VGO1".to_vec();
        out.extend(count(self.count())?);
        for g in &self.entries {
            for n in [g.goal.len(), g.rows.len()] {
                out.extend(u16::try_from(n).map_err(|_| "E_SIZE")?.to_be_bytes());
            }
            for row in std::iter::once(&g.goal).chain(&g.rows) {
                for n in row {
                    out.extend(n.to_be_bytes());
                }
            }
        }
        Ok(out)
    }
    pub fn affine(&self) -> Check<Vec<u8>> {
        let mut out = Vec::new();
        list(&mut out, 4)?;
        for s in ["symbolic", "affine1"] {
            out.push(7);
            blob(&mut out, s.as_bytes())?;
        }
        list(&mut out, 0)?;
        list(&mut out, self.count())?;
        for (i, g) in self.entries.iter().enumerate() {
            list(&mut out, 3)?;
            nat(&mut out, u32::try_from(i).map_err(|_| "E_SIZE")?);
            nat(&mut out, g.scale);
            list(&mut out, g.weights.len())?;
            for &(j, w) in &g.weights {
                list(&mut out, 2)?;
                nat(&mut out, j);
                nat(&mut out, w);
            }
            need(out.len() <= 16_777_216, "E_SIZE")?;
        }
        Ok(out)
    }
    pub fn smt(&self) -> Check<String> {
        let mut out = String::from("(set-logic QF_LIA)\n(set-option :timeout 3000)\n");
        for i in 1..=64 {
            writeln!(out, "(declare-const x{i} Int)").map_err(|_| "E_SIZE")?;
        }
        for g in &self.entries {
            out.push_str("(push 1)\n");
            for row in &g.rows {
                assertion(&mut out, row, ">=")?;
            }
            out.push_str("(check-sat)\n");
            assertion(&mut out, &g.goal, "<")?;
            out.push_str("(check-sat)\n(pop 1)\n");
        }
        Ok(out)
    }
}
fn assertion(out: &mut String, row: &[i64], op: &str) -> Check<()> {
    need(out.len() < 32_000_000, "E_SIZE")?;
    write!(out, "(assert ({op} (+ 0").map_err(|_| "E_SIZE")?;
    for (i, &n) in row.iter().enumerate() {
        if n == 0 {
            continue;
        }
        let term = if n < 0 {
            format!("(- {})", n.unsigned_abs())
        } else {
            n.to_string()
        };
        if i == 0 {
            write!(out, " {term}")
        } else {
            write!(out, " (* {term} x{i})")
        }
        .map_err(|_| "E_SIZE")?;
    }
    out.push_str(") 0))\n");
    Ok(())
}

fn chunk(bytes: &mut &[u8]) -> Check<String> {
    let (head, rest) = bytes.split_first_chunk::<4>().ok_or("E_FRAME")?;
    let n = usize::try_from(u32::from_be_bytes(*head)).map_err(|_| "E_FRAME")?;
    let (s, next) = rest.split_at_checked(n).ok_or("E_FRAME")?;
    *bytes = next;
    Ok(std::str::from_utf8(s).map_err(|_| "E_UTF8")?.to_owned())
}
impl Proof {
    pub fn stages(&self) -> Check<Vec<u8>> {
        let mut bytes = self.trace();
        let mut out = Vec::new();
        for _ in 0..=bytes.len().checked_div(8).ok_or("E_FRAME")? {
            if bytes.is_empty() {
                break;
            }
            let label = chunk(&mut bytes)?;
            let value = chunk(&mut bytes)?;
            if label == "stage" {
                out.extend(value.as_bytes());
                out.push(10);
            }
        }
        need(!out.is_empty() && bytes.is_empty(), "E_PLAN")?;
        Ok(out)
    }
}
