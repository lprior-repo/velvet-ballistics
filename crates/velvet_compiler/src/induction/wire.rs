use super::{Check, Invariant, Key, Point, Proof, SIZE, Site, need};

const BYTES: usize = 16_777_216;
const EMPTY: &[u8] = b"\x09\0\0\0\0";

fn append(out: &mut Vec<u8>, value: &[u8]) -> Check<()> {
    need(
        out.len()
            .checked_add(value.len())
            .is_some_and(|v| v <= BYTES),
        SIZE,
    )?;
    out.extend_from_slice(value);
    Ok(())
}

fn list(out: &mut Vec<u8>, len: usize) -> Check<()> {
    append(out, &[9])?;
    append(out, &u32::try_from(len).map_err(|_| SIZE)?.to_be_bytes())
}

fn text(out: &mut Vec<u8>, value: &str) -> Check<()> {
    append(out, &[7])?;
    append(
        out,
        &u32::try_from(value.len()).map_err(|_| SIZE)?.to_be_bytes(),
    )?;
    append(out, value.as_bytes())
}

fn header(out: &mut Vec<u8>) -> Check<()> {
    list(out, 4)?;
    text(out, "symbolic")?;
    text(out, "affine1")
}

fn signature(out: &mut Vec<u8>, key: Key, variables: &[String]) -> Check<()> {
    list(out, 4)?;
    list(out, 3)?;
    for n in key.address {
        append(out, &[17])?;
        append(out, &u64::from(n).to_be_bytes())?;
    }
    let point = match key.point {
        Point::Acc => "acc",
        Point::Entry => "entry",
        Point::Head => "head",
        Point::Returned => "returned",
    };
    text(out, point)?;
    list(out, variables.len())?;
    for var in variables {
        text(out, var)?;
    }
    Ok(())
}

fn invariant(out: &mut Vec<u8>, inv: &Invariant) -> Check<()> {
    signature(out, inv.key, &inv.variables)?;
    list(out, inv.rows.len())?;
    for row in &inv.rows {
        list(out, row.len())?;
        for coefficient in row {
            append(out, &[4])?;
            append(out, &coefficient.to_be_bytes())?;
        }
    }
    Ok(())
}

pub(super) fn encode(table: &[Invariant], proof: &Proof) -> Check<Vec<u8>> {
    let mut out = Vec::new();
    header(&mut out)?;
    let affine = proof.affine()?;
    let witnesses = affine
        .strip_prefix(out.as_slice())
        .and_then(|tail| tail.strip_prefix(EMPTY))
        .ok_or("E_FRAME")?;
    list(&mut out, table.len())?;
    for inv in table {
        invariant(&mut out, inv)?;
    }
    append(&mut out, witnesses)?;
    Ok(out)
}

fn take<const N: usize>(input: &mut &[u8]) -> Check<[u8; N]> {
    let (first, rest) = input.split_first_chunk::<N>().ok_or("E_FRAME")?;
    *input = rest;
    Ok(*first)
}

fn length(input: &mut &[u8]) -> Check<usize> {
    need(take::<1>(input)? == [9], "E_FRAME")?;
    usize::try_from(u32::from_be_bytes(take(input)?)).map_err(|_| SIZE)
}

// Match all names and addresses against the trusted scope before allocating
// candidate rows. Proof witnesses are checked by byte-exact regeneration.
pub(super) fn decode(sites: &[Site], mut input: &[u8]) -> Check<Vec<Invariant>> {
    need(
        input.len() <= BYTES && (1..=65536).contains(&sites.len()),
        SIZE,
    )?;
    let mut expected = Vec::new();
    header(&mut expected)?;
    list(&mut expected, sites.len())?;
    input = input.strip_prefix(expected.as_slice()).ok_or("E_FRAME")?;
    let mut table = Vec::new();
    let mut cells = 0usize;
    for site in sites {
        let names = &site.variables;
        need((1..=64).contains(&names.len()), SIZE)?;
        need(names.iter().all(|v| (1..=1024).contains(&v.len())), SIZE)?;
        expected.clear();
        signature(&mut expected, site.key, names)?;
        input = input.strip_prefix(expected.as_slice()).ok_or("E_FRAME")?;
        let height = length(&mut input)?;
        need((1..=256).contains(&height), SIZE)?;
        let width = names.len().checked_add(1).ok_or(SIZE)?;
        cells = cells
            .checked_add(height.checked_mul(width).ok_or(SIZE)?)
            .ok_or(SIZE)?;
        need(cells <= 1_048_576, SIZE)?;
        let mut rows = Vec::new();
        for _ in 0..height {
            need(length(&mut input)? == width, "E_FRAME")?;
            let mut row = Vec::with_capacity(width);
            for _ in 0..width {
                need(take::<1>(&mut input)? == [4], "E_FRAME")?;
                row.push(i64::from_be_bytes(take(&mut input)?));
            }
            rows.push(row);
        }
        table.push(Invariant {
            key: site.key,
            variables: names.clone(),
            rows,
        });
    }
    Ok(table)
}
