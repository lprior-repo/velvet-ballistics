"""List source declarations without compiling unrelated proofs (Kani #5101)."""
import json
import os
from pathlib import Path
import re
import sys
import tomllib


def proofs(path):
    source = path.read_text()
    for match in re.finditer(r"(?m)^\s*#\[kani::proof\]", source):
        function = re.search(r"\bfn\s+(\$?\w+)", source[match.end():])
        if not function:
            sys.exit(f"Missing proof function in {path}")
        if function[1] != "$name":
            yield function[1]
    yield from re.findall(r"(?m)^\s*budget_case!\(\s*(\w+),", source)


if __name__ == "__main__":
    root = Path(sys.argv[1])
    manifest = tomllib.loads((root / "Cargo.toml").read_text())
    for feature in filter(None, os.getenv("KANI_FEATURES", "").split(",")):
        package, _, name = feature.rpartition("/")
        if package and package != manifest["package"]["name"] or name not in manifest.get("features", {}):
            sys.exit(f"Unknown feature {feature}")
    found = {}
    for folder in ("src", "tests"):
        for path in sorted((root / folder).rglob("*.rs")):
            names = list(proofs(path))
            if names:
                found[str(path.relative_to(root))] = names
    print(json.dumps({"source-harnesses": found,
                      "totals": {"standard-harnesses": sum(map(len, found.values()))}}))
