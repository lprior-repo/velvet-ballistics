//! Independent C1 fixture construction using only Rust. No workflow execution.
use velvet_compiler::{Check, need};
type Wire = Vec<u8>;
fn bytes(tag: u8, n: usize) -> Check<Wire> {
    let mut b = vec![tag];
    b.extend(u32::try_from(n).map_err(|_| "E_SIZE")?.to_be_bytes());
    Ok(b)
}
fn blob(data: &[u8]) -> Check<Wire> {
    let mut out = bytes(8, data.len())?;
    out.extend(data);
    Ok(out)
}
fn text(s: &str) -> Check<Wire> {
    let mut out = bytes(7, s.len())?;
    out.extend(s.as_bytes());
    Ok(out)
}
fn nat(x: u64) -> Wire {
    let mut out = vec![17];
    out.extend(x.to_be_bytes());
    out
}
fn int(x: i64) -> Wire {
    let mut out = vec![4];
    out.extend(x.to_be_bytes());
    out
}
fn list(v: &[Wire]) -> Check<Wire> {
    let mut out = bytes(9, v.len())?;
    for x in v {
        out.extend(x);
    }
    Ok(out)
}
fn ty(name: &str, body: Wire) -> Check<Wire> {
    list(&[text(name)?, body, text("public")?])
}
fn fixture(source: &str) -> Check<Wire> {
    let digit = list(&[text("int")?, int(0), int(9)])?;
    let zero = list(&[text("int")?, int(0), int(0)])?;
    let field = list(&[text("x")?, text("digit")?])?;
    let arg = list(&[text("record")?, list(&[field])?])?;
    let types = list(&[ty("arg", arg)?, ty("digit", digit)?, ty("zero", zero)?])?;
    let limits = [
        1024, 10000, 10000000, 64, 1000000, 1, 1, 20, 50000, 0, 0, 0, 1024, 0, 5, 0, 0, 1, 500, 10,
    ];
    list(&[
        text("VL1.2")?,
        text("demo")?,
        text("dep")?,
        blob(source.as_bytes())?,
        text("audit")?,
        text("finite")?,
        types,
        text("arg")?,
        text("zero")?,
        list(&[])?,
        list(&[])?,
        list(&[])?,
        list(&[])?,
        list(&limits.map(nat))?,
        text("sample")?,
    ])
}
fn equal(w: &[u8], hex: &str) -> Check<()> {
    use std::fmt::Write;
    let mut s = String::new();
    for x in w {
        write!(&mut s, "{x:02x}").map_err(|_| "E_HEX")?;
    }
    s.push('\n');
    need(s == hex, "E_WIRE")
}
#[test]
fn original_c1_wire() -> Check<()> {
    let m = fixture(include_str!("fixtures/evidence/finite.vl"))?;
    let c = list(&[text("finite")?, nat(10)])?;
    equal(&m, include_str!("fixtures/evidence/manifest.hex"))?;
    equal(&c, include_str!("fixtures/evidence/certificate.hex"))?;
    equal(
        &list(&[text("VLP1")?, blob(&m)?, blob(&c)?])?,
        include_str!("fixtures/evidence/plan.hex"),
    )
}
#[test]
fn tolerance_rounding() -> Check<()> {
    for n in 0..=20i64 {
        for pct in 0..=100i64 {
            let x = pct.checked_mul(n).ok_or("E_SIZE")?;
            for f in 0..=n {
                let left = f.checked_mul(100).ok_or("E_SIZE")? > x;
                need(
                    left == (f > x.checked_div(100).ok_or("E_DIV")?),
                    "E_THRESHOLD",
                )?;
            }
        }
    }
    Ok(())
}
