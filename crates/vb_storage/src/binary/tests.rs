use crate::binary::*;
use crate::constants::DIGEST_BYTES;
use crate::error::JournalError;

#[test]
fn u16_roundtrip_zero() -> crate::test_assertions::TestResult {
    let mut buf = [0u8; 4];
    write_u16(&mut buf, 0, 0)?;
    check_assert_eq!(read_u16(&buf, 0)?, 0u16);
    Ok(())
}

#[test]
fn u16_roundtrip_max() -> crate::test_assertions::TestResult {
    let mut buf = [0u8; 4];
    write_u16(&mut buf, 0, u16::MAX)?;
    check_assert_eq!(read_u16(&buf, 0)?, u16::MAX);
    Ok(())
}

#[test]
fn u16_roundtrip_at_end_of_buffer() -> crate::test_assertions::TestResult {
    let mut buf = [0u8; 6];
    write_u16(&mut buf, 4, 0xABCD)?;
    check_assert_eq!(read_u16(&buf, 4)?, 0xABCDu16);
    Ok(())
}

#[test]
fn u16_roundtrip_various_values() -> crate::test_assertions::TestResult {
    let mut buf = [0u8; 8];
    for &val in &[1u16, 256, 0x1234, 0xFFFF, 0x0001] {
        buf.fill(0);
        write_u16(&mut buf, 0, val)?;
        check_assert_eq!(read_u16(&buf, 0)?, val, "roundtrip failed for {val:#06x}");
    }
    Ok(())
}

#[test]
fn u16_read_rejects_offset_at_boundary() {
    let buf = [0u8; 2];
    let result = read_u16(&buf, 2);
    assert!(
        matches!(result, Err(JournalError::UnexpectedEof)),
        "reading past buffer must yield UnexpectedEof, got {result:?}"
    );
}

#[test]
fn u16_read_rejects_offset_one_from_end() {
    let buf = [0u8; 3];
    let result = read_u16(&buf, 2);
    assert!(
        matches!(result, Err(JournalError::UnexpectedEof)),
        "reading with only 1 byte remaining must yield UnexpectedEof, got {result:?}"
    );
}

#[test]
fn u16_write_rejects_offset_at_boundary() {
    let mut buf = [0u8; 2];
    let result = write_u16(&mut buf, 2, 0);
    assert!(
        matches!(result, Err(JournalError::UnexpectedEof)),
        "writing past buffer must yield UnexpectedEof, got {result:?}"
    );
}

#[test]
fn u16_read_rejects_empty_buffer() {
    let buf: [u8; 0] = [];
    let result = read_u16(&buf, 0);
    assert!(
        matches!(result, Err(JournalError::UnexpectedEof)),
        "empty buffer must yield UnexpectedEof, got {result:?}"
    );
}

#[test]
fn u32_roundtrip_zero() -> crate::test_assertions::TestResult {
    let mut buf = [0u8; 8];
    write_u32(&mut buf, 0, 0)?;
    check_assert_eq!(read_u32(&buf, 0)?, 0u32);
    Ok(())
}

#[test]
fn u32_roundtrip_max() -> crate::test_assertions::TestResult {
    let mut buf = [0u8; 8];
    write_u32(&mut buf, 0, u32::MAX)?;
    check_assert_eq!(read_u32(&buf, 0)?, u32::MAX);
    Ok(())
}

#[test]
fn u32_roundtrip_various_values() -> crate::test_assertions::TestResult {
    let mut buf = [0u8; 8];
    for &val in &[1u32, 0x01020304, 0x80000000, 0x7FFFFFFF, 42] {
        buf.fill(0);
        write_u32(&mut buf, 0, val)?;
        check_assert_eq!(read_u32(&buf, 0)?, val, "roundtrip failed for {val:#010x}");
    }
    Ok(())
}

#[test]
fn u32_roundtrip_at_nonzero_offset() -> crate::test_assertions::TestResult {
    let mut buf = [0u8; 12];
    write_u32(&mut buf, 4, 0xDEADBEEF)?;
    check_assert_eq!(read_u32(&buf, 4)?, 0xDEADBEEFu32);
    check_assert_eq!(&buf[0..4], &[0, 0, 0, 0]);
    check_assert_eq!(&buf[8..12], &[0, 0, 0, 0]);
    Ok(())
}

