# Sourced by check-flux-guards.sh after the strict guard expansion audit.
checkpoint=crates/vb_runtime/src/run_checkpoint
image=$checkpoint/image_identity.rs
position=$checkpoint/retry_guard.rs
check_restore_caller image_identity "$checkpoint/support.rs" 'pub(super) fn validate_checkpoint_identity'
check_restore_caller retry_guard "$checkpoint/support.rs" 'pub(super) fn validate_checkpoint_retry_authority'
grep -Fxq 'mod retry_guard;' "$checkpoint.rs"
grep -Fxq 'mod image_identity;' "$checkpoint.rs"
rustc --edition 2024 --test verification/flux/checkpoint.rs -o "$work/checkpoint-test"
"$work/checkpoint-test"
jq -e '[.functions[].def_path] | contains(["image_identity::classify", "retry_guard::position"])' "$work/log/guards-timings.json" >/dev/null
grep -Fxq 'fn(bool[pending], u16[pc], u16[retry], usize[attempts], usize[states]) -> Position[(if ((pc != retry) || !pending) { Position::WrongStep } else { (if (states != attempts) { Position::WrongCount } else { Position::CheckAdmission }) })]' "$work/log/guards.retry_guard-position.fhir"
grep -Fxq 'fn(u16[version], bool[workflow], bool[artifact], bool[run], (usize[steps], usize[slots]), (usize[nodes], usize[values])) -> Identity[(if (version != 3) { Identity::Version } else { (if (workflow == false) { Identity::Workflow } else { (if !artifact { Identity::Artifact } else { (if !run { Identity::Run } else { (if ((steps != nodes) || (slots != values)) { Identity::Dimensions } else { Identity::Matches }) }) }) }) })]' "$work/log/guards.image_identity-classify.fhir"
mutant "$position" '    if !pending || pc != retry {' '    if !pending && pc != retry {' retry_wrong_pc
mutant "$position" '    } else if attempts != states {' '    } else if attempts < states {' retry_extra_attempts
mutant "$position" '        Position::WrongStep' '        Position::WrongCount' retry_error_order
mutant "$image" '    } else if !workflow {' '    } else if !workflow && artifact {' image_error_order
mutant "$image" '    } else if frame.0 != plan.0 || frame.1 != plan.1 {' '    } else if frame.1 != plan.1 {' image_wrong_steps
mutant "$image" '    } else if frame.0 != plan.0 || frame.1 != plan.1 {' '    } else if frame.0 != plan.0 {' image_wrong_slots
