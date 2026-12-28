#[path = "../../crates/vb_storage/src/row_binding.rs"]
mod row_binding;
use vstd::prelude::*;
verus! {
struct Link { declared: u64, computed: u64, next: u64 }

/// Equality witnesses are represented by opaque labels, not a model of
/// hashing. A valid suffix cannot repair an earlier substitution.
spec fn original(key: u64, links: Seq<Link>, i: int) -> bool {
    links[i].declared == links[i].computed && links[i].declared == (if i == 0 { key } else { links[i-1].next })
}
fn verify_chain(key: u64, links: Vec<Link>) -> (cut: usize)
    ensures cut <= links@.len(),
        forall|j: int| 0 <= j < cut ==> original(key,links@,j),
        cut < links@.len() ==> !original(key,links@,cut as int),
{
    let mut expected = key;
    let mut i = 0usize;
    while i < links.len()
        invariant i <= links@.len(), expected == (if i == 0 { key } else { links@[i-1].next }),
            forall|j: int| 0 <= j < i ==> original(key,links@,j),
        decreases links@.len() - i,
    {
        let r = &links[i];
        if !row_binding::bound(expected == r.declared, r.declared == r.computed) { return i; }
        expected = r.next;
        i += 1;
    }
    i
}
}
