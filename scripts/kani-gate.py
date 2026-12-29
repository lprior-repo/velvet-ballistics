"""Run measured selectors, not a claim that today's sources have passed Kani."""
import csv
import hashlib
import io
import math
import os
from pathlib import Path
import re
import runpy
import shlex
import shutil
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[1]
MANIFEST = ROOT / "verification/kani/kani-gate.tsv"
# Historical inventory plus the three remeasured secret-taint proofs (457eac9d7).
# test_gate.py reconstructs the original inventory to check all 551 retained rows.
IDENTITY = "9e29b56091ea2d05cc0223c7fb73deda6b742110e53acb55a2324d6d085ac015"
COUNTS = {"fast": 43, "nightly": 511}


def select(raw, gate):
    reader = csv.DictReader(io.StringIO(raw.decode()), delimiter="\t")
    if reader.fieldnames != ["crate", "harness", "seconds", "stubbing", "solver"]:
        sys.exit("invalid Kani gate header")
    seen = set()
    selected = []
    for row in reader:
        crate, name = row["crate"], row["harness"]
        if None in row or None in row.values() or not re.fullmatch(r"\w+(::\w+)+", name):
            sys.exit(f"invalid proof row {reader.line_num}")
        if (crate, name) in seen:
            sys.exit(f"duplicate proof {crate} {name}")
        seen.add((crate, name))
        try:
            duration = float(row["seconds"])
        except ValueError:
            sys.exit(f"invalid duration for {crate} {name}")
        if not math.isfinite(duration) or duration <= 0 or row["stubbing"] not in {"yes", "no"}:
            sys.exit(f"invalid proof metadata for {crate} {name}")
        if row["solver"] not in {"default", "z3"}:
            sys.exit(f"invalid solver for {crate} {name}")
        if (duration < 60) == (gate == "fast"):
            selected.append(row)
    if not selected:
        sys.exit(f"missing {gate} Kani gate entries")
    if len(seen) != sum(COUNTS.values()) or len(selected) != COUNTS[gate]:
        sys.exit(f"incomplete Kani gate: {len(seen)} total, {len(selected)} {gate}")
    if hashlib.sha256(raw).hexdigest() != IDENTITY:
        sys.exit("Kani manifest identity differs from measured inventory")
    return selected


def preflight(rows):
    # A negative screen only. A leaf declaration does NOT prove module linkage.
    proofs = runpy.run_path(str(ROOT / "scripts/kani-source.py"))["proofs"]
    known = {}
    missing = []
    for row in rows:
        crate, name = row["crate"], row["harness"]
        if crate not in known:
            files = (ROOT / "crates" / crate / "src").rglob("*.rs")
            known[crate] = {function for path in files for function in proofs(path)}
        if name.split("::")[-1] not in known[crate]:
            missing.append(f"{crate} {name}")
    if missing:
        sys.exit("measured proofs unavailable: " + ", ".join(missing))


def check_output(name, output):
    lines = output.splitlines()
    checked = [line for line in lines if line.startswith("Checking harness ")]
    summaries = [line for line in lines if line.startswith("Complete - ")]
    if checked != [f"Checking harness {name}..."] or summaries != [
        "Complete - 1 successfully verified harnesses, 0 failures, 1 total."
    ]:
        sys.exit(f"expected one successful exact Kani harness: {name}")


def commands(rows):
    for row in rows:
        crate, name, solver = row["crate"], row["harness"], row["solver"]
        args = ["scripts/kani-checked.sh", "--lib", "-p", crate, "--all-features",
                "--exact", "--harness", name]
        if (crate, name) == ("vb_core", "engine::signals::step_budget_transition"):
            # try_take returns only a scalar or StepCounterOverflow. An owned
            # vector in any other error variant cannot have a drop iteration.
            args.extend(["--unwind", "1"])
        if solver == "z3":
            args.extend(["--solver", "z3"])
        if row["stubbing"] == "yes":
            args.extend(["-Z", "stubbing"])
        if (crate, name) == ("vb_expr", "expr_proofs::scalar_ops::verify_div_remaining_operand_pairs"):
            # Kani rejects the intermediate IEEE NaN before the evaluator
            # can convert it to NonFiniteFloat. Exercise those inputs in Rust.
            yield [
                "cargo", "test", "--locked", "-p", "vb_expr", "--lib",
                "expr_eval::implementation::tests::zero_division_operand_matrix", "--", "--exact",
            ]
        yield args


def run_command(args, env):
    def run(child_env):
        return subprocess.run(args, env=child_env, cwd=ROOT, stdout=subprocess.PIPE, text=True)

    if args != [
        "scripts/kani-checked.sh", "--lib", "-p", "vb_core", "--all-features", "--exact",
        "--harness", "ids::kani_shard_index_bounds::shard_index_u64_max", "--solver", "z3",
    ]:
        return run(env)

    # Bit-blasting MAX % symbolic_count times out. CBMC launches z3 by name
    # without a solver-options flag. Change only its decision procedure, not
    # the SMT input, covers, timeout, or the solver used by any other proof.
    solver = shutil.which("z3", path=env["PATH"])
    if solver is None:
        sys.exit("z3 is required for the MAX shard-index proof")
    with tempfile.TemporaryDirectory(prefix="kani-shard-") as directory:
        launcher = Path(directory) / "z3"
        executable = shlex.quote(os.path.abspath(solver))
        launcher.write_text(f'#!/bin/sh\nexec {executable} smt.bv.solver=2 "$@"\n')
        launcher.chmod(0o700)
        return run({**env, "PATH": directory + os.pathsep + env["PATH"]})


def main(gate):
    try:
        selected = select(MANIFEST.read_bytes(), gate)
    except (OSError, UnicodeError, csv.Error) as error:
        sys.exit(f"cannot read measured Kani manifest: {error}")
    preflight(selected)
    subprocess.run(["scripts/kani-checked.sh", "--version"], check=True, cwd=ROOT)
    env = os.environ.copy()
    if gate == "nightly":
        env.setdefault("KANI_TIMEOUT_SECONDS", "1800")
    for args in commands(selected):
        result = run_command(args, env)
        print(result.stdout, end="", flush=True)
        result.check_returncode()
        if args[0] == "cargo":
            if "test result: ok. 1 passed;" not in result.stdout:
                sys.exit("missing zero-division matrix")
        else:
            check_output(args[args.index("--harness") + 1], result.stdout)


if __name__ == "__main__":
    if len(sys.argv) != 2 or sys.argv[1] not in COUNTS:
        sys.exit("usage: kani-gate.py fast|nightly")
    main(sys.argv[1])
