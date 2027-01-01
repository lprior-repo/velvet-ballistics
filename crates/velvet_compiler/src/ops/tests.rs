use super::{Check, Env, Output, Proof, Ty, Window, apply};
use std::collections::BTreeMap;

fn seq(lo: i64, hi: i64, elem: Ty) -> Ty {
    Ty::List(lo, hi, Box::new(elem))
}

fn one(op: &str, args: &[&str], input: Ty) -> Check<Output> {
    apply(
        op,
        args,
        &Env::from([("in".into(), input)]),
        &BTreeMap::new(),
        1048576,
        &mut Proof::new(5000000)?,
    )
}

fn pipe(op: &str, args: &[&str], input: Ty) -> Check<Output> {
    let mut values = Env::from([("xs".into(), input.clone()), ("ys".into(), input)]);
    let mut meta = BTreeMap::new();
    let mut proof = Proof::new(5000000)?;
    for id in ["xs", "ys"] {
        let (ty, _, tag, _) = apply("stream", &[id, "100"], &values, &meta, 1048576, &mut proof)?;
        values.insert(id.to_owned(), ty);
        meta.insert(id.to_owned(), tag);
    }
    apply(op, args, &values, &meta, 1048576, &mut proof)
}

fn graph() -> Ty {
    seq(4, 4, seq(0, 2, Ty::Int(0, 3)))
}

fn seeds(lo: i64, hi: i64) -> Ty {
    seq(
        4,
        4,
        Ty::Record(Env::from([
            ("edges".into(), seq(0, 2, Ty::Int(0, 3))),
            ("seed".into(), Ty::Int(lo, hi)),
        ])),
    )
}

fn runs(n: i64) -> Ty {
    let fields = Env::from([
        ("key".into(), Ty::Int(0, 31)),
        ("version".into(), Ty::Int(0, 100)),
        ("tombstone".into(), Ty::Bool),
        ("value".into(), Ty::Text(0, 16)),
    ]);
    seq(0, n, seq(0, 4, Ty::Record(fields)))
}

#[test]
fn traverse_serial_and_frontier() -> Check<()> {
    for op in ["bfs", "dfs", "postorder", "worklist", "frontier"] {
        let (ty, c, _, deps) = one("traverse", &["in", op, "2", "1", "4", "8", "1"], graph())?;
        super::same(ty, seq(1, 4, Ty::Int(0, 3)))?;
        super::same(c.work, 65)?;
        super::same(deps, ["in"])?;
    }
    let root = seq(1, 1, seq(0, 0, Ty::Int(0, 0)));
    let (ty, _, _, _) = one("traverse", &["in", "bfs", "0", "0", "1", "0", "1"], root)?;
    super::same(ty, seq(1, 1, Ty::Int(0, 0)))?;
    Ok(())
}

#[test]
fn topology_and_partition() -> Check<()> {
    let (order, _, _, _) = one(
        "traverse",
        &["in", "topo", "0", "3", "4", "8", "1"],
        graph(),
    )?;
    let id = Ty::Int(0, 3);
    super::same(
        order,
        Ty::Result(
            Box::new(seq(4, 4, id.clone())),
            Box::new(seq(1, 4, id.clone())),
        ),
    )?;
    for (width, ceiling) in [(1, 4), (2, 2), (3, 2), (4, 1)] {
        let args = ["in", "partition", "0", "3", "4", "8", &width.to_string()];
        let (ty, _, _, _) = one("traverse", &args, graph())?;
        super::same(ty, seq(width, width, seq(0, ceiling, id.clone())))?;
    }
    Ok(())
}

