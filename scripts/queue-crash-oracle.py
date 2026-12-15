#!/usr/bin/env python3
"""Extract single and double crash prefix lengths from TLC's QueueCrash DOT dump."""

import json
import re
import sys
from pathlib import Path
from typing import NamedTuple

# The bounded model has 47 nodes and 70 edges. Parse only TLC's DOT dialect.
MAX_BYTES = 128 * 1024
PREFIX_LENGTHS = {"<<>>": 0, "<<1>>": 1, "<<1, 2, 3>>": 3, "<<1, 2, 3, 4>>": 4}


class State(NamedTuple):
    crashes: int
    phase: str
    cursor: int
    length: int


INITIAL = State(0, "Pending", 1, 0)


def parse_state(label):
    fields = {}
    for line in json.loads(label).splitlines():
        if not line.startswith("/\\ "):
            raise ValueError(f"unexpected state expression {line}")
        key, value = line[3:].split(" = ", 1)
        if key in fields:
            raise ValueError(f"duplicate field {key}")
        fields[key] = value
    if fields.keys() != {"crashes", "phase", "cursor", "committed"}:
        raise ValueError("unexpected state fields")
    rows = fields["committed"]
    if rows not in PREFIX_LENGTHS:
        raise ValueError(f"invalid atomic prefix {rows}")
    state = State(
        int(fields["crashes"]),
        json.loads(fields["phase"]),
        int(fields["cursor"]),
        PREFIX_LENGTHS[rows],
    )
    if state.phase not in ("Pending", "Committed", "Down", "Done"):
        raise ValueError(f"unexpected phase {state}")
    if state.crashes not in range(3) or state.cursor not in range(1, 5):
        raise ValueError(f"out of bounds {state}")
    return state


def parse_graph(path):
    with path.open("rb") as stream:
        data = stream.read(MAX_BYTES + 1)
    if len(data) > MAX_BYTES:
        raise ValueError("oversized DOT dump")
    nodes, edges, roots = {}, [], []
    for line in data.decode().splitlines():
        edge = re.fullmatch(r'(-?\d+) -> (-?\d+) \[.*\];', line)
        if edge:
            edges.append(edge.groups())
            continue
        node = re.fullmatch(r'(-?\d+) \[label=("(?:[^"\\]|\\.)*"),(.*)\];?', line)
        if node:
            key, label, attrs = node.groups()
            if key in nodes:
                raise ValueError(f"duplicate node {key}")
            nodes[key] = parse_state(label)
            if attrs == "style = filled":
                roots.append(nodes[key])
        elif re.match(r'-?\d', line):
            raise ValueError("malformed node or edge")
    if roots != [INITIAL] or len(nodes) != 47 or len(set(nodes.values())) != 47:
        raise ValueError("unexpected initial state or node inventory")
    if len(edges) != 70:
        raise ValueError("unexpected edge count")
    graph = {state: {} for state in nodes.values()}
    for source, target in edges:
        before, after = nodes[source], nodes[target]
        if after.phase in graph[before]:
            raise ValueError(f"ambiguous {after.phase} successor of {before}")
        if after.length < before.length:
            raise ValueError("committed prefix shrank")
        graph[before][after.phase] = after
    for state, successors in graph.items():
        expected = {
            "Pending": "Committed",
            "Committed": "Done" if state.cursor == 3 else "Pending",
            "Done": "Done",
            "Down": "Pending",
        }
        phases = {expected[state.phase]}
        if state.phase != "Down" and state.crashes < 2:
            phases.add("Down")
        if successors.keys() != phases:
            raise ValueError(f"unexpected successor phases for {state}")
    return graph


def recoveries(graph, start):
    """Follow commit/retire edges, branching into Crash and Restart at each cut."""
    state = start
    for cursor in range(1, 4):
        committed = graph[state]["Committed"]
        retired = graph[committed]["Done" if cursor == 3 else "Pending"]
        if committed.cursor != cursor or retired.cursor != cursor + 1:
            raise ValueError("invalid cursor transition")
        if committed.crashes != start.crashes or retired.crashes != start.crashes:
            raise ValueError("crash count changed during normal progress")
        if committed.length != retired.length:
            raise ValueError("retirement changed the prefix")
        # After retire and before the next commit are separate Rust cut points
        # that project to the same corresponding Pending state in TLC.
        for cut in (state, committed, retired):
            down = graph[cut]["Down"]
            restart = graph[down]["Pending"]
            if down != State(start.crashes + 1, "Down", 1, cut.length):
                raise ValueError(f"invalid crash from {cut}")
            if restart != down._replace(phase="Pending"):
                raise ValueError(f"invalid restart from {down}")
            yield restart
        state = retired


def matrix(graph):
    for first in recoveries(graph, INITIAL):
        yield str(first.length) + "".join(
            str(second.length) for second in recoveries(graph, first)
        )


if __name__ == "__main__":
    if len(sys.argv) != 2:
        sys.exit("usage: queue-crash-oracle.py graph.dot")
    try:
        print("\n".join(matrix(parse_graph(Path(sys.argv[1])))))
    except (KeyError, ValueError, OSError) as error:
        sys.exit(f"invalid QueueCrash graph: {error}")
