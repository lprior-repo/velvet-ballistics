use vb_ipc::IpcCommand;

#[test]
fn test_eleven_commands_parse_ok() {
    for i in 1..=11 {
        let result = IpcCommand::from_u16(i);
        assert!(
            result.is_ok(),
            "Expected Ok for command {}, got {:?}",
            i,
            result
        );
    }
}

#[test]
fn test_removed_commands_return_unknown_command() {
    for i in 12..=16 {
        assert_eq!(
            IpcCommand::from_u16(i),
            Ok(IpcCommand::UnknownCommand(i)),
            "Expected Ok(UnknownCommand({i})) for removed command {i}"
        );
    }
}

#[test]
fn test_roundtrip_all_commands() {
    let commands = [
        IpcCommand::SubmitRun,
        IpcCommand::SubmitRunInline,
        IpcCommand::CancelRun,
        IpcCommand::InspectRun,
        IpcCommand::ListEvents,
        IpcCommand::AnswerAsk,
        IpcCommand::CompleteAction,
        IpcCommand::FailAction,
        IpcCommand::DrainTrace,
        IpcCommand::Health,
        IpcCommand::Shutdown,
    ];

    for cmd in commands {
        let encoded = cmd.as_u16();
        let decoded = IpcCommand::from_u16(encoded);
        assert_eq!(
            decoded,
            Ok(cmd),
            "Roundtrip failed for {:?}: encoded={}, decoded={:?}",
            cmd,
            encoded,
            decoded
        );
    }
}

#[test]
fn test_as_u16_in_valid_range() {
    let commands = [
        IpcCommand::SubmitRun,
        IpcCommand::SubmitRunInline,
        IpcCommand::CancelRun,
        IpcCommand::InspectRun,
        IpcCommand::ListEvents,
        IpcCommand::AnswerAsk,
        IpcCommand::CompleteAction,
        IpcCommand::FailAction,
        IpcCommand::DrainTrace,
        IpcCommand::Health,
        IpcCommand::Shutdown,
    ];

    for cmd in commands {
        let val = cmd.as_u16();
        assert!(
            (1..=11).contains(&val),
            "as_u16({:?}) = {} is out of range 1-11",
            cmd,
            val
        );
    }
}

#[test]
fn test_exactly_eleven_variants() {
    let variants = [
        IpcCommand::SubmitRun,
        IpcCommand::SubmitRunInline,
        IpcCommand::CancelRun,
        IpcCommand::InspectRun,
        IpcCommand::ListEvents,
        IpcCommand::AnswerAsk,
        IpcCommand::CompleteAction,
        IpcCommand::FailAction,
        IpcCommand::DrainTrace,
        IpcCommand::Health,
        IpcCommand::Shutdown,
    ];

    assert_eq!(
        variants.len(),
        11,
        "Expected exactly 11 IpcCommand variants"
    );
}