#[test]
fn u32_read_rejects_offset_three_from_end() {
    let buf = [0u8; 6];
    let result = read_u32(&buf, 3);
    assert!(
        matches!(result, Err(JournalError::UnexpectedEof)),
        "reading with only 3 bytes remaining must yield UnexpectedEof, got {result:?}"
    );
}

#[test]
fn u32_write_rejects_offset_at_boundary() {
    let mut buf = [0u8; 4];
    let result = write_u32(&mut buf, 4, 0);
    assert!(
        matches!(result, Err(JournalError::UnexpectedEof)),
        "writing past buffer must yield UnexpectedEof, got {result:?}"
    );
}

#[test]
fn u64_roundtrip_zero() -> crate::test_assertions::TestResult {
    let mut buf = [0u8; 16];
    write_u64(&mut buf, 0, 0)?;
    check_assert_eq!(read_u64(&buf, 0)?, 0u64);
    Ok(())
}

#[test]
fn u64_roundtrip_max() -> crate::test_assertions::TestResult {
    let mut buf = [0u8; 16];
    write_u64(&mut buf, 0, u64::MAX)?;
    check_assert_eq!(read_u64(&buf, 0)?, u64::MAX);
    Ok(())
}

#[test]
fn u64_roundtrip_various_values() -> crate::test_assertions::TestResult {
    let mut buf = [0u8; 16];
    for &val in &[1u64, 256, 0x123456789ABCDEF0, u64::MAX / 2] {
        buf.fill(0);
        write_u64(&mut buf, 0, val)?;
        check_assert_eq!(read_u64(&buf, 0)?, val, "roundtrip failed for {val:#018x}");
    }
    Ok(())
}

#[test]
fn u64_roundtrip_at_nonzero_offset() -> crate::test_assertions::TestResult {
    let mut buf = [0u8; 24];
    write_u64(&mut buf, 8, 0xCAFEBABE_DEADBEEF)?;
    check_assert_eq!(read_u64(&buf, 8)?, 0xCAFEBABE_DEADBEEFu64);
    Ok(())
}

#[test]
fn u64_read_rejects_offset_seven_from_end() {
    let buf = [0u8; 14];
    let result = read_u64(&buf, 7);
    assert!(
        matches!(result, Err(JournalError::UnexpectedEof)),
        "reading with only 7 bytes remaining must yield UnexpectedEof, got {result:?}"
    );
}

#[test]
fn u64_write_rejects_offset_near_boundary() {
    let mut buf = [0u8; 8];
    let result = write_u64(&mut buf, 1, 0);
    assert!(
        matches!(result, Err(JournalError::UnexpectedEof)),
        "writing with only 7 bytes available must yield UnexpectedEof, got {result:?}"
    );
}

#[test]
fn write_digest_roundtrip_in_full_header() -> crate::test_assertions::TestResult {
    let mut buf = [0u8; 60];
    let digest = [0xAB; DIGEST_BYTES];
    write_digest(&mut buf, &digest)?;
    let written = &buf[24..56];
    check_assert_eq!(written, &digest);
    check_condition!(
        buf.iter().take(24).all(|&b| b == 0),
        "prefix must be zeroed"
    );
    check_condition!(
        buf.iter().skip(56).all(|&b| b == 0),
        "suffix must be zeroed"
    );
    Ok(())
}

#[test]
fn write_digest_all_zero() -> crate::test_assertions::TestResult {
    let mut buf = [0u8; 60];
    let digest = [0x00; DIGEST_BYTES];
    write_digest(&mut buf, &digest)?;
    check_condition!(
        buf.iter().all(|&b| b == 0),
        "all-zero digest into all-zero buffer"
    );
    Ok(())
}

#[test]
fn write_digest_rejects_buffer_too_small() {
    let mut buf = [0u8; 55];
    let digest = [0xFF; DIGEST_BYTES];
    let result = write_digest(&mut buf, &digest);
    assert!(
        matches!(result, Err(JournalError::UnexpectedEof)),
        "buffer smaller than 56 bytes must yield UnexpectedEof, got {result:?}"
    );
}

