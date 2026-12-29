use super::{CommandFlags, IpcCommand, IpcError};
use crate::{IpcFrameHeader, MaxPayloadBytes};
use std::num::NonZeroUsize;

#[test]
fn header_model_replays_tlc_precedence() -> Result<(), Box<dyn std::error::Error>> {
    let limit = MaxPayloadBytes::new(NonZeroUsize::new(7).ok_or("zero limit")?);
    let mut seen = std::collections::BTreeSet::new();
    for row in include_str!("../../tests/fixtures/ipc_header.txt").lines() {
        let mut fields = row.split('|');
        let [
            Some(name),
            Some(tag),
            Some(mask),
            Some(faults),
            Some(flags),
            Some(outcome),
            None,
        ] = std::array::from_fn(|_| fields.next())
        else {
            return Err("invalid header row".into());
        };
        let tag = tag.parse::<u16>()?;
        let faults = faults.parse::<u8>()?;
        let flags = flags.parse::<u16>()?;
        check_condition!(seen.insert((tag, faults, flags)), "{row}");
        let command = IpcCommand::from_u16(tag)?;
        if name == "UnknownCommand" {
            check_assert_eq!(command, IpcCommand::UnknownCommand(tag));
        } else {
            check_assert_eq!(format!("{command:?}"), name);
        }
        check_assert_eq!(CommandFlags::valid_mask(command), mask.parse::<u16>()?);
        let length = if faults & 8 == 0 { 7u32 } else { 8 };
        let correlation = 0x123456789abcdef0u64;
        let mut bytes = [0u8; 24];
        if faults & 1 == 0 {
            bytes[..4].copy_from_slice(b"TLBV");
        }
        if faults & 2 == 0 {
            bytes[4] = 1;
        }
        bytes[6..8].copy_from_slice(&tag.to_le_bytes());
        bytes[8..10].copy_from_slice(&flags.to_le_bytes());
        bytes[10] = u8::from(faults & 4 != 0);
        bytes[12..20].copy_from_slice(&correlation.to_le_bytes());
        bytes[20..].copy_from_slice(&length.to_le_bytes());
        let expected = match outcome {
            "Magic" => Err(IpcError::InvalidMagic { actual: 0 }),
            "Version" => Err(IpcError::UnsupportedVersion { actual: 0 }),
            "Reserved" => Err(IpcError::ReservedNonZero { actual: 1 }),
            "Length" => Err(IpcError::PayloadTooLarge {
                actual: 8,
                limit: 7,
            }),
            "ReservedFlags" => Err(IpcError::ReservedBitsSet {
                command,
                actual: flags,
                reserved_mask: 0xff00,
            }),
            "Flags" => Err(IpcError::InvalidCommandFlags { command, flags }),
            "Deliver" => Ok(IpcFrameHeader::new(command, flags, correlation, length)),
            _ => return Err(format!("unknown decode outcome: {row}").into()),
        };
        let actual = IpcFrameHeader::decode(&bytes, limit);
        check_assert_eq!(actual, expected, "{row}");
        if let Ok(header) = actual {
            check_assert_eq!(header.encode()?, bytes, "{row}");
        }
    }
    check_assert_eq!(seen.len(), 17 * 9 + 15 * 3);
    Ok(())
}
