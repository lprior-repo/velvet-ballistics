#!/usr/bin/env python3
"""Project TLC's normal admission edges into the shard DST fixture.

Each row contains owners, capacity (runs, cost, steps), usage (cost, steps),
then allowed submit, release and adjust masks. Run 1 occupies the low bit.
Adjust targets use lexicographic capacity order. Missing accepted transitions
denote refusal. Refuse itself is existential and carries no request identity.
"""

import itertools
import json
import re
import sys
from pathlib import Path
from typing import NamedTuple

LIMITS = list(itertools.product((1, 3), (2, 6), (2, 6)))
MAX_BYTES = 4 * 1024 * 1024


class State(NamedTuple):
    phase: tuple
    capacity: tuple
    refused: bool


def parse_node(label):
    lines = json.loads(label).splitlines()
    fields = dict(line.removeprefix("/\\ ").split(" = ", 1) for line in lines)
    if len(lines) != 8 or fields.keys() != {
        "phase", "capacity", "refused", "owners", "durable", "count", "cost", "steps"
    }:
        raise ValueError("unexpected TLC state fields")
    phase = tuple(json.loads("[" + fields["phase"][2:-2] + "]"))
    cap = re.fullmatch(
        r"\[runs \|-> ([13]), maxCost \|-> ([26]), maxSteps \|-> ([26])\]",
        fields["capacity"],
    )
    if not cap or len(phase) != 3 or fields["refused"] not in ("TRUE", "FALSE"):
        raise ValueError(f"invalid state {fields}")
    state = State(phase, tuple(map(int, cap.groups())), fields["refused"] == "TRUE")
    owners = json.loads("[" + fields["owners"][1:-1] + "]")
    if owners != [i for i, p in enumerate(phase, 1) if p in ("active", "staged")]:
        raise ValueError(f"wrong owners {fields}")
    if len(owners) != int(fields["count"]):
        raise ValueError(f"wrong count {fields}")
    mask = sum(1 << (r - 1) for r in owners)
    return state, (mask, int(fields["cost"]), int(fields["steps"]))


def parse_graph(path):
    with path.open("rb") as stream:
        data = stream.read(MAX_BYTES + 1)
    if len(data) > MAX_BYTES:
        raise ValueError("oversized graph")
    nodes, usage, edges, roots = {}, {}, [], []
    for line in data.decode().splitlines():
        edge = re.fullmatch(r'(-?\d+) -> (-?\d+) \[.*\];', line)
        if edge:
            edges.append(edge.groups())
            continue
        node = re.fullmatch(r'(-?\d+) \[label=("(?:[^"\\]|\\.)*"),(.*)\];?', line)
        if node:
            key, label, attrs = node.groups()
            state, charges = parse_node(label)
            if key in nodes or state in usage:
                raise ValueError(f"ambiguous vertex {key}")
            nodes[key], usage[state] = state, charges
            if attrs == "style = filled":
                roots.append(state)
        elif re.match(r"-?\d", line):
            raise ValueError("malformed node or edge")
    if roots != [State(("new",) * 3, LIMITS[-1], False)]:
        raise ValueError("unexpected root")
    if len(nodes) != 1829 or len(edges) != 18674:
        raise ValueError("incomplete graph")
    graph = {state: set() for state in usage}
    for source, target in edges:
        graph[nodes[source]].add(nodes[target])
    return graph, usage


def outcomes(graph, state):
    successors = graph[state]
    submit = release = adjust = 0
    for index, phase in enumerate(state.phase):
        def change(destination):
            phases = list(state.phase)
            phases[index] = destination
            return State(tuple(phases), state.capacity, False)

        if phase == "active":
            if change("released") not in successors:
                raise ValueError(f"missing release {state}")
            release |= 1 << index
        elif change("staged") in successors:
            if change("active") not in graph[change("staged")]:
                raise ValueError(f"missing persist {state}")
            submit |= 1 << index
    for index, capacity in enumerate(LIMITS):
        if State(state.phase, capacity, False) in successors:
            adjust |= 1 << index
    if (submit != 7 or adjust != 255) != (state._replace(refused=True) in successors):
        raise ValueError(f"refusal mismatch {state}")
    return submit, release, adjust


def project(path):
    graph, usage = parse_graph(path)
    rows = {}
    for state, (owners, cost, steps) in usage.items():
        if not set(state.phase) <= {"active", "new", "released"}:
            continue
        key = (owners, *state.capacity)
        values = (cost, steps, *outcomes(graph, state))
        # A previous refusal or release must not alter future eligibility.
        if rows.setdefault(key, values) != values:
            raise ValueError(f"history-dependent outcomes {state}")
    if len(rows) != 35:
        raise ValueError("unexpected number of reachable ledger projections")
    for key in sorted(rows):
        print(*key, *rows[key])


if __name__ == "__main__":
    project(Path(sys.argv[1]))
