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
COMMIT = "66f0bd23d26fa3903c40ceb332ee33d6c2d6cc77"
SHA256 = "9d8e4b57bf0607888b50ee2ec1162eb81d2c4631dd7697dec47d00644573a81e"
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


def check(cargo):
    data = checker()
    binaries = build_cli(cargo)
    # The gate owns this step's process group. Keep every probe inside it for cancellation.
    group = ['--gate-group'] if os.getpgrp() == os.getpid() else []
    return subprocess.run([sys.executable, '-', *group, '--skip', 'bare-help', '--skip', 'topic-exit',
                           '--example-parser', binaries['validate-example'], '--', binaries['winter-workspace']],
                          input=data).returncode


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