#[test]
fn reject_bad_walk_bounds() {
    for arg in [
        "bfs,4,3,4,8,1",
        "dfs,0,4,4,8,1",
        "frontier,0,3,3,8,1",
        "dfs,0,3,4,7,1",
        "unknown,0,3,4,8,1",
        "bfs,0,3,4,8,2",
        "topo,1,3,4,8,1",
        "topo,0,2,4,8,1",
    ] {
        let args: Vec<&str> = std::iter::once("in").chain(arg.split(',')).collect();
        assert!(one("traverse", &args, graph()).is_err());
    }
    for bad in [
        seq(3, 4, seq(0, 2, Ty::Int(0, 3))),
        seq(4, 4, seq(0, 2, Ty::Int(0, 4))),
    ] {
        assert!(one("traverse", &["in", "bfs", "0", "3", "4", "8", "1"], bad).is_err());
    }
}

#[test]
fn lattice_order_and_height() -> Check<()> {
    for (op, hi) in [("max", 4), ("min", 4), ("union", 15), ("intersect", 15)] {
        let (out, c, _, _) = one("fixpoint", &["in", op, "4", "17", "2"], seeds(0, hi))?;
        super::same(out, seq(4, 4, Ty::Int(0, hi)))?;
        super::same(c.work, 562)?;
    }
    one("fixpoint", &["in", "max", "0", "1", "1"], seeds(0, 0))?;
    one(
        "fixpoint",
        &["in", "union", "63", "253", "2"],
        seeds(0, i64::MAX),
    )?;
    Ok(())
}

#[test]
fn reject_unproven_fixpoints() {
    for (op, h, r, lo, hi) in [
        ("xor", "4", "17", 0, 15),
        ("max", "4", "17", 0, 5),
        ("union", "4", "17", 0, 16),
        ("union", "4", "16", 0, 15),
        ("min", "4", "17", -1, 1),
        ("intersect", "64", "257", 0, 1),
    ] {
        assert!(one("fixpoint", &["in", op, h, r, "2"], seeds(lo, hi)).is_err());
    }
}

#[test]
fn retained_shapes_and_horizon() -> Check<()> {
    for (n, upper, h) in [
        (0, 0, "0"),
        (9, 36, "0"),
        (9, 36, "40"),
        (9, 36, "4294967295"),
    ] {
        let (out, _, m, _) = one("levels", &["in", "2", "3", "2", h], runs(n))?;
        let (lo, hi, _) = out.list()?;
        super::same((lo, hi), (0, upper))?;
        crate::need(m.compacted, "E_TEST")?;
    }
    Ok(())
}

#[test]
fn reject_compaction() {
    for (d, f, w) in [
        ("1", "3", "1"),
        ("2", "1", "1"),
        ("2", "3", "0"),
        ("0", "3", "1"),
        ("33", "3", "1"),
    ] {
        assert!(one("levels", &["in", d, f, w, "1"], runs(9)).is_err());
    }
    let malformed = seq(0, 9, seq(0, 4, Ty::Int(0, 1)));
    assert!(one("levels", &["in", "2", "3", "2", "1"], malformed).is_err());
}

#[test]
fn retry_tree() -> Check<()> {
    let input = seq(0, 9, Ty::Int(0, 100));
    for (r, policy, work) in [("0", "one_for_one", 26), ("2", "one_for_all", 104)] {
        let (out, c, m, _) = one(
            "supervise",
            &["in", "2", "3", "3", r, policy, "x"],
            input.clone(),
        )?;
        super::same(&out, &input)?;
        super::same(c.work, work)?;
        crate::need(!m.compacted, "E_TEST")?;
    }
    for (d, r, policy) in [
        ("2", "1", "any"),
        ("2", "101", "one_for_one"),
        ("32", "100", "one_for_all"),
    ] {
        crate::need(
            one(
                "supervise",
                &["in", d, "3", "3", r, policy, "x"],
                input.clone(),
            )
            .is_err(),
            "E_TEST",
        )?;
    }
    Ok(())
}

