"""Run against a built quality-invariants binary, using an isolated Git base."""
import json
from pathlib import Path
import subprocess
import sys
import tempfile

binary = Path(sys.argv[1]).resolve(strict=True)
with tempfile.TemporaryDirectory() as directory:
    root = Path(directory)
    def git(*args):
        subprocess.run(['git', *args], cwd=root, check=True)

    git('init', '-q')
    git('-c', 'user.name=fixture', '-c', 'user.email=test@example.org',
        'commit', '-qm', 'base', '--allow-empty')
    git('update-ref', 'refs/remotes/origin/main', 'HEAD')
    src = root / 'crates/vb_runtime/src/shard'
    src.mkdir(parents=True)
    lib = src / 'demo.rs'

    def check(command, status, files):
        run = subprocess.run([binary, command, '--changed'], cwd=root,
                             capture_output=True, text=True)
        report = json.loads(run.stdout)
        if (report['status'], report['result']['status'], report['result']['files'],
                run.returncode) != (status, status, files, int(status != 'pass')):
            raise AssertionError((command, status, report, run.returncode))

    for command in ['forbidden-scan', 'hotpath-scan']:
        check(command, 'nothing_scanned', 0)
        lib.write_text('fn clean() {}')
        check(command, 'pass', 1)
        lib.write_text('fn bad() { let _msg = format!("bad"); panic!("bad"); }')
        check(command, 'fail', 1)
        lib.unlink()
