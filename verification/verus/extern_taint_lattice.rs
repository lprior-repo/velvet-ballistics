// `crates/vb_core/src/value/taint.rs:16-22` (5 variants, discriminants
// of `crates/vb_core/src/value/taint.rs:75-91`. The remaining helpers
//   - Production `Taint` enum (Clean=0, DerivedFromSecret=1, Secret=2,
//                              <- crates/vb_core/src/value/taint.rs:16-22
//   - Production `join_taint(a, b) -> Taint`
//                              <- crates/vb_core/src/value/taint.rs:75-91
//                                 modeled on crates/vb_core/src/value/taint.rs:76-82, 83-89)
use vstd::prelude::*;

verus! {

#[verifier::external]
#[path = "production_inner/taint_lattice_production.rs"]
#[allow(dead_code, non_snake_case)]
pub mod prod_src;

pub use prod_src::Taint;
pub use prod_src::taint_rank;
pub use prod_src::join_taint;
pub use prod_src::join_many;
pub use prod_src::is_commutative;
pub use prod_src::is_associative;
pub use prod_src::is_idempotent;
pub use prod_src::has_identity;
pub use prod_src::secret_never_downgrades;
pub use prod_src::derived_never_downgrades;
pub use prod_src::all_lattice_laws;

}
