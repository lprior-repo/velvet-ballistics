"""Run only measured, mutation-tested proofs. Require exact module paths."""
import csv
from pathlib import Path
import subprocess
import sys

if len(sys.argv) != 2 or sys.argv[1] not in {"fast", "nightly"}:
    sys.exit("usage: kani-gate.py fast|nightly")
subprocess.run(["scripts/kani-checked.sh", "--version"], check=True)
seen = set()
with Path("kani-gate.tsv").open() as manifest:
    for row in csv.DictReader(manifest, delimiter="\t"):
        crate, name = row["crate"], row["harness"]
        if (crate, name) in seen:
            sys.exit(f"duplicate proof {crate} {name}")
        seen.add((crate, name))
        if (float(row["seconds"]) < 60) != (sys.argv[1] == "fast"):
            continue
        args = ["scripts/kani-checked.sh", "--lib", "-p", crate, "--all-features",
                "--exact", "--harness", name]
        if row["stubbing"] == "yes":
            args.extend(["-Z", "stubbing"])
        subprocess.run(args, check=True)
if not seen:
    sys.exit("missing Kani gate entries")
