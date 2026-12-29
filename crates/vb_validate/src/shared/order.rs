#![forbid(unsafe_code)]

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ValidationPipeline {
    pub gate_07_expression_stack: bool,
    pub gate_08_accessor_paths: bool,
    pub gate_09_slot_references: bool,
    pub gate_10_node_kind_specific: bool,
    pub gate_11_loop_body_graph: bool,
    pub gate_12_action_contracts: bool,
    pub gate_13_no_slot_cycles: bool,
    pub gate_14_slot_type_consistency: bool,
    pub gate_15_determinism_proof: bool,
}

impl Default for ValidationPipeline {
    fn default() -> Self {
        Self::all_gates()
    }
}

impl ValidationPipeline {
    #[must_use]
    pub const fn all_gates() -> Self {
        Self {
            gate_07_expression_stack: true,
            gate_08_accessor_paths: true,
            gate_09_slot_references: true,
            gate_10_node_kind_specific: true,
            gate_11_loop_body_graph: true,
            gate_12_action_contracts: true,
            gate_13_no_slot_cycles: true,
            gate_14_slot_type_consistency: true,
            gate_15_determinism_proof: true,
        }
    }

    // Keep ordering and first-error propagation independent of diagnostic construction.
    pub(crate) fn compose<C, E>(
        &self,
        contracts: Option<C>,
        mut check: impl FnMut(Gate<C>) -> Result<(), E>,
    ) -> Result<(), E> {
        if self.gate_07_expression_stack {
            check(Gate::ExpressionStack)?;
        }
        if self.gate_08_accessor_paths {
            check(Gate::AccessorPaths)?;
        }
        if self.gate_09_slot_references {
            check(Gate::SlotReferences)?;
        }
        if self.gate_10_node_kind_specific {
            check(Gate::NodeKind)?;
        }
        if self.gate_11_loop_body_graph {
            check(Gate::LoopGraph)?;
        }
        if self.gate_13_no_slot_cycles {
            check(Gate::SlotCycles)?;
        }
        if self.gate_14_slot_type_consistency {
            check(Gate::SlotTypes)?;
        }
        if self.gate_15_determinism_proof {
            check(Gate::Determinism)?;
        }
        if let Some(contracts) = contracts.filter(|_| self.gate_12_action_contracts) {
            check(Gate::Contracts(contracts))?;
        }
        Ok(())
    }
}

pub(crate) enum Gate<C> {
    ExpressionStack,
    AccessorPaths,
    SlotReferences,
    NodeKind,
    LoopGraph,
    SlotCycles,
    SlotTypes,
    Determinism,
    Contracts(C),
}

// The production scheduler is independent of the contract payload. Check
// optional dispatch and first refusal for every enabled and failed subset.
#[cfg(kani)]
#[kani::proof]
#[kani::unwind(10)]
fn enabled_gates_stop_at_first_failure() {
    let enabled: [bool; 9] = kani::any();
    let failures: [bool; 9] = kani::any();
    let contracts: Option<u16> = kani::any();
    let pipeline = ValidationPipeline {
        gate_07_expression_stack: enabled[0],
        gate_08_accessor_paths: enabled[1],
        gate_09_slot_references: enabled[2],
        gate_10_node_kind_specific: enabled[3],
        gate_11_loop_body_graph: enabled[4],
        gate_13_no_slot_cycles: enabled[5],
        gate_14_slot_type_consistency: enabled[6],
        gate_15_determinism_proof: enabled[7],
        gate_12_action_contracts: enabled[8],
    };
    let mut expected = (0..9).filter(|&i| enabled[i] && (i != 8 || contracts.is_some()));
    let mut stopped = false;
    let result = pipeline.compose(contracts, |gate| {
        assert!(!stopped);
        let index = match gate {
            Gate::ExpressionStack => 0,
            Gate::AccessorPaths => 1,
            Gate::SlotReferences => 2,
            Gate::NodeKind => 3,
            Gate::LoopGraph => 4,
            Gate::SlotCycles => 5,
            Gate::SlotTypes => 6,
            Gate::Determinism => 7,
            Gate::Contracts(value) => {
                assert_eq!(Some(value), contracts);
                8
            }
        };
        assert_eq!(expected.next(), Some(index));
        stopped = failures[index];
        if stopped { Err(index) } else { Ok(()) }
    });
    let first = (0..9).find(|&i| enabled[i] && failures[i] && (i != 8 || contracts.is_some()));
    assert_eq!(result.err(), first);
    if result.is_ok() {
        assert_eq!(expected.next(), None);
    }
}
