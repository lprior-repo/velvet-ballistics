"""python3 emit.py graph.dot > ActionQueue.trace
Input: tlc -workers 1 -dump dot,actionlabels graph.dot ActionQueue
Rows: capacity initial-mode shortest-setup-plus-edge reply items warnings.
"""
from collections import defaultdict, deque
from pathlib import Path
import re
import sys


def fifo(value):
    if not re.fullmatch(r'<<(?:\d+(?:, \d+)*)?>>', value):
        raise ValueError(value)
    return value[2:-2].replace(' ', '') or '-'


states = {}
edges = defaultdict(list)
for line in Path(sys.argv[1]).read_text().splitlines():
    if ' -> ' in line:
        src, dst, action = re.fullmatch(
            r'(-?\d+) -> (-?\d+) \[label="(Submit|Complete|Read|Disconnect)".*', line
        ).groups()
        edges[src].append((action, dst))
    elif match := re.match(r'(-?\d+) \[label="(.*?)",', line):
        key, label = match.groups()
        states[key] = dict(re.findall(r'(\w+) = (<<.*?>>|[\w:]+)',
                                      label.replace(r'\"', '').replace(r'\n', ' ')))

# Canonical BFS: never use TLC discovery order or fingerprints to break ties.
roots = sorted((s['cap'], s['mode'], k) for k, s in states.items() if s['op'] == 'Init')
paths = {k: (cap, mode, '') for cap, mode, k in roots}
work = deque(paths)
rows = []
while work:
    src = work.popleft()
    cap, mode, prefix = paths[src]
    for action, dst in sorted(edges[src]):
        state = states[dst]
        if state['op'] != action or state['cap'] != cap:
            raise ValueError(state)
        steps = prefix + action[0]
        rows.append((cap, mode, steps, state['result'], fifo(state['items']), fifo(state['warnings'])))
        if dst not in paths:
            paths[dst] = cap, mode, steps
            work.append(dst)

if len(roots) != 6 or len(paths) != 3044 or paths.keys() != states.keys() or len(rows) != 10355:
    raise ValueError('unexpected ActionQueue graph')
for row in rows:
    print(*row)
