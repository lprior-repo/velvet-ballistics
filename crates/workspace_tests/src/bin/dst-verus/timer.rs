use super::{Check, normalize, writer};
use regex::Regex;
use std::{fs, path::Path};

const ALLOCATION: &str = "
    #[must_use]
    pub fn next_pending_timer_generation(&self, run: RunId) -> Option<u64> {
        let current = self
            .pending_timer_get(run)
            .map_or(0, |timer| timer.generation);
        crate::shard::timer_authority::next_generation(
            current,
            self.run_aggregate.retired_generation(run),
        )
        .filter(|next| *next <= self.run_aggregate.generation_limit())
    }";
const IDENTITY: &str = "
    #[must_use]
    pub fn matches_authority(
        self,
        generation: u64,
        deadline: Instant,
        kind: PendingTimerKind,
    ) -> bool {
        crate::shard::timer_authority::matches_generation(self.generation, generation)
            && self.deadline == deadline
            && self.kind == kind
    }";
const SCHEDULE: &str = "
    pub(super) fn scheduled_timer_generation(
        &self,
        run: RunId,
        preceding_events: usize,
    ) -> RuntimeResult<u64> {
        if self.journal.storage_journal().is_none() {
            return self
                .next_pending_timer_generation(run)
                .ok_or(RuntimeError::InvalidTimerFire);
        }
        let offset = u64::try_from(preceding_events)
            .map_err(|_| RuntimeError::from(vb_storage::JournalError::SequenceOverflow))?;
        let cursor = self.journal_sequence_for(run).get();
        crate::shard::timer_authority::journal_generation(cursor, offset)
            .ok_or_else(|| RuntimeError::from(vb_storage::JournalError::SequenceOverflow))
    }";
const RESTORE: &str = "
    fn restore_recovered_timer(
        &mut self,
        run: RunId,
        step: StepIdx,
        boundary_seq: vb_storage::EventSeq,
        kind: PendingTimerKind,
    ) -> RuntimeResult<()> {
        let deadline = match self.run_state_get(run) {
            Some(state) => awaiting_deadline(state, step),
            None => return Err(RuntimeError::RunNotFound),
        };
        let generation = crate::shard::timer_authority::journal_generation(boundary_seq.get(), 0)
            .ok_or(RuntimeError::InvalidTimerFire)?;
        self.install_scheduled_timer(
            run,
            PendingTimer {
                step,
                kind,
                generation,
                deadline,
            },
        )?;
        Ok(())
    }";

const SCHEDULE_FILE: &str = "lifecycle/timer_resolution.rs";
const RESTORE_FILE: &str = "lifecycle/chunk_001/resume_helpers.rs";

fn lifecycle_includes(shard: &Path) -> Check {
    let file = syn::parse_file(&fs::read_to_string(shard.join("lifecycle.rs"))?)?;
    for expected in [SCHEDULE_FILE, RESTORE_FILE] {
        let mut found = false;
        for item in &file.items {
            let syn::Item::Macro(item) = item else {
                continue;
            };
            if item.mac.path.is_ident("include")
                && item.mac.parse_body::<syn::LitStr>()?.value() == expected
            {
                if found || !item.attrs.is_empty() {
                    return Err(format!("ERROR: timer include mismatch in {expected}").into());
                }
                found = true;
            }
        }
        if !found {
            return Err(format!("ERROR: timer include mismatch in {expected}").into());
        }
    }
    Ok(())
}

