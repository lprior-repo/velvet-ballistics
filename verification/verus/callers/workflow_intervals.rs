const CALLS: [&str; 2] = ["interval::covers", "interval::compatible"];

#[path = "crates/vb_core/src/workflow/loop_regions.rs"]
mod loop_regions {
impl CompiledLoopRegion {
    fn contains(self, step: StepIdx) -> bool {
        interval::covers(self.body.get(), self.control.get(), step.get())
    }
}
}

#[path = "crates/vb_core/src/workflow/loop_regions/pairing.rs"]
mod pairing {
fn disjoint_or_nested(first: CompiledLoopRegion, second: CompiledLoopRegion) -> bool {
    super::interval::compatible(
        first.body.get(),
        first.control.get(),
        second.body.get(),
        second.control.get(),
    )
}
}
