#!/usr/bin/env python3
"""Fetch the shared CLI check explicitly; verify it again for each offline full gate."""

import hashlib
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import urllib.request

ROOT = Path(__file__).resolve().parents[1]
COMMIT = "3e14cd9fca452dbe956f5a9d1bd9a6f4c9a59d1e"
SHA256 = "2ce4a64109af013776d38b63981a362c1c4259a3bcf0beb40a62e530e6b9ac71"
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


def check(cargo):
    if not CHECK.is_file():
        sys.exit('cli-conformance: run python3 scripts/check-cli.py --fetch first')
    data = CHECK.read_bytes()
    verify(data)
    build = subprocess.run(
        [cargo, 'build', '--locked', '--offline', '-p', 'winter-workspace',
         '--message-format=json-render-diagnostics'], cwd=ROOT, stdout=subprocess.PIPE, check=True)
    for line in build.stdout.splitlines():
        event = json.loads(line)
        if (event['reason'] == 'compiler-artifact' and event['target']['name'] == 'winter-workspace'
                and event['executable']):
            # Execute exactly the bytes that passed verification, even during a concurrent fetch.
            result = subprocess.run([sys.executable, '-', '--skip', 'bare-help', '--skip', 'topic-exit',
                                     '--', event['executable']], input=data)
            return result.returncode
    sys.exit('cli-conformance: cargo did not report the workspace executable')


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
