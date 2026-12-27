const CALLS: [&str; 1] = [".priority_class"];

#[path = "crates/vb_storage/src/recovery/types/cannot_resume.rs"]
mod cannot_resume {
impl RecoveryCannotResumeState {
    pub const fn unsupported_reason(self) -> &'static str {
        match self.priority_class() {
            Some(class) => priority_reason(class),
            None => "resumable",
        }
    }

}
}
