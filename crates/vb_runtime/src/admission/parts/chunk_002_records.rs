#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct RunAdmission {
    artifact_digest: WorkflowDigest,
    run_id: RunId,
    granted_capabilities: CapabilitySet,
    policy: RuntimePolicy,
    policy_pin: RunPolicyPin,
    input_digest: RunInputBinding,
    budget: Option<AggregateResourceBudget>,
    tenant: Option<TenantId>,
    idempotency_attested: Box<[ActionId]>,
    ir_compat_decision: Option<Box<CompatDecision>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AdmissionBudgetRequest {
    pub requested: AggregateResourceBudget,
    pub available: AggregateResourceCapacity,
    pub policy: BoundednessPolicy,
}

impl RunAdmission {
    pub fn new(
        digest: WorkflowDigest,
        run_id: RunId,
        caps: CapabilitySet,
        policy: RuntimePolicy,
    ) -> Self {
        Self {
            artifact_digest: digest,
            run_id,
            granted_capabilities: caps,
            policy,
            policy_pin: RunPolicyPin::Unverified,
            input_digest: RunInputBinding::LegacyUnbound,
            budget: None,
            tenant: None,
            idempotency_attested: Box::new([]),
            ir_compat_decision: None,
        }
    }

    pub fn with_idempotency_evidence(
        digest: WorkflowDigest,
        run_id: RunId,
        caps: CapabilitySet,
        policy: RuntimePolicy,
        idempotency_attested: Box<[ActionId]>,
    ) -> Self {
        Self {
            artifact_digest: digest,
            run_id,
            granted_capabilities: caps,
            policy,
            policy_pin: RunPolicyPin::Unverified,
            input_digest: RunInputBinding::LegacyUnbound,
            budget: None,
            tenant: None,
            idempotency_attested,
            ir_compat_decision: None,
        }
    }

    pub fn with_budget(
        digest: WorkflowDigest,
        run_id: RunId,
        caps: CapabilitySet,
        policy: RuntimePolicy,
        budget: AggregateResourceBudget,
    ) -> Self {
        Self {
            artifact_digest: digest,
            run_id,
            granted_capabilities: caps,
            policy,
            policy_pin: RunPolicyPin::Unverified,
            input_digest: RunInputBinding::LegacyUnbound,
            budget: Some(budget),
            tenant: None,
            idempotency_attested: Box::new([]),
            ir_compat_decision: None,
        }
    }

    pub(crate) fn with_policy_pin(mut self, policy_pin: RunPolicyPin) -> Self {
        self.policy_pin = policy_pin;
        self
    }

    pub(crate) fn with_input_digest(mut self, input_digest: RunInputBinding) -> Self {
        self.input_digest = input_digest;
        self
    }

    #[must_use]
    pub fn input_digest(&self) -> RunInputBinding {
        self.input_digest
    }

    pub(crate) fn with_attached_budget(mut self, budget: AggregateResourceBudget) -> Self {
        self.budget = Some(budget);
        self
    }

    pub(crate) fn with_tenant(mut self, tenant: TenantId) -> Self {
        self.tenant = Some(tenant);
        self
    }

    pub(crate) fn with_ir_compat_decision(mut self, decision: CompatDecision) -> Self {
        self.ir_compat_decision = Some(Box::new(decision));
        self
    }

    #[must_use]
    pub fn artifact_digest(&self) -> WorkflowDigest {
        self.artifact_digest
    }

    #[must_use]
    pub fn run_id(&self) -> RunId {
        self.run_id
    }

    #[must_use]
    pub fn granted_capabilities(&self) -> &CapabilitySet {
        &self.granted_capabilities
    }

    #[must_use]
    pub fn policy(&self) -> RuntimePolicy {
        self.policy
    }

    #[must_use]
    pub fn policy_pin(&self) -> RunPolicyPin {
        self.policy_pin
    }

    #[must_use]
    pub const fn budget(&self) -> Option<AggregateResourceBudget> {
        self.budget
    }

    #[must_use]
    pub const fn tenant(&self) -> Option<TenantId> {
        self.tenant
    }

    #[must_use]
    pub fn ir_compat_decision(&self) -> Option<CompatDecision> {
        self.ir_compat_decision.as_deref().copied()
    }

    #[must_use]
    pub fn remaining_budget(&self) -> Option<RemainingBudget> {
        self.budget.as_ref().map(RemainingBudget::from_budget)
    }

    #[must_use]
    pub fn idempotency_attested(&self) -> &[ActionId] {
        &self.idempotency_attested
    }
}
