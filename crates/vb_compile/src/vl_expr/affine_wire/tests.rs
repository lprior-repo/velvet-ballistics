use super::verify;

// Python verifier.affine.generate fixture. Two signed premises imply 7 - i >= 0.
const WIRE: &[u8] = &[
    9, 0, 0, 0, 4, 7, 0, 0, 0, 8, 115, 121, 109, 98, 111, 108, 105, 99, 7, 0, 0, 0, 7, 97, 102,
    102, 105, 110, 101, 49, 9, 0, 0, 0, 0, 9, 0, 0, 0, 1, 9, 0, 0, 0, 3, 17, 0, 0, 0, 0, 0, 0, 0,
    0, 17, 0, 0, 0, 0, 0, 0, 0, 1, 9, 0, 0, 0, 2, 9, 0, 0, 0, 2, 17, 0, 0, 0, 0, 0, 0, 0, 0, 17, 0,
    0, 0, 0, 0, 0, 0, 1, 9, 0, 0, 0, 2, 17, 0, 0, 0, 0, 0, 0, 0, 1, 17, 0, 0, 0, 0, 0, 0, 0, 1,
];
const GOALS: &[u8] = &[
    86, 71, 79, 49, 0, 0, 0, 1, 0, 3, 0, 2, 0, 0, 0, 0, 0, 0, 0, 7, 0, 0, 0, 0, 0, 0, 0, 0, 255,
    255, 255, 255, 255, 255, 255, 255, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 255, 255,
    255, 255, 255, 255, 255, 255, 0, 0, 0, 0, 0, 0, 0, 7, 255, 255, 255, 255, 255, 255, 255, 255,
    0, 0, 0, 0, 0, 0, 0, 0,
];

#[test]
fn generated_certificate() {
    assert_eq!(verify(WIRE, GOALS), Ok(()));
}

#[test]
fn reject_truncation_and_suffixes() {
    for i in 0..WIRE.len() {
        assert!(verify(WIRE.get(..i).unwrap_or_default(), GOALS).is_err());
    }
    for i in 0..GOALS.len() {
        assert!(verify(WIRE, GOALS.get(..i).unwrap_or_default()).is_err());
    }
    assert!(verify(&[WIRE, &[0]].concat(), GOALS).is_err());
    assert!(verify(WIRE, &[GOALS, &[0]].concat()).is_err());
}

#[test]
fn single_byte_mutations() {
    for position in 0..WIRE.len() {
        let mut bad = WIRE.to_vec();
        if let Some(byte) = bad.get_mut(position) {
            *byte ^= 1;
        }
        assert!(verify(&bad, GOALS).is_err(), "wire byte {position}");
    }
}

#[test]
fn reject_changed_goal_and_unsorted_premises() -> Result<(), &'static str> {
    let mut bad = GOALS.to_vec();
    *bad.get_mut(19).ok_or("constant")? = 6;
    assert_eq!(verify(WIRE, &bad), Err("E_UNPROVED"));
    let (header, rows) = GOALS.split_at_checked(36).ok_or("header")?;
    let (a, b) = rows.split_at_checked(24).ok_or("premises")?;
    for parts in [[header, b, a], [header, b, b], [header, a, a]] {
        assert_eq!(verify(WIRE, &parts.concat()), Err("E_EVIDENCE"));
    }
    Ok(())
}

#[test]
fn reject_excessive_dimensions() -> Result<(), &'static str> {
    for (position, byte) in [(5, 1), (9, 66), (9, 0), (10, 1)] {
        let mut bad = GOALS.to_vec();
        *bad.get_mut(position).ok_or("index")? = byte;
        assert_eq!(verify(WIRE, &bad), Err("E_LIMIT"));
    }
    Ok(())
}
