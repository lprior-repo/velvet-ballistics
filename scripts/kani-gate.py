"""Run only measured, mutation-tested proofs. Require exact module paths."""
import csv
import math
import os
from pathlib import Path
import subprocess
import sys

if len(sys.argv) != 2 or sys.argv[1] not in {"fast", "nightly"}:
    sys.exit("usage: kani-gate.py fast|nightly")
subprocess.run(["scripts/kani-checked.sh", "--version"], check=True)
seen = set()
selected = []
with Path("kani-gate.tsv").open() as manifest:
    for row in csv.DictReader(manifest, delimiter="\t"):
        crate, name = row["crate"], row["harness"]
        if (crate, name) in seen:
            sys.exit(f"duplicate proof {crate} {name}")
        seen.add((crate, name))
        duration = float(row["seconds"])
        if not math.isfinite(duration) or duration < 0 or row["stubbing"] not in {"yes", "no"}:
            sys.exit(f"invalid proof metadata for {crate} {name}")
        solver = row["solver"]
        if solver not in {"default", "z3"}:
            sys.exit(f"invalid solver for {crate} {name}")
        if (duration < 60) != (sys.argv[1] == "fast"):
            continue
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
            selected.append([
                "cargo", "test", "--locked", "-p", "vb_expr", "--lib",
                "expr_eval::implementation::tests::zero_division_operand_matrix", "--", "--exact",
            ])
        selected.append(args)
if not selected:
    sys.exit(f"missing {sys.argv[1]} Kani gate entries")
env = os.environ.copy()
if sys.argv[1] == "nightly":
    env.setdefault("KANI_TIMEOUT_SECONDS", "1800")
for args in selected:
    if args[0] == "cargo":
        result = subprocess.run(args, check=True, env=env, stdout=subprocess.PIPE, text=True)
        print(result.stdout, end="")
        if "test result: ok. 1 passed;" not in result.stdout:
            sys.exit("missing zero-division matrix")
    else:
        subprocess.run(args, check=True, env=env)