fn timer_callers(shard: &Path) -> Check {
    lifecycle_includes(shard)?;
    for (file, name, expected) in [
        (
            "impl_parts/chunk_001/tick_drive.rs",
            "next_pending_timer_generation",
            ALLOCATION,
        ),
        ("types/pending_timer.rs", "matches_authority", IDENTITY),
        (SCHEDULE_FILE, "scheduled_timer_generation", SCHEDULE),
        (RESTORE_FILE, "restore_recovered_timer", RESTORE),
    ] {
        let owner = if name == "matches_authority" {
            "PendingTimer"
        } else {
            "Shard"
        };
        let file = syn::parse_file(&fs::read_to_string(shard.join(file))?)?;
        let expected: syn::ImplItemFn = syn::parse_str(expected)?;
        let mut methods = file.items.iter().filter_map(|item| match item {
            syn::Item::Impl(block) if block.attrs.is_empty() && block.trait_.is_none()
                && matches!(&*block.self_ty, syn::Type::Path(t) if t.path.is_ident(owner)) => Some(&block.items),
            _ => None,
        }).flatten().filter_map(|item| match item {
            syn::ImplItem::Fn(f) if f.sig.ident == name => Some(f),
            _ => None,
        });
        if methods.next() != Some(&expected) || methods.next().is_some() {
            return Err(format!("ERROR: timer wiring mismatch in {name}").into());
        }
    }
    Ok(())
}

const JOURNAL_REARM: &str = "
exec fn journal_rearm(cursor: u64, offset: u64, boundary: u64, later: u64) -> (out: Option<
    (u64, u64),
>)
    requires
        cursor + offset == boundary,
        boundary < later,
    ensures
        out.is_some() <==> later < u64::MAX,
        match out {
            Some((first, second)) => {
                &&& first == boundary + 1
                &&& second == later + 1
                &&& first < second
            },
            None => true,
        },
{
    let live = authority::journal_generation(cursor, offset);
    let restored = authority::journal_generation(boundary, 0);
    assert(live == restored);
    let Some(first) = live else {
        return None;
    };
    let Some(second) = authority::journal_generation(later, 0) else {
        return None;
    };
    let stale = authority::matches_generation(second, first);
    assert(!stale);
    Some((first, second))
}";

pub(super) fn check(caller: &Path, proof: &str, path: &Regex) -> Check {
    let file = syn::parse_file(&fs::read_to_string(caller)?)?;
    if !writer::external_module(&file, "timer_authority")
        || !writer::external_module(&file, "lifecycle")
    {
        return Err("ERROR: timer production path mismatch".into());
    }
    let wrapper = syn::parse_file(proof)?;
    let target = syn::parse_quote! {
        #[path = "../../crates/vb_runtime/src/shard/timer_authority.rs"]
        mod authority;
    };
    if !wrapper.items.contains(&target) || path.find_iter(proof).count() != 1 {
        return Err("ERROR: timer proof path mismatch".into());
    }
    let lemma: syn::ItemMacro = syn::parse_str(&format!("verus! {{ {JOURNAL_REARM} }}"))?;
    let mut bodies = wrapper.items.iter().filter_map(|item| match item {
        syn::Item::Macro(m) if m.attrs.is_empty() && m.mac.path.is_ident("verus") => {
            Some(m.mac.tokens.to_string())
        }
        _ => None,
    });
    if !bodies
        .next()
        .is_some_and(|body| body.ends_with(&lemma.mac.tokens.to_string()))
        || bodies.next().is_some()
    {
        return Err("ERROR: timer journal_rearm lemma mismatch".into());
    }
    let proof = normalize(proof);
    let calls = [
        "let Some(first) = authority::next_generation(current, retired) else",
        "let Some(second) = authority::next_generation(0, first) else",
        "let live = authority::matches_generation(second, second);",
        "authority::next_generation(u64::MAX, other)",
        "authority::next_generation(other, u64::MAX)",
    ];
    let stale = "let stale = authority::matches_generation(second, first);";
    if proof.matches(stale).count() != 2
        || proof.matches("authority::journal_generation(").count() != 3
        || calls.iter().any(|call| proof.matches(*call).count() != 1)
    {
        return Err("ERROR: timer proof call mismatch".into());
    }
    timer_callers(caller.parent().ok_or("missing shard directory")?)
}
