#!/usr/bin/env python3
"""Check the recorded IpcDurability turns, not the socket implementation itself.

Adaptation of rescue a0ca8eed1, not a Lean proof. That draft initializes an
undeclared turn, never emits its generic refused reply, lets mismatch erase
committed rows and queues even terminal prefixes. The traces only exercise
mismatch BEFORE admission. Lost network replies are not lost writes, direct
Journaled admission need not sync, and QueueFull is a cancel commit refusal.
This checks state at turn boundaries, not ordering within an atomic turn.
"""

from pathlib import Path
import unittest

FIXTURE = (Path(__file__).resolve().parents[1] /
           "crates/workspace_tests/tests/fixtures/ipc_durability.txt")
HEADER = "-/Accepted/Budget/Compatibility/Origin"
STEP = HEADER + "/Started/Answer42/Succeeded"
STOP = STEP + "/Cancelled"
FINISH = STEP + "/Finishing/FinishedStep/Finished"


def before_crash(adapter, profile, capacity):
    # Each tuple is operation, reply, active, queued commands, stable prefix.
    strict = profile == "Strict"
    admitted = HEADER if strict or adapter != "direct" else "-"
    driven = STEP if strict else admitted
    yield "Mismatch", "CommandPayloadMismatch", 0, 0, "-"
    yield "Submit", "AcceptedRun", 1, 0, admitted
    yield "Duplicate", "RunAlreadyExists", 1, 0, admitted
    yield "Drive", "Ok", 1, 0, driven
    yield "Cancel", "AcceptedRun", 1, 1, driven
    # Only shared direct Journaled has eight rows held by a second run.
    # Its seven unsynced rows leave no room for Cancelled at capacity 15.
    if capacity == 15:
        yield "Commit", "QueueFull", 1, 0, driven
        yield "Flush", "Ok", 1, 0, STEP
    else:
        yield "Commit", "Ok", 0, 0, STOP if strict else driven
        yield "Flush", "Ok", 0, 0, STOP


def after_crash(stable, profile):
    yield "Reopen", "Ok", 0, 0, stable
    if stable in ("-", STOP):
        yield "Recover", "NoData" if stable == "-" else "Terminal", 0, 0, stable
        return
    at_entry = stable == HEADER
    yield "Recover", "ResumeEntry" if at_entry else "ResumeFinish", 0, 1, stable
    if at_entry:
        yield "Resume", "Set", 1, 0, STEP if profile == "Strict" else stable
    yield "Resume", "Finished", 0, 0, FINISH if profile == "Strict" else stable
    if profile == "Journaled":
        yield "Flush", "Ok", 0, 0, FINISH


def check_trace(key, turns):
    _, adapter, profile, capacity, cut = key
    expected = list(before_crash(adapter, profile, capacity))[:cut]
    expected.extend(after_crash(expected[-1][-1], profile))
    if sorted(turns) != list(range(len(expected))):
        raise ValueError(f"{key}: missing or extra turn")
    written = 0
    for turn, (op, reply, active, queued, stable) in enumerate(expected):
        row = turns[turn]
        delivery = "Lost" if adapter == "network" and op == "Submit" else "Observed"
        actual = row[6:12] + [row[13]]
        wanted = [op, reply, delivery, str(1000 * (turn + 1)), str(active), str(queued), stable]
        if actual != wanted:
            raise ValueError(f"{key} turn {turn}: {actual} != {wanted}")
        if op == "Reopen":
            written = stable.count("/")
        elif op == "Commit" and reply == "Ok":
            written += 1
        else:
            written += {"Submit": 4, "Drive": 3, "Resume": 3}.get(op, 0)
        shared = (adapter, profile) == ("direct", "Journaled")
        held = 8 if shared and turn < cut and 3 <= turn <= 5 else 0
        pending = written - stable.count("/") + held
        if row[12] != str(pending) or not 0 <= pending <= capacity:
            raise ValueError(f"{key} turn {turn}: pending writes {row[12]} != {pending}")


def check(rows):
    traces = {}
    for row in rows:
        if len(row) != 14:
            raise ValueError(f"invalid durability row: {row}")
        key = (*row[:3], int(row[3]), int(row[4]))
        turns = traces.setdefault(key, {})
        turn = int(row[5])
        if turn in turns:
            raise ValueError(f"{key}: repeated turn {turn}")
        turns[turn] = row
    expected = {
        (command, adapter, profile, capacity, cut)
        for command in ("SubmitRun", "SubmitRunInline")
        for adapter in ("socket", "network", "direct")
        for profile in ("Strict", "Journaled")
        for capacity in (15, 16)
        if capacity == 16 or (adapter, profile) == ("direct", "Journaled")
        for cut in range(1, 8)
    }
    if traces.keys() != expected:
        raise ValueError(f"incorrect crash-cut inventory: {traces.keys() ^ expected}")
    for key, turns in traces.items():
        check_trace(key, turns)
    return len(traces)


class Acknowledgements(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.rows = [line.split("|") for line in FIXTURE.read_text().splitlines()]

    def test_inventory(self):
        self.assertEqual(len(self.rows), 688)
        self.assertEqual(check(self.rows), 98)

    def test_invalid_transitions(self):
        # Change a single observation, preserving the fixture size and trace keys.
        cases = [
            ("Mismatch", "CommandPayloadMismatch", 7, "AcceptedRun"),
            ("Submit", "AcceptedRun", 13, "-/Accepted/Budget/Compatibility"),
            ("Submit", "AcceptedRun", 8, "Observed"),
            ("Duplicate", "RunAlreadyExists", 7, "AcceptedRun"),
            ("Duplicate", "RunAlreadyExists", 13, "-"),
            ("Cancel", "AcceptedRun", 11, "0"),
            ("Commit", "QueueFull", 10, "0"),
            ("Commit", "QueueFull", 12, "16"),
            ("Reopen", "Ok", 13, "-"),
            ("Reopen", "Ok", 12, "4"),
            ("Recover", "Terminal", 11, "1"),
            ("Recover", "NoData", 11, "1"),
            ("Recover", "ResumeEntry", 7, "ResumeFinish"),
            ("Resume", "Set", 10, "0"),
            ("Resume", "Finished", 13, STOP),
            ("Duplicate", "RunAlreadyExists", 5, "1"),
        ]
        for op, reply, field, replacement in cases:
            with self.subTest(op=op, reply=reply, field=field):
                rows = [row.copy() for row in self.rows]
                target = next(
                    r for r in rows
                    if r[6:8] == [op, reply] and r[field] != replacement
                    and (op != "Submit" or field != 13 or r[1] == "socket")
                )
                target[field] = replacement
                with self.assertRaises(ValueError):
                    check(rows)


if __name__ == "__main__":
    unittest.main()
