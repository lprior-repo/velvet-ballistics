#![forbid(unsafe_code)]

#[path = "shipping_ingress_matrix/failure_matrix.rs"]
mod failure_matrix;
#[path = "shipping_ingress_matrix/ingress_matrix.rs"]
mod ingress_matrix;
#[path = "shipping_open_wait_reentry/plan.rs"]
mod plan;
#[path = "shipping_ingress_matrix/source_matrix.rs"]
mod source_matrix;
#[path = "shipping_ingress_matrix/support.rs"]
mod support;
#[path = "shipping_ingress_matrix/suspension_matrix.rs"]
mod suspension_matrix;
