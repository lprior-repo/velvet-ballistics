//! Static, public-profile evidence. Inputs are supplied by the host independently
//! of the proposer. No byte string returned by this module authorizes execution.
use crate::{Check, flow, need, platform, privacy, proof};

pub struct Request<'a> {
    pub source: &'a str,
    pub host: &'a str,
    pub labels: &'a str,
    pub relation: &'a str,
    pub prices: &'a str,
}

impl Request<'_> {
    pub fn prove(&self) -> Check<Vec<u8>> {
        let count = privacy::public(self.source, self.host, self.labels, self.relation)?;
        let mut env = platform::assure(self.source, self.host, self.prices)?;
        let mut out = b"VLAUD1".to_vec();
        proof::blob(&mut out, &env.bytes)?;
        proof::blob(&mut out, self.labels.as_bytes())?;
        proof::blob(&mut out, self.relation.as_bytes())?;
        out.extend(u32::try_from(count).map_err(|_| "E_LIMIT")?.to_be_bytes());
        match flow::counters(self.source, self.host) {
            Ok(c) => {
                flow::verify_counters(self.source, self.host, &c.wire)?;
                proof::blob(&mut out, &c.wire)?;
            }
            Err("E_NO_LOOP") => proof::blob(&mut out, &[])?,
            Err(e) => return Err(e),
        }
        env.proof.debit(out.len())?;
        Ok(out)
    }
    pub fn verify(&self, artifact: &[u8]) -> Check<()> {
        need(artifact.len() <= 33_554_432, "E_SIZE")?;
        need(self.prove()? == artifact, "E_EVIDENCE")
    }
}
