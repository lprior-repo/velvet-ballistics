//! Closed pipeline syntax for the checked review graph.
use super::{HEAD, MIDDLE, TAIL, check_review, positive};

#[cfg(test)]
mod tests;

const START: &str = "fn reviews(in:Jobs)->Summary[600s,134217728]{
  in.rows|>map_lane(max:";
const LOOP: &str = ",fail:0,pct:0){
    loop(max:";
const END: &str = ",exhaust:return){step_review}|>approved
  }|>fold(0,ifelse(x,a+1,a))
}
";

/// Expand the canonical review pipeline and recheck the generated Flow source.
///
/// The host must still enforce its own budget, job contract and exhaustion grant.
///
/// # Errors
/// Rejects noncanonical syntax, unsupported policies or unproved review bounds.
pub fn expand_review(source: &str) -> Result<String, &'static str> {
    if source.len() > 256 {
        return Err("E_SIZE");
    }
    let inner = source
        .strip_prefix(START)
        .and_then(|rest| rest.strip_suffix(END))
        .ok_or("E_PROFILE")?;
    let (limits, rounds) = inner.split_once(LOOP).ok_or("E_PROFILE")?;
    let (items, lanes) = limits.split_once(",conc:").ok_or("E_PROFILE")?;
    let n = positive(items)?;
    let c = positive(lanes)?;
    let r = positive(rounds)?;
    let flow = format!("{HEAD}{n} conc={c}{MIDDLE}{r}{TAIL}");
    check_review(&flow, u64::MAX)?;
    Ok(flow)
}
