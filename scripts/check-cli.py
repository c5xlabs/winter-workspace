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
COMMIT = "ebb503a9f15a7c8ffde11d485ef420026a47ec7b"
SHA256 = "7f00c7e6062c98f39d8e3f21fca3c7b21e2c5828d7bf373128ac738164d3e0b3"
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
