//! Explanations for `flow explain CODE`.
//!
//! Examples are deliberately small. Source-level examples show the breaking
//! fragment. A host-dependent refusal also names the external condition, since
//! no source file alone can cause that refusal.

use crate::diag::Code;

/// The stable explanatory content for one diagnostic code.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Explanation {
    pub code: Code,
    pub phase: u8,
    pub rule: &'static str,
    pub example: &'static str,
    pub fix: &'static str,
}

macro_rules! catalog {
    ($($variant:ident: $rule:literal, $example:literal;)*) => {
        /// Returns the rule and a minimal refused example for `code`.
        #[must_use]
        pub fn get(code: Code) -> Explanation {
            match code {
                $(Code::$variant => Explanation {
                    code,
                    phase: code.phase(),
                    rule: $rule,
                    example: $example,
                    fix: code.fix(),
                },)*
            }
        }
    };
}

catalog! {
    Contract: "The host contract is not valid.", "contract: required grant ledger.write is missing";
    Profile: "The edition or checker identity is not accepted.", "wf v=1 edition=1.7 name=demo runtime=dag to=1s max_bytes=1024 root=main";
    Size: "A source limit is exceeded.", "A graph with 71 node lines exceeds the 70-line graph limit.";
    Utf8: "The source bytes are not valid UTF-8.", "Source bytes: 77 66 20 ff 0a";
    Debt: "A comment marks unfinished work.", "// TODO: finish the refund guard";
    Syntax: "The text does not match the grammar.", "node done kind=succeed succeed=";
    Duplicate: "A name, field or entry appears twice.", "node done kind=pass next=done\nnode done kind=succeed succeed=unit";
    Name: "A declared name is too short.", "wf v=1 edition=1.6 name=x runtime=dag to=1s max_bytes=1024 root=x";
    Split: "A condition or assertion makes more than one claim on one line.", "  requires cond=(in.paid&&in.allowed)";
    Target: "A reference names a state or graph that does not exist.", "node start kind=pass next=missing";
    Cycle: "States, graphs, types, constants or called workflows form a cycle.", "node a kind=pass next=b\nnode b kind=pass next=a";
    Owner: "A non-root graph has more than one user, or ownership is too deep.", "Two different states invoke graph=child.";
    Orphan: "A state or non-root graph cannot be reached.", "node unused kind=succeed succeed=unit";
    Handler: "An outcomes handler list is incomplete or its target is invalid.", "task pay mode=req act=charge to=1s args=unit retry=none\n  ok next=done";
    Density: "A graph has too few distinct eligible assertions.", "graph main input=#Input result=#Output start=done\nnode done kind=succeed succeed=out";
    Format: "The source text is not in canonical form.", "node  done   kind=succeed   succeed=unit";
    Unknown: "A type, constant, field, sibling or function is unknown.", "pass set=[total=missing(in.amount)] next=done";
    Scope: "A name is read where it is not in scope.", "node done kind=succeed succeed=res";
    Shadow: "A bound name repeats a live name.", "let(in.amount,in.amount,in.amount+1)";
    Type: "A value has the wrong kind or a type cannot be determined.", "pass set=[count=\"many\"] next=done";
    Bottom: "A type has no values.", "type Empty = int&>=2&<=1";
    Unbounded: "A declared type has no written limit.", "type Rows = list<int>";
    Unit: "A numeric name has no unit, or incompatible units meet.", "pass set=[delay_seconds=in.delay_ms] next=done";
    Unused: "A type, constant, slot or let name is never read.", "const unused=1";
    Widen: "The source asks for more than the host type allows.", "Host input is int&<=100; source requires cond=(in.amount<=1000)";
    Pattern: "A pattern is malformed, too large, or matches empty text where forbidden.", "pattern p=\"[\"";
    Default: "A default is missing or ambiguous after meet, or cannot act here.", "Two applicable defaults produce different values.";
    Case: "Case arms do not cover the subject exactly.", "case in.status { \"paid\" -> unit }";
    Uses: "The uses list differs from what the state reads.", "node copy kind=pass uses=[] sets=[v.copy:in.amount]\n  pass set=[copy=in.amount] next=done";
    Sets: "The sets list differs from writes, or a slot is written twice.", "pass set=[total=1,total=2] next=done";
    Join: "Paths that meet carry different slots or kinds.", "One incoming path defines v.total as int; another leaves it undefined.";
    Grant: "No single grant covers an operation, or a grant has no use.", "task pay mode=req act=charge caps=[] to=1s args=unit retry=none";
    Trigger: "The trigger is malformed or differs from the host contract.", "trigger event=\"invoice.paid\" while the contract carries trigger manual";
    Secret: "A secret type is used or a sensitive value reaches a forbidden place.", "A sensitive input value is passed to a logging sink.";
    Header: "An HTTP header is forbidden.", "http charge m=post target=ledger hdr={\"Host\":\"other\"}";
    Token: "The ticket is missing, misplaced or not allowed in this mode", "task pay mode=req act=charge caps=[write] to=1s hb=none idem=none token=ctx.task.token args=unit";
    Idem: "A mutation can repeat without deduplication or idem is wrong.", "task pay mode=req act=charge idem=false to=1s args=unit retry=none";
    Repeat: "A composite state repeats mutations without permission.", "parallel branches mutate ledger with retry on=[[*]] and no contract permission";
    Errors: "An error list is unknown, hard, overlapping, or cannot match.", "err on=[QueryEval,*] class=ordinary next=failed";
    Unhandled: "A declared ordinary error or permitted Uncertain has no handler.", "Contract declares PaymentDeclined; outcomes has only err on=[Timeout,*].";
    Runtime: "Program and contract runtimes differ or the runtime forbids a state.", "Program runtime=dag uses kind=loop, which requires workflow.";
    Ratchet: "An assertion kept by the contract is missing.", "Contract keeps requires cond=(in.currency==\"USD\"); source omits it.";
    Assert: "An assertion may be false on an admitted path.", "  assert cond=(in.amount>0) with no positive bound";
    Vacuous: "An assertion cannot be false and therefore has no substance.", "  assert cond=(true)";
    Narrow: "The program refuses an input that the host allows.", "Host allows in.amount==0; source requires cond=(in.amount>0) without refusal permission";
    Overflow: "A numeric result may not fit its type.", "pass set=[next=in.max+1] next=done";
    DivZero: "A divisor may be zero.", "pass set=[ratio=in.total/div_floor(in.count)] next=done";
    Index: "An index may be outside the list bounds.", "pass set=[first=in.rows[in.index]] next=done";
    Range: "A value or operand may be outside its permitted range.", "pass set=[small=int(in.large)] next=done";
    Dead: "A route or conditional side can never be taken.", "requires cond=(in.count>0)\nnode done kind=choice when cond=(in.count<0) next=never otherwise next=done";
    Limit: "A value, list or window may exceed its bound.", "type Rows = list<int>&max_len=10 with no len guard before append";
    Timeout: "A time limit exceeds its ceiling or hb may be shorter than to.", "task pay mode=req act=charge to=10s hb=20s args=unit retry=none";
    Work: "The proved worst case exceeds the work budget.", "A loop performs more reserve units than the header budget permits.";
    Unproved: "The checker cannot decide a goal within its rules and limits.", "A nonlinear arithmetic goal exceeds checker fuel without a certificate.";
    Evidence: "Evidence does not match the program, contract, or checker identity.", "Host: artifact evidence digest differs from the current source digest";
    Approval: "No approval matches the exact program and contract.", "Host: no signed approval for these canonical source bytes";
    Input: "The runtime input is not in its effective type.", "Host input: {\"amount\":-1} for type int&>=0";
    Revoked: "A grant is no longer in force.", "Host: grant ledger.write was revoked after approval";
    Capacity: "The runtime cannot reserve what the run needs.", "Host: worker capacity is below the proved reservation";
    Redrive: "The run may not be redriven.", "Host: run already reached a final status and contract forbids redrive";
}

