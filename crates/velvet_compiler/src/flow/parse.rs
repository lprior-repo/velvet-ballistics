use super::*;

pub(super) struct Graph<'a> {
    pub arg: &'a str,
    pub post: &'a str,
    pub start: &'a str,
    pub nodes: BTreeMap<&'a str, Node<'a>>,
}

pub(super) struct Program<'a> {
    pub cap: i64,
    pub timeout: i64,
    pub root: &'a str,
    pub constants: Pairs<'a>,
    pub graphs: BTreeMap<&'a str, Graph<'a>>,
}

impl<'a> Graph<'a> {
    fn new(s: &'a str) -> R<(&'a str, Self)> {
        let (name, rest) = s.split_once("(in:").ok_or("E_FN")?;
        let (arg, rest) = rest.split_once(")->").ok_or("E_FN")?;
        let (post, start) = rest.split_once('@').ok_or("E_FN")?;
        Ok((
            id(name)?,
            Self {
                arg: id(arg)?,
                post: id(post)?,
                start: id(start)?,
                nodes: BTreeMap::new(),
            },
        ))
    }

    fn indegrees(&self) -> R<BTreeMap<&'a str, usize>> {
        let mut indegree: BTreeMap<_, _> = self.nodes.keys().map(|k| (*k, 0_usize)).collect();
        for node in self.nodes.values() {
            for (_, _, target) in &node.handlers {
                need(
                    matches!(
                        self.nodes.get(target).map(|n| n.op),
                        Some("report" | "fail")
                    ),
                    "E_HANDLER",
                )?;
            }
            for target in node.targets() {
                let count = indegree.get_mut(target).ok_or("E_TARGET")?;
                *count = count.checked_add(1).ok_or("E_LIMIT")?;
            }
        }
        need(indegree.get(self.start) == Some(&0), "E_START")?;
        Ok(indegree)
    }

    pub(super) fn order(&self) -> R<Vec<&'a str>> {
        let mut deg = self.indegrees()?;
        let mut queue = vec![self.start];
        for i in 0..self.nodes.len() {
            let current = queue.get(i).ok_or("E_CYCLE_OR_ORPHAN")?;
            let n = self.nodes.get(current).ok_or("E_NAME")?;
            for target in n.targets() {
                let d = deg.get_mut(target).ok_or("E_TARGET")?;
                *d = d.checked_sub(1).ok_or("E_EDGE")?;
                if *d == 0 {
                    queue.push(target);
                }
            }
        }
        Ok(queue)
    }
}

impl<'a> Program<'a> {
    pub(super) fn read(source: &'a str) -> R<Self> {
        need(
            source.len() <= 1048576
                && source.ends_with('\n')
                && source.chars().all(|c| !c.is_control() || c == '\n'),
            "E_SOURCE",
        )?;
        need(source.lines().all(|line| line.len() < 16384), "E_LINE")?;
        let mut lines = source.lines();
        let header = lines
            .next()
            .and_then(|x| x.strip_prefix("flow "))
            .ok_or("E_FLOW")?;
        let (_, args) = call(header)?;
        let [timeout, cap, root] = args.as_slice() else {
            return Err("E_FLOW");
        };
        let mut this = Self {
            timeout: sec(timeout)?,
            cap: pos(cap)?,
            root: id(root)?,
            constants: vec![],
            graphs: BTreeMap::new(),
        };
        let mut current = "";
        let mut count = 0_usize;
        for line in lines {
            if let Some(rest) = line.strip_prefix("fn ") {
                let (name, g) = Graph::new(rest)?;
                need(
                    this.graphs.len() < 256 && this.graphs.insert(name, g).is_none(),
                    "E_GRAPH",
                )?;
                current = name;
            } else if let Some(rest) = line.strip_prefix("const ") {
                need(current.is_empty() && this.constants.len() < 256, "E_CONST")?;
                let (name, value) = rest.split_once('=').ok_or("E_CONST")?;
                need(
                    this.constants.last().is_none_or(|(key, _)| *key < name),
                    "E_ORDER",
                )?;
                this.constants.push((id(name)?, value));
            } else {
                count = count.checked_add(1).ok_or("E_LIMIT")?;
                let graph = this.graphs.get_mut(current).ok_or("E_GRAPH")?;
                let (name, node) = Node::parse(line)?;
                need(
                    count <= 4096 && graph.nodes.insert(name, node).is_none(),
                    "E_NODE",
                )?;
            }
        }
        need(this.graphs.contains_key(this.root), "E_ROOT")?;
        Ok(this)
    }

    pub(super) fn graph(&self, name: &str) -> R<&Graph<'a>> {
        self.graphs.get(name).ok_or("E_GRAPH")
    }
}
