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