/// Looks up an explanation by its Appendix C name, such as `E_CYCLE`.
#[must_use]
pub fn lookup(name: &str) -> Option<Explanation> {
    Code::ALL
        .iter()
        .copied()
        .find(|code| code.name() == name)
        .map(get)
}

/// Formats the deterministic text printed for one diagnostic code.
#[must_use]
pub fn render(code: Code) -> String {
    let explanation = get(code);
    format!(
        "{} (phase {})\nRule: {}\nFix: {}\n\nRefused example:\n{}\n",
        explanation.code.name(),
        explanation.phase,
        explanation.rule,
        explanation.fix,
        explanation.example
    )
}

/// Formats an explanation by code name, returning `None` for an unknown name.
#[must_use]
pub fn render_named(name: &str) -> Option<String> {
    lookup(name).map(|explanation| render(explanation.code))
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;

    #[test]
    fn every_code_has_distinct_nonempty_content() {
        let mut names = BTreeSet::new();
        for code in Code::ALL {
            let explanation = get(*code);
            assert_eq!(explanation.code, *code);
            assert_eq!(explanation.phase, code.phase());
            assert_eq!(explanation.fix, code.fix());
            assert!(!explanation.rule.is_empty());
            assert!(!explanation.example.is_empty());
            assert!(names.insert(code.name()));
            assert_eq!(lookup(code.name()), Some(explanation));
        }
        assert_eq!(names.len(), Code::ALL.len());
    }

    #[test]
    fn token_explains_the_mode_and_ticket_mismatch() {
        let explanation = get(Code::Token);
        assert!(explanation.rule.contains("ticket is missing"));
        assert!(explanation.example.contains("mode=req"));
        assert!(explanation.example.contains("token=ctx.task.token"));
    }

    #[test]
    fn rendering_is_deterministic_and_rejects_unknown_names() {
        assert_eq!(render(Code::Cycle), render(Code::Cycle));
        assert!(render(Code::Cycle).contains("E_CYCLE"));
        assert!(render(Code::Cycle).contains("node a kind=pass next=b"));
        assert_eq!(lookup("E_NOT_A_CODE"), None);
        assert_eq!(render_named("E_NOT_A_CODE"), None);
    }
}