#[test]
fn write_digest_rejects_empty_buffer() {
    let mut buf: [u8; 0] = [];
    let digest = [0xFF; DIGEST_BYTES];
    let result = write_digest(&mut buf, &digest);
    assert!(
        matches!(result, Err(JournalError::UnexpectedEof)),
        "empty buffer must yield UnexpectedEof, got {result:?}"
    );
}

#[test]
fn u16_writes_little_endian() -> crate::test_assertions::TestResult {
    let mut buf = [0u8; 2];
    write_u16(&mut buf, 0, 0x0102)?;
    check_assert_eq!(buf[0], 0x02);
    check_assert_eq!(buf[1], 0x01);
    Ok(())
}

#[test]
fn u32_writes_little_endian() -> crate::test_assertions::TestResult {
    let mut buf = [0u8; 4];
    write_u32(&mut buf, 0, 0x01020304)?;
    check_assert_eq!(buf[0], 0x04);
    check_assert_eq!(buf[1], 0x03);
    check_assert_eq!(buf[2], 0x02);
    check_assert_eq!(buf[3], 0x01);
    Ok(())
}

#[test]
fn u64_writes_little_endian() -> crate::test_assertions::TestResult {
    let mut buf = [0u8; 8];
    write_u64(&mut buf, 0, 0x0102030405060708)?;
    check_assert_eq!(buf[0], 0x08);
    check_assert_eq!(buf[7], 0x01);
    Ok(())
}

#[test]
fn multiple_writes_in_same_buffer() -> crate::test_assertions::TestResult {
    let mut buf = [0u8; 14];
    write_u16(&mut buf, 0, 0x1234)?;
    write_u32(&mut buf, 2, 0xDEADBEEF)?;
    write_u64(&mut buf, 6, 0xCAFEBABE_DEADBEEF)?;
    check_assert_eq!(read_u16(&buf, 0)?, 0x1234u16);
    check_assert_eq!(read_u32(&buf, 2)?, 0xDEADBEEFu32);
    check_assert_eq!(read_u64(&buf, 6)?, 0xCAFEBABE_DEADBEEFu64);
    Ok(())
}

// Independent radix-256 oracle: vary every byte in every lane and truncate
// at every boundary. Neither direction depends on the other codec.
#[test]
fn fixed_width_lane_properties() -> crate::test_assertions::TestResult {
    for lane in 0..8 {
        for digit in u8::MIN..=u8::MAX {
            let mut encoded = [0xa5; 12];
            let field = encoded.get_mut(2..10).ok_or("missing test field")?;
            field.fill(0);
            *field.get_mut(lane).ok_or("missing test lane")? = digit;
            let value = u64::from(digit).rotate_left(u32::try_from(lane)?.saturating_mul(8));
            for end in 2..=12 {
                let bytes = encoded.get(..end).ok_or("missing test prefix")?;
                for (width, result) in [
                    (2, read_u16(bytes, 2).map(u64::from)),
                    (4, read_u32(bytes, 2).map(u64::from)),
                    (8, read_u64(bytes, 2)),
                ] {
                    if end < 2 + width {
                        check_condition!(matches!(result, Err(JournalError::UnexpectedEof)));
                    } else {
                        check_assert_eq!(result?, if lane < width { value } else { 0 });
                    }
                }
                let mut actual = [0xa5; 12];
                let prefix = actual.get_mut(..end).ok_or("missing output prefix")?;
                let result = write_u64(prefix, 2, value);
                if end < 10 {
                    check_condition!(matches!(result, Err(JournalError::UnexpectedEof)));
                    check_assert_eq!(actual, [0xa5; 12]);
                } else {
                    result?;
                    check_assert_eq!(actual, encoded);
                }
            }
        }
    }
    let mut bytes = [0x55; 12];
    for result in [
        read_u16(&bytes, usize::MAX).map(|_| ()),
        read_u32(&bytes, usize::MAX).map(|_| ()),
        read_u64(&bytes, usize::MAX).map(|_| ()),
        write_u64(&mut bytes, usize::MAX, 0),
    ] {
        check_condition!(matches!(result, Err(JournalError::UnexpectedEof)));
    }
    check_assert_eq!(bytes, [0x55; 12]);
    Ok(())
}
