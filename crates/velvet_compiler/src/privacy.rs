//! Whole-workflow compartment checking. All source tapes can influence every
//! observable, including the occurrence, absence and order of an effect.
//! Host code must keep high channels private and classify all oracle inputs.
//! This is an offline check. Its result never grants execution authority.
use crate::{Check, Json, need};
use std::collections::BTreeMap;

mod law;
#[cfg(test)]
mod tests;

fn mask(value: &Json) -> Check<u64> {
    u64::try_from(value.int()?).map_err(|_| "E_IFC_MASK")
}

struct Inputs<'a> {
    labels: &'a BTreeMap<String, Json>,
    count: usize,
    joined: u64,
    public_request: bool,
}

impl Inputs<'_> {
    // The three namespaces are disjoint. Keys within each are distinct by
    // construction of the closed JSON objects. Compiled IDs contain no '/'.
    fn add(&mut self, name: &str) -> Check<()> {
        let value = self.labels.get(name).ok_or("E_IFC_SOURCE")?;
        self.joined = law::join(self.joined, mask(value)?);
        self.count = self.count.checked_add(1).ok_or("E_IFC_SIZE")?;
        self.public_request = true;
        Ok(())
    }

    fn flow(&mut self, flow: &Json, prefix: &str) -> Check<()> {
        need(
            flow.key("profile")?.text()? == "vl-proof-1",
            "E_IFC_PROFILE",
        )?;
        for (id, grant) in flow.key("grants")?.object()? {
            need(grant.key("public")?.boolean()?, "E_IFC_PROFILE")?;
            self.add(&format!("{prefix}grant/{id}"))?;
        }
        for id in flow.key("observe")?.object()?.keys() {
            self.add(&format!("{prefix}observe/{id}"))?;
        }
        Ok(())
    }

    fn plan(&mut self, plan: &Json) -> Check<()> {
        for (id, grant) in plan.key("grants")?.object()? {
            if let Some(child) = grant.object()?.get("flow") {
                self.flow(child, &format!("run/{id}/"))?;
            } else {
                // Publication, including fencing decisions and failure signals.
                grant.key("snapshot")?.text()?;
                self.add(&format!("grant/{id}"))?;
            }
        }
        Ok(())
    }
}

/// Check the pinned source, host and a separately trusted vl-ifc-1 policy.
/// Return the minimum compartment mask required on all three output channels.
/// The host must never accept a workflow-selected policy.
///
/// # Errors
/// Reject malformed contracts, mislabeled source sets and any downward flow.
pub fn check(source: &str, host: &str, policy: &str) -> Check<u64> {
    let labels = Json::parse(policy)?;
    labels.keys(&["profile", "input", "sources", "result", "error", "trace"])?;
    need(
        labels.key("profile")?.text()? == "vl-ifc-1",
        "E_IFC_PROFILE",
    )?;
    let mut inputs = Inputs {
        labels: labels.key("sources")?.object()?,
        count: 0,
        joined: mask(labels.key("input")?)?,
        public_request: false,
    };
    let sends = crate::compile(source, host)?.cost.sends;
    let contract = Json::parse(host)?;
    match contract.key("profile")?.text()? {
        "vl-proof-1" => inputs.flow(&contract, "")?,
        "vl-plan-1.5" => inputs.plan(&contract)?,
        _ => return Err("E_IFC_PROFILE"),
    }
    need(inputs.labels.len() == inputs.count, "E_IFC_SOURCE")?;
    need(sends == 0 || inputs.public_request, "E_IFC_EFFECT")?;
    for (key, err) in [
        ("result", "E_IFC_RESULT"),
        ("error", "E_IFC_ERROR"),
        ("trace", "E_IFC_TRACE"),
    ] {
        need(law::permits(inputs.joined, mask(labels.key(key)?)?), err)?;
    }
    if inputs.public_request {
        need(law::permits(inputs.joined, 0), "E_IFC_PUBLIC")?;
    }
    Ok(inputs.joined)
}

mod relation;
pub use relation::public;
