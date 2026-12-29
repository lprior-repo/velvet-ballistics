# Sourced after the isolated mutation gate defines both helpers.
kernel_mutant recovery_optional_header vb_storage/src/recovery/complete_scalar/driver/events/admission/prefix_guard.rs \
    '&& seq == p.next' '&& seq <= p.next' 'accept a stale header position'
kernel_mutant recovery_optional_header vb_storage/src/recovery/complete_scalar/driver/events/admission/prefix_guard.rs \
    '            !p.compatibility' '            !p.tenant' 'use tenant history for compatibility'
kernel_mutant recovery_optional_header vb_storage/src/recovery/complete_scalar/driver/events/admission/prefix_guard.rs \
    'open(p, seq) && p.budgeted' 'open(p, seq) || p.budgeted' 'accept an origin without a budget'
caller_mutant vb_storage/src/recovery/complete_scalar/driver/events/admission.rs \
    'prefix_guard::optional(self.prefix(), seq, compatibility)' 'prefix_guard::optional(self.prefix(), seq, !compatibility)' valid_optional_admission 'invert optional event kind'
caller_mutant vb_storage/src/recovery/complete_scalar/driver/events/admission.rs \
    'prefix_guard::origin(self.prefix(), seq)' 'prefix_guard::origin(self.prefix(), self.next_admission_seq)' valid_budget_origin 'ignore incoming origin sequence'
caller_mutant vb_storage/src/recovery/complete_scalar/driver/events/admission.rs \
    'budgeted: self.budgeted_admission,' 'budgeted: self.admitted,' prefix 'substitute admission for budget eligibility'
