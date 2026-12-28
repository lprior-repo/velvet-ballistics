#![forbid(unsafe_code)]

#[macro_use]
#[path = "common/checks.rs"]
mod checks;

#[path = "workflow_wire/oracle.rs"]
mod oracle;

#[test]
fn workflow_wire_matches_primitive_schema() -> Result<(), Box<dyn std::error::Error>> {
    for tag in u8::MIN..=u8::MAX {
        oracle::check(&[tag])?;
        oracle::check(&[1, tag])?;
    }
    let ids = [
        None,
        Some(0_u16),
        Some(127),
        Some(128),
        Some(16383),
        Some(16384),
        Some(u16::MAX),
    ];
    for handler in ids {
        for slot in ids {
            let bytes = postcard::to_allocvec(&(handler, slot))?;
            for cut in 0..=bytes.len() {
                oracle::check(bytes.get(..cut).ok_or("prefix")?)?;
            }
        }
    }
    Ok(())
}
