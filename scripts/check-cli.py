#!/usr/bin/env python3
"""Fetch the shared CLI check explicitly; verify it again for each offline full gate."""

import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import urllib.request

ROOT = Path(__file__).resolve().parents[1]
COMMIT = "448ebb69d53945741638b238a87428bb9d93cba6"
SHA256 = "34a13d4ec80e029cb24b1a24f186d9ab8e0e33158de73d8dfd523de4ca77a5aa"
CHECK = ROOT / '.tools' / 'cli-conformance.py'


def verify(data):
    if hashlib.sha256(data).hexdigest() != SHA256:
        sys.exit('cli-conformance: checksum mismatch; run python3 scripts/check-cli.py --fetch')


def fetch():
    url = f'https://raw.githubusercontent.com/c5xlabs/winter/{COMMIT}/scripts/cli-conformance.py'
    with urllib.request.urlopen(url, timeout=30) as response:
        data = response.read()
    verify(data)
    CHECK.parent.mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory(dir=CHECK.parent) as stage:
        script = Path(stage) / CHECK.name
        script.write_bytes(data)
        script.replace(CHECK)


def checker():
    if not CHECK.is_file():
        sys.exit('cli-conformance: run python3 scripts/check-cli.py --fetch first')
    data = CHECK.read_bytes()
    verify(data)
    return data


def build_cli(cargo):
    build = subprocess.run(
        [cargo, 'build', '--locked', '--offline', '-p', 'winter-workspace',
         '--bin', 'winter-workspace', '--example', 'validate-example',
         '--message-format=json-render-diagnostics'], cwd=ROOT, stdout=subprocess.PIPE, check=True)
    binaries = {}
    for line in build.stdout.splitlines():
        event = json.loads(line)
        if event['reason'] == 'compiler-artifact' and event['executable']:
            binaries[event['target']['name']] = event['executable']
    if not {'winter-workspace', 'validate-example'} <= binaries.keys():
        sys.exit('cli-conformance: cargo did not report both executables')
    return binaries


def invocation(parser, command):
    # The gate owns this step's process group. Keep every probe inside it for cancellation.
    group = ['--gate-group'] if os.getpgrp() == os.getpid() else []
    return [sys.executable, '-', *group, '--skip', 'bare-help', '--skip', 'topic-exit',
            '--example-parser', parser, '--', *command]


def check(cargo):
    data = checker()
    binaries = build_cli(cargo)
    args = invocation(binaries['validate-example'], [binaries['winter-workspace']])
    return subprocess.run(args, input=data).returncode


if __name__ == '__main__':
    try:
        if sys.argv[1:] == ['--fetch']:
            fetch()
        elif len(sys.argv) == 2:
            sys.exit(check(sys.argv[1]))
        else:
            sys.exit('usage: check-cli.py --fetch | CARGO')
    except (OSError, subprocess.CalledProcessError) as error:
        sys.exit(f'cli-conformance: {error}')
