"""Select the just-built writer graph, never arbitrary stale hashes from target/."""
import json
import sys
from pathlib import Path


def select(messages, selected):
    libraries = {}
    finished = False
    for line in messages:
        event = json.loads(line)
        if event['reason'] == 'build-finished':
            finished = event['success'] is True
        if event['reason'] != 'compiler-artifact':
            continue
        for filename in event['filenames']:
            path = Path(filename)
            if path.suffix == '.rlib':
                libraries.setdefault(event['target']['name'], set()).add(path)
    if not finished:
        raise SystemExit('no successful Cargo build-finished event')
    # Keep the real dependency search directory for transitive crates and macros.
    # An ambiguous direct dependency must fail instead of picking a newest hash.
    for name, paths in libraries.items():
        if len(paths) == 1:
            path = next(iter(paths))
            if not path.is_absolute() or not path.is_file():
                raise SystemExit(f'missing Cargo artifact: {path}')
            (selected / f'lib{name}.rlib').symlink_to(path)
    storage = selected / 'libvb_storage.rlib'
    if not storage.is_symlink():
        raise SystemExit('need one vb_storage Cargo artifact')
    print(storage.readlink().parent)


if __name__ == '__main__':
    select(sys.stdin, Path(sys.argv[1]))