#[test]
fn stream_credit() -> Check<()> {
    let xs = seq(0, 100, Ty::Int(0, 100));
    let (out, c, m, _) = pipe("window", &["xs", "8"], xs.clone())?;
    super::same(&out, &xs)?;
    super::same(c.space, 272)?;
    crate::need(
        matches!(
            m.stream,
            Some(Window {
                slots: 8,
                shards: 1
            })
        ),
        "E_TEST",
    )?;
    crate::need(one("map", &["in", "x"], xs.clone()).is_err(), "E_TEST")?;
    crate::need(one("stream", &["in", "99"], xs.clone()).is_err(), "E_TEST")?;
    crate::need(pipe("window", &["xs", "0"], xs.clone()).is_err(), "E_TEST")?;
    crate::need(pipe("map", &["xs", "x", "2"], xs).is_err(), "E_TEST")?;
    Ok(())
}

#[test]
fn stream_projection() -> Check<()> {
    let xs = seq(1, 10, Ty::Int(0, 9));
    let (ty, _, tag, _) = pipe("partition", &["xs", "x", "4"], xs.clone())?;
    super::same(&ty, &xs)?;
    crate::need(
        matches!(
            tag.stream,
            Some(Window {
                slots: 1,
                shards: 4
            })
        ),
        "E_TEST",
    )?;
    let (ys, _, _, _) = pipe("filter", &["xs", "x==1"], xs.clone())?;
    super::same(ys, seq(0, 10, Ty::Int(0, 9)))?;
    let (zs, _, _, _) = pipe("map", &["xs", "x+1"], xs.clone())?;
    super::same(zs, seq(1, 10, Ty::Int(1, 10)))?;
    crate::need(pipe("filter", &["xs", "x"], xs.clone()).is_err(), "E_TEST")?;
    crate::need(pipe("map", &["xs", "x/0"], xs.clone()).is_err(), "E_TEST")?;
    crate::need(
        pipe("partition", &["xs", "x-1", "4"], xs).is_err(),
        "E_TEST",
    )?;
    Ok(())
}

#[test]
fn reduction() -> Check<()> {
    let xs = seq(0, 10, Ty::Int(0, 10));
    let (count, _, _, _) = pipe("reduce", &["xs", "count"], xs.clone())?;
    super::same(count, Ty::Int(0, 10))?;
    let (total, _, _, _) = pipe("reduce", &["xs", "sum"], xs.clone())?;
    super::same(total, Ty::Int(0, 100))?;
    let (out, _, tag, _) = pipe("collect", &["xs"], xs.clone())?;
    super::same(&out, &xs)?;
    crate::need(tag.stream.is_none(), "E_TEST")?;
    crate::need(
        pipe("reduce", &["xs", "min"], xs.clone()).is_err(),
        "E_TEST",
    )?;
    crate::need(pipe("reduce", &["xs", "any"], xs).is_err(), "E_TEST")?;
    crate::need(
        pipe("reduce", &["xs", "sum"], seq(2, 2, Ty::Int(1, i64::MAX))).is_err(),
        "E_TEST",
    )?;
    for name in ["all", "any"] {
        pipe("reduce", &["xs", name], seq(0, 0, Ty::Bool))?;
    }
    Ok(())
}

#[test]
fn binary_streams() -> Check<()> {
    let xs = seq(0, 10, Ty::Bool);
    let (ys, _, _, deps) = pipe("merge", &["xs", "ys"], xs.clone())?;
    super::same(ys, seq(0, 20, Ty::Bool))?;
    super::same(deps, ["xs", "ys"])?;
    crate::need(pipe("zip", &["xs", "ys"], xs).is_err(), "E_TEST")?;
    let (ty, _, _, _) = pipe("zip", &["xs", "ys"], seq(4, 4, Ty::Bool))?;
    let pair = Ty::Record(Env::from([
        ("left".into(), Ty::Bool),
        ("right".into(), Ty::Bool),
    ]));
    super::same(ty, seq(4, 4, pair))?;
    Ok(())
}
