"""Replay TLC's process-crash and I/O cuts against the actual atomic_write syscall path."""
import os
from pathlib import Path
import signal
import subprocess
import sys
import tempfile

PROBE = Path(sys.argv[1]).resolve()
OPS = ['Create', 'Write', 'SyncFile', 'Rename', 'SyncDir']
TRACE = 'openat,write,fsync,rename,renameat,renameat2,exit_group'
BYTES = {'Old': b'previous artifact', 'New': b'compiled payload', 'Empty': b''}


def require(condition, message):
    if not condition:
        raise RuntimeError(message)


def invoke(root, injection=None):
    command = ['strace', '-y', '-o', '../trace', '-e', 'trace=' + TRACE]
    if injection:
        command += ['-e', 'inject=' + injection]
    proc = subprocess.run(command + [PROBE], cwd=root, check=False)
    return proc.returncode, (root.parent / 'trace').read_text().splitlines()


def transitions(root, log):
    # Resolve syscall ordinals from a clean run; loader openat calls vary by host.
    counts, targets, steps = {}, {}, []
    for line in log:
        call = line.partition('(')[0]
        counts[call] = counts.get(call, 0) + 1
        if call == 'openat' and 'O_CREAT' in line:
            require('O_EXCL' in line and f'<{root}/.tmp' in line, line)
            stage = line.rsplit('<', 1)[1].split('>')[0]
            op = 'Create'
        elif call == 'write':
            require(f'<{stage}>' in line and line.endswith(' = 16'), line)
            op = 'Write'
        elif call == 'fsync':
            require(line.endswith(' = 0'), line)
            if f'<{root}>' in line:
                op = 'SyncDir'
            else:
                require(f'<{stage}>' in line, line)
                op = 'SyncFile'
        elif call in ('rename', 'renameat', 'renameat2'):
            require(Path(stage).name in line and '"artifact"' in line and line.endswith(' = 0'), line)
            op = 'Rename'
        elif call == 'exit_group':
            op = 'Return'
        else:
            continue
        targets[op] = (call, counts[call])
        steps.append(op)
    require(steps == OPS + ['Return'], f'publication order mismatch: {steps}')
    return targets


def check_bytes(path, state):
    if state == 'Absent':
        require(not os.path.lexists(path), f'unexpected entry: {path}')
    else:
        require(not path.is_symlink() and path.read_bytes() == BYTES[state], f'{path}: expected {state}')


def replay(work, row, targets):
    initial, kind, cut, visible, staged = row.split('|')
    root = work / f'{initial}-{kind}-{cut}'
    root.mkdir()
    artifact = root / 'artifact'
    if initial == 'Old':
        artifact.write_bytes(BYTES['Old'])
        os.link(artifact, root / 'original')
    foreign = root / '.tmp-unrelated'
    foreign.write_bytes(b'unrelated')
    injection = None
    if kind != 'Success':
        call, ordinal = targets[cut]
        fault = 'signal=SIGKILL' if kind == 'Crash' else 'error=EIO'
        injection = f'{call}:{fault}:when={ordinal}'
    code, log = invoke(root, injection)
    require(code == {'Success': 0, 'Crash': -signal.SIGKILL, 'Error': 5}[kind], (row, code, log[-4:]))
    if kind == 'Error':
        require(any(line.startswith(call + '(') and 'EIO' in line and 'INJECTED' in line for line in log), row)
    if kind == 'Crash':
        require(any(line.startswith(call + '(') and line.endswith('= ?') for line in log), row)
    check_bytes(artifact, visible)
    names = set(root.iterdir()) - {foreign, artifact, root / 'original'}
    require(len(names) == int(staged != 'Absent'), (row, names))
    if names:
        check_bytes(names.pop(), staged)
    # Even an orphaned stage must not block a later complete publication.
    code, retry = invoke(root)
    require(code == 0 and transitions(root, retry) == targets, row)
    check_bytes(artifact, 'New')
    check_bytes(root / 'original', initial)
    require(foreign.read_bytes() == b'unrelated', row)


def main():
    rows = Path(sys.argv[2]).read_text().splitlines()
    expected = {(initial, kind, op) for initial in ('Absent', 'Old')
                for kind, ops in [('Crash', OPS + ['Return']), ('Error', OPS), ('Success', ['Return'])]
                for op in ops}
    require(len(rows) == len(expected) and {tuple(r.split('|')[:3]) for r in rows} == expected,
            'incomplete TLC cut matrix')
    with tempfile.TemporaryDirectory(dir=os.environ['TMPDIR']) as tmp:
        work = Path(tmp).resolve()
        baseline = work / 'baseline'
        baseline.mkdir()
        code, log = invoke(baseline)
        require(code == 0, 'publication failed')
        targets = transitions(baseline, log)
        for row in rows:
            replay(work, row, targets)
    print(f'{len(rows)} production paths replayed with retry')


if __name__ == '__main__':
    main()
