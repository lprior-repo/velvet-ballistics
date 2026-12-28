const CALLS: [&str; 1] = ["policy_layer::select"];

#[path = "crates/vb_runtime/src/policy.rs"]
mod pin_policy {
impl LivePolicy {
    pub fn configure(&mut self, digest: PolicyDigest, rule: PolicyRule) {
        self.current_live = CurrentLivePolicy::Configured { digest, rule };
    }
}

impl LivePolicy {
    pub fn activate_emergency_deny(&mut self) {
        self.emergency_deny_active = true;
    }
}

impl LivePolicy {
    fn evaluate_layer(
        &self,
        ticket: ActionTicket,
        taint: Taint,
    ) -> RuntimeResult<(DecisionCode, PolicyLayer, InfluenceState)> {
        use policy_layer::Layer;
        let rule = match &self.current_live {
            CurrentLivePolicy::Configured { rule, .. } if rule.action == ticket.action => {
                Some(rule)
            }
            _ => None,
        };
        match policy_layer::select(
            self.emergency_deny_active,
            carries_secret(taint),
            rule.is_some(),
        ) {
            Layer::Emergency => Ok((
                DecisionCode::Denied,
                PolicyLayer::Emergency,
                InfluenceState::Active,
            )),
            Layer::Deny => Ok(live_denied()),
            Layer::Rule => Ok(rule.map_or_else(live_denied, |rule| {
                (rule.code, PolicyLayer::Live, InfluenceState::Inactive)
            })),
        }
    }
}

fn live_denied() -> (DecisionCode, PolicyLayer, InfluenceState) {
    (
        DecisionCode::Denied,
        PolicyLayer::Live,
        InfluenceState::Inactive,
    )
}
}
