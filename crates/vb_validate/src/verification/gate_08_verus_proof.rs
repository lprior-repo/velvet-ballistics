#[cfg(test)]
mod verus_unit_tests {
    use crate::ValidationError;
    use crate::gate_08_accessor::validate_gate_08_accessor_path_segments;
    use vb_core::ids::{SlotIdx, StepIdx, SymbolId};
    use vb_core::workflow::{
        AccessorProgram, CompiledNodeKind, PathSegment, ResourceContract, WorkflowDigest,
        WorkflowParts, node,
    };

    fn make_parts(
        slot_count: u16,
        symbols_count: u32,
        accessors: Box<[AccessorProgram]>,
    ) -> WorkflowParts {
        WorkflowParts {
            semantic_source_identity: None,
            source_metadata: None,
            name: Box::from("verus_test"),
            digest: WorkflowDigest::from_bytes([0u8; 32]),
            nodes: Box::new([node(
                StepIdx::ZERO,
                CompiledNodeKind::Finish {
                    result: SlotIdx::ZERO,
                },
                None,
                None,
            )]),
            expressions: Box::new([]),
            accessors,
            constants: Box::new([]),
            slot_count,
            symbols_count,
            entry: StepIdx::ZERO,
            resource_contract: ResourceContract::DEFAULT,
            step_names: Box::new([]),
        }
    }

    #[test]
    fn test_no_panic_on_valid_inputs() {
        let parts = make_parts(
            4,
            8,
            Box::new([
                AccessorProgram {
                    root: SlotIdx::ZERO,
                    path: Box::new([]),
                },
                AccessorProgram {
                    root: SlotIdx::new(3),
                    path: Box::new([PathSegment::Field(SymbolId::new(7)), PathSegment::Index(42)]),
                },
            ]),
        );
        let result = validate_gate_08_accessor_path_segments(&parts);
        assert!(result.is_ok(), "valid inputs should pass");
    }

    #[test]
    fn test_symbol_oob_never_silenced() {
        let parts = make_parts(
            1,
            3,
            Box::new([AccessorProgram {
                root: SlotIdx::ZERO,
                path: Box::new([PathSegment::Field(SymbolId::new(5))]),
            }]),
        );
        let result = validate_gate_08_accessor_path_segments(&parts);
        assert!(result.is_err(), "OOB symbol should produce error");
        match result {
            Err(ValidationError::AccessorSymbolOutOfBounds {
                symbol,
                symbols_count,
                ..
            }) => {
                assert_eq!(symbol, 5);
                assert_eq!(symbols_count, 3);
            }
            _ => panic!("expected AccessorSymbolOutOfBounds"),
        }
    }

    #[test]
    fn test_root_precedence() {
        let parts = make_parts(
            1,
            1,
            Box::new([AccessorProgram {
                root: SlotIdx::new(5),
                path: Box::new([PathSegment::Field(SymbolId::new(5))]),
            }]),
        );
        let result = validate_gate_08_accessor_path_segments(&parts);
        match result {
            Err(ValidationError::AccessorSlotOutOfRange { .. }) => {}
            _ => panic!("root error should take precedence over path error"),
        }
    }

    #[test]
    fn test_typed_error_preservation() {
        let parts_oob_slot = make_parts(
            1,
            1,
            Box::new([AccessorProgram {
                root: SlotIdx::new(10),
                path: Box::new([]),
            }]),
        );
        let r1 = validate_gate_08_accessor_path_segments(&parts_oob_slot);
        assert!(matches!(
            r1,
            Err(ValidationError::AccessorSlotOutOfRange { .. })
        ));

        let parts_oob_symbol = make_parts(
            1,
            1,
            Box::new([AccessorProgram {
                root: SlotIdx::ZERO,
                path: Box::new([PathSegment::Field(SymbolId::new(5))]),
            }]),
        );
        let r2 = validate_gate_08_accessor_path_segments(&parts_oob_symbol);
        assert!(matches!(
            r2,
            Err(ValidationError::AccessorSymbolOutOfBounds { .. })
        ));

        let parts_sentinel = make_parts(
            1,
            0,
            Box::new([AccessorProgram {
                root: SlotIdx::ZERO,
                path: Box::new([PathSegment::Index(u32::MAX)]),
            }]),
        );
        let r3 = validate_gate_08_accessor_path_segments(&parts_sentinel);
        assert!(matches!(
            r3,
            Err(ValidationError::AccessorPathInvalid { .. })
        ));
    }
}
