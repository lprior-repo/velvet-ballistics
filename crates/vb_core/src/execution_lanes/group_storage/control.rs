use super::GroupControl;
use crate::execution_lanes::{
    AbortReason, GroupError, LaneCompletion, LaneToken, PreparedGroupEvent,
};

#[doc = r###"```compile_fail,E0596
use vb_core::execution_lanes::{ActiveGroup, GroupControl};
fn replace(mut active: ActiveGroup<'_>, replacement: GroupControl) {
    let _old = std::mem::replace(&mut *active, replacement);
}
```"###]
pub struct ActiveGroup<'a> {
    control: &'a mut GroupControl,
}

impl<'a> ActiveGroup<'a> {
    pub(super) fn new(control: &'a mut GroupControl) -> Self {
        Self { control }
    }

    pub fn prepare_admit(&mut self) -> Result<PreparedGroupEvent<'_>, GroupError> {
        self.control.prepare_admit()
    }

    pub fn prepare_completion(
        &mut self,
        token: LaneToken,
        outcome: LaneCompletion,
    ) -> Result<PreparedGroupEvent<'_>, GroupError> {
        self.control.prepare_completion(token, outcome)
    }

    pub fn prepare_drain(
        &mut self,
        token: LaneToken,
    ) -> Result<PreparedGroupEvent<'_>, GroupError> {
        self.control.prepare_drain(token)
    }

    pub fn prepare_abort(
        &mut self,
        reason: AbortReason,
    ) -> Result<PreparedGroupEvent<'_>, GroupError> {
        self.control.prepare_abort(reason)
    }
}

impl core::ops::Deref for ActiveGroup<'_> {
    type Target = GroupControl;

    fn deref(&self) -> &Self::Target {
        self.control
    }
}
