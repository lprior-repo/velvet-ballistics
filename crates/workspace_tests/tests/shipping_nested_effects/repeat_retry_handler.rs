#![forbid(unsafe_code)]

#[path = "repeat_retry_handler/case.rs"]
mod case;
#[path = "repeat_retry_handler/guards.rs"]
mod guards;
#[path = "repeat_retry_handler/immediate.rs"]
mod immediate;
#[path = "repeat_retry_handler/nested_charge.rs"]
mod nested_charge;
#[path = "repeat_retry_handler/owned.rs"]
mod owned;
#[path = "repeat_retry_handler/recovery.rs"]
mod recovery;
