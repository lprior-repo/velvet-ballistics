#![forbid(unsafe_code)]

use serde::{Deserialize, Serialize};

use crate::error::IpcError;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[repr(u16)]
#[non_exhaustive]
pub enum IpcCommand {
    SubmitRun = 1,
    SubmitRunInline = 2,
    CancelRun = 3,
    InspectRun = 4,
    ListEvents = 5,
    AnswerAsk = 6,
    CompleteAction = 7,
    FailAction = 8,
    DrainTrace = 9,
    Health = 10,
    Shutdown = 11,
    SubmitBoundGateDecision = 18,
    UnknownCommand(u16) = 12,
    InspectPendingAsk = 19,
    ListSetAside = 20,
    CommandOutcome = 21,
    ListEventsWithStats = 22,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CommandFlags {
    command: IpcCommand,
    raw: u16,
}

impl CommandFlags {
    #[must_use]
    pub const fn reserved_global_mask() -> u16 {
        0xFF00
    }

    #[must_use]
    pub const fn valid_mask(command: IpcCommand) -> u16 {
        match command {
            IpcCommand::SubmitRun | IpcCommand::SubmitRunInline | IpcCommand::ListEvents => 0x00FF,
            IpcCommand::InspectRun => 0x0003,
            IpcCommand::DrainTrace => 0x0007,
            IpcCommand::CancelRun
            | IpcCommand::AnswerAsk
            | IpcCommand::CompleteAction
            | IpcCommand::FailAction
            | IpcCommand::Health
            | IpcCommand::Shutdown
            | IpcCommand::SubmitBoundGateDecision
            | IpcCommand::InspectPendingAsk
            | IpcCommand::ListSetAside
            | IpcCommand::CommandOutcome
            | IpcCommand::ListEventsWithStats
            | IpcCommand::UnknownCommand(_) => 0x0000,
        }
    }

    pub fn validate(command: IpcCommand, raw: u16) -> Result<Self, IpcError> {
        use crate::flag_policy::Verdict;
        let reserved_mask = Self::reserved_global_mask();
        match crate::flag_policy::classify(raw, reserved_mask, Self::valid_mask(command)) {
            Verdict::Reserved => Err(IpcError::ReservedBitsSet {
                command,
                actual: raw,
                reserved_mask,
            }),
            Verdict::Invalid => Err(IpcError::InvalidCommandFlags {
                command,
                flags: raw,
            }),
            Verdict::Valid => Ok(Self { command, raw }),
        }
    }

    #[must_use]
    pub const fn command(self) -> IpcCommand {
        self.command
    }

    #[must_use]
    pub const fn as_u16(self) -> u16 {
        self.raw
    }
}

impl IpcCommand {
    pub fn from_u16(value: u16) -> Result<Self, IpcError> {
        match value {
            1 => Ok(Self::SubmitRun),
            2 => Ok(Self::SubmitRunInline),
            3 => Ok(Self::CancelRun),
            4 => Ok(Self::InspectRun),
            5 => Ok(Self::ListEvents),
            6 => Ok(Self::AnswerAsk),
            7 => Ok(Self::CompleteAction),
            8 => Ok(Self::FailAction),
            9 => Ok(Self::DrainTrace),
            10 => Ok(Self::Health),
            11 => Ok(Self::Shutdown),
            18 => Ok(Self::SubmitBoundGateDecision),
            19 => Ok(Self::InspectPendingAsk),
            20 => Ok(Self::ListSetAside),
            21 => Ok(Self::CommandOutcome),
            22 => Ok(Self::ListEventsWithStats),
            other => Ok(Self::UnknownCommand(other)),
        }
    }

    #[must_use]
    pub const fn as_u16(self) -> u16 {
        match self {
            Self::SubmitRun => 1,
            Self::SubmitRunInline => 2,
            Self::CancelRun => 3,
            Self::InspectRun => 4,
            Self::ListEvents => 5,
            Self::AnswerAsk => 6,
            Self::CompleteAction => 7,
            Self::FailAction => 8,
            Self::DrainTrace => 9,
            Self::Health => 10,
            Self::Shutdown => 11,
            Self::SubmitBoundGateDecision => 18,
            Self::InspectPendingAsk => 19,
            Self::ListSetAside => 20,
            Self::CommandOutcome => 21,
            Self::ListEventsWithStats => 22,
            Self::UnknownCommand(id) => id,
        }
    }
}

#[cfg(test)]
mod header_model;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn query_wire_tags_require_zero_flags() {
        for (tag, command) in [
            (20, IpcCommand::ListSetAside),
            (21, IpcCommand::CommandOutcome),
            (22, IpcCommand::ListEventsWithStats),
        ] {
            assert_eq!(IpcCommand::from_u16(tag), Ok(command));
            assert_eq!(command.as_u16(), tag);
            assert!(CommandFlags::validate(command, 0).is_ok());
            assert_eq!(
                CommandFlags::validate(command, 1),
                Err(IpcError::InvalidCommandFlags { command, flags: 1 })
            );
            assert_eq!(
                CommandFlags::validate(command, 0x0101),
                Err(IpcError::ReservedBitsSet {
                    command,
                    actual: 0x0101,
                    reserved_mask: 0xFF00,
                })
            );
        }
    }

    #[test]
    fn command_flags_as_u16_returns_validated_bits() -> proptest::test_runner::TestCaseResult {
        let zero = CommandFlags::validate(IpcCommand::SubmitRun, 0x0000)?;
        proptest::prop_assert_eq!(zero.as_u16(), 0x0000);
        let non_trivial = CommandFlags::validate(IpcCommand::SubmitRun, 0x00A5)?;
        proptest::prop_assert_eq!(non_trivial.as_u16(), 0x00A5);
        proptest::prop_assert_eq!(non_trivial.command(), IpcCommand::SubmitRun);
        Ok(())
    }
}
