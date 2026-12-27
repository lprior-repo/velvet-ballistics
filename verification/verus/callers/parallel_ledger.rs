const CALLS: [&str; 1] = ["parallel_ledger::after"];

#[path = "crates/vb_runtime/src/recovery/full/frame_counters.rs"]
mod frame_counters {
impl Ledger {
    fn observe_group(&mut self, step: StepIdx, plan: &CompiledWorkflow) -> Option<()> {
        let lanes = match &plan.node(step)?.kind {
            K::TogetherStart { branches, join } => {
                let branches = u16::try_from(branches.len()).ok()?;
                self.groups.push(OpenGroup {
                    start: step,
                    join: *join,
                    branches,
                });
                Lanes::Open(branches)
            }
            K::TogetherJoin { .. } => {
                let group = self.groups.pop().filter(|group| group.join == step)?;
                Lanes::Close(group.branches)
            }
            _ => Lanes::Keep,
        };
        self.parallel = parallel_ledger::after(self.parallel, lanes)?;
        Some(())
    }

    fn abandon_groups(&mut self, failed: StepIdx, handler: StepIdx) -> Option<()> {
        for group in &self.groups {
            if group.is_abandoned_by(failed, handler) {
                self.parallel =
                    parallel_ledger::after(self.parallel, Lanes::Close(group.branches))?;
            }
        }
        self.groups
            .retain(|group| !group.is_abandoned_by(failed, handler));
        Some(())
    }

}
}
