use super::*;

type Links<'a> = BTreeMap<&'a str, Vec<&'a str>>;

pub(super) fn order<'a>(root: &'a str, links: &Links<'a>) -> Check<Vec<&'a str>> {
    need(links.contains_key(root), "E_START")?;
    let mut seen = BTreeSet::from([root]);
    let mut queue = vec![root];
    let mut deg: BTreeMap<_, _> = links.keys().map(|&k| (k, 0usize)).collect();
    for i in 0..links.len() {
        let key = queue.get(i).ok_or("E_ORPHAN")?;
        for &next in links.get(key).ok_or("E_TARGET")? {
            let d = deg.get_mut(next).ok_or("E_TARGET")?;
            *d = d.checked_add(1).ok_or("E_SIZE")?;
            if seen.insert(next) {
                queue.push(next);
            }
        }
    }
    need(deg.get(root) == Some(&0), "E_CYCLE")?;
    queue.clear();
    queue.push(root);
    for i in 0..links.len() {
        let key = queue.get(i).ok_or("E_CYCLE")?;
        for &next in links.get(key).ok_or("E_TARGET")? {
            let d = deg.get_mut(next).ok_or("E_TARGET")?;
            *d = d.checked_sub(1).ok_or("E_CYCLE")?;
            if *d == 0 {
                queue.push(next);
            }
        }
    }
    Ok(queue)
}

fn links<'a>(nodes: &BTreeMap<&'a str, Node<'a>>) -> Check<Links<'a>> {
    let mut links = Links::new();
    for (&id, node) in nodes {
        let mut dest = vec![];
        for &(key, handler) in &node.links {
            if handler {
                need(
                    matches!(nodes.get(key).map(|n| n.kind), Some("fail" | "report_fail")),
                    "E_HANDLER",
                )?;
            }
            need(nodes.contains_key(key), "E_TARGET")?;
            dest.push(key);
        }
        links.insert(id, dest);
    }
    Ok(links)
}

pub(super) fn read<'a>(
    input: &mut Reader<'a>,
    count: &mut usize,
) -> Check<(&'a str, Vec<&'a str>)> {
    let [g, arg, out, start] = fields(
        input.next().ok_or(BAD)?,
        "graph",
        ["", "input", "result", "start"],
    )?;
    id(g)?;
    id(arg)?;
    id(out)?;
    id(start)?;
    let mut nodes = BTreeMap::new();
    for _ in 0..4096 {
        if !input.peek().is_some_and(|s| s.starts_with("node ")) {
            break;
        }
        *count = count.checked_add(1).ok_or("E_SIZE")?;
        need(*count <= 4096, "E_SIZE")?;
        let (key, node) = Node::parse(input)?;
        need(nodes.insert(key, node).is_none(), "E_DUPLICATE")?;
    }
    need(!nodes.is_empty(), BAD)?;
    let order = order(start, &links(&nodes)?)?;
    let mut scopes = BTreeMap::from([(start, BTreeSet::new())]);
    let mut refs = Vec::new();
    for key in order {
        let node = nodes.get(key).ok_or("E_TARGET")?;
        let before = scopes.remove(key).ok_or("E_SCOPE")?;
        let after = scope(node, &before)?;
        refs.extend(node.children.iter().copied());
        for &(target, handler) in &node.links {
            let expected = if handler { &before } else { &after };
            let actual = scopes.entry(target).or_insert_with(|| expected.clone());
            need(actual == expected, "E_JOIN")?;
        }
    }
    Ok((g, refs))
}

fn scope<'a>(node: &'a Node<'_>, before: &BTreeSet<&'a str>) -> Check<BTreeSet<&'a str>> {
    for r in &node.reads {
        need(
            r == "in" || r.starts_with("in.") || before.contains(r.as_str()),
            "E_SCOPE",
        )?;
    }
    let mut after = before.clone();
    for slot in &node.sets {
        need(after.len() < 64 && after.insert(slot.as_str()), "E_SCOPE")?;
    }
    Ok(after)
}
