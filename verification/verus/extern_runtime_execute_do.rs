#![forbid(unsafe_code)]
#![allow(dead_code)]

use vstd::prelude::*;

#[path = "production_inner/execute_do_production.rs"]
pub mod prod_src;

pub use prod_src::*;
