#!/usr/bin/env python3
"""Manual gate controls using the pinned checker and the actual example parser."""

import os
from pathlib import Path
import runpy
import select
import signal
import subprocess
import sys
import tempfile

PYTHON = sys.executable
HERE = Path(__file__).resolve()


BARE = [(), *((name,) for name in ('env', 'inspect', 'plugin', 'repo', 'service', 'standalone'))]


def proxy(binary, selector, *args):
    silent = selector == 'no-scope' and args in BARE
    result = subprocess.run([binary, *args], stdout=subprocess.PIPE,
                            stderr=subprocess.DEVNULL if silent else None)
    data = result.stdout
    if selector == 'missing-repo-example':
        block = b'\nExamples:\n  winter-workspace repo add https://github.com/c5xlabs/winter.git\n'
        sys.stdout.buffer.write(data.replace(block, b'\n'))
        sys.exit(result.returncode)
    for path in (b'provision', b'provision clean'):
        prefix = b'  winter-workspace ' + path + b' beta '
        data = data.replace(prefix + b'--dry-run\n', prefix + b'--name ' + (selector if selector == 'no-scope' else 'feature.db').encode() + b' --dry-run\n')
    standalone = b'  winter-workspace repo add https://fixture.invalid/web.git --standalone'
    expansions = {'history': b'"beta!z9a327"', 'quoted-history': b"'beta!z9a327'",
                  'variable': b'"$PATTERNS"', 'literal': b"'$PATTERNS'", 'escaped': br'"\$PATTERNS"'}
    if selector in expansions:
        data = data.replace(b"env clean 'beta/*' --dry-run", b'env clean ' + expansions[selector] + b' --dry-run')
    if selector in ('adjacent', 'blank'):
        gap = b'\n' if selector == 'blank' else b''
        data = data.replace(b"env clean 'beta/*' --dry-run", b"env clean 'beta/*' \\\n" + gap + b'    --dry-run')
    pattern = b'beta | cat' if selector == 'no-scope' else b"'beta|cat'"
    if selector == 'invalid-literal':
        pattern = b"'beta | cat'"
    data = data.replace(b"env clean 'beta/*' --dry-run", b'env clean ' + pattern + b' --dry-run')
    if selector == 'no-scope':
        # A backslash in a comment does not continue the line. The parser must see the second argv.
        checkout = b'  winter-workspace checkout beta feature/search'
        data = data.replace(checkout + b'\n', checkout + b' # note \\\n  winter-workspace checkout beta bad..branch\n')
        data = data.replace(b'inspect path reports', b'inspect path bad/kind')
        standalone += b' --pinned'
        data = data.replace(b'\nExamples:\n  winter-workspace prune --dry-run\n', b'\n')
    data = data.replace(b'  winter-workspace repo add https://github.com/c5xlabs/winter.git\n',
                        standalone + b'\n')
    sys.stdout.buffer.write(data)
    sys.exit(result.returncode)


def examples(data, binaries, invocation):
    for selector in ('feature.db', 'no-scope', 'adjacent', 'blank', 'variable', 'literal', 'escaped',
                     'history', 'quoted-history', 'missing-repo-example', 'invalid-literal'):
        command = [PYTHON, HERE, 'proxy', binaries['winter-workspace'], selector]
        args = invocation(binaries['validate-example'], command)
        assert [args[i + 1] for i, arg in enumerate(args) if arg == '--skip'] == ['bare-help', 'topic-exit']
        result = subprocess.run(args, input=data, stdout=subprocess.PIPE)
        lines = result.stdout.decode().splitlines()
        if selector == 'invalid-literal':
            assert result.returncode == 1 and any('env clean: examples:' in line and 'not a valid branch name' in line
                                                  for line in lines), lines
        elif selector == 'missing-repo-example':
            assert result.returncode == 1 and len(lines) == 1, lines
            assert 'repo add: examples: has no example' in lines[0], lines
        elif selector in ('variable', 'history'):
            assert result.returncode == 1 and any('env clean: examples:' in line and 'shell expansion' in line
                                                  for line in lines), lines
        elif selector == 'blank':
            assert result.returncode == 1 and any('env clean: examples: has --dry-run, but its first example' in line
                                                  for line in lines), lines
        elif selector != 'no-scope':
            assert result.returncode == 0 and not lines, lines
        else:
            assert result.returncode == 1 and len(lines) == 7 + len(BARE), lines
            for path in BARE:
                prefix = ' '.join(('winter-workspace', *path))
                assert any(line.startswith(prefix + ': help-forms: run bare,') for line in lines), lines
            assert any('env clean: examples:' in line and 'single invocation' in line for line in lines), lines
            assert any("checkout: examples: 'winter-workspace checkout beta bad..branch' does not parse" in line
                       and "not a valid branch name" in line for line in lines), lines
            assert any('inspect path: examples:' in line and 'does not parse' in line for line in lines), lines
            assert any('repo add: examples:' in line and '--pinned applies to project repositories only' in line
                       for line in lines), lines
            assert any('prune: examples: has no example' in line for line in lines), lines
            for path in ('provision', 'provision clean'):
                assert any(f'{path}: examples:' in line and "invalid --name 'no-scope'" in line for line in lines), lines


def cancellation(data, root, interrupt):
    # The probe holds the only writer open. EOF after its group ID proves it exited.
    pipe = root / ('interrupt' if interrupt else 'timeout')
    os.mkfifo(pipe)
    read = os.open(pipe, os.O_RDONLY | os.O_NONBLOCK)
    leader = 'import subprocess,sys; sys.exit(subprocess.call(sys.argv[1:]))'
    with os.fdopen(read, 'rb', buffering=0) as seen, subprocess.Popen(
        [PYTHON, '-c', leader, PYTHON, '-', '--gate-group', '--timeout', '10' if interrupt else '1',
         '--', PYTHON, HERE, 'block', pipe], env=dict(os.environ, TMPDIR=str(root)),
        stdin=subprocess.PIPE, stderr=subprocess.PIPE, start_new_session=True,
    ) as child:
        try:
            child.stdin.write(data)
            child.stdin.close()
            assert select.select([seen], [], [], 5)[0], 'probe did not start'
            assert int(seen.readline()) == child.pid, 'probe escaped the group'
            if interrupt:
                os.killpg(child.pid, signal.SIGKILL)
            assert child.wait(timeout=5) == -signal.SIGKILL
            assert select.select([seen], [], [], 5)[0] and seen.read() == b'', 'probe survived'
            if not interrupt:
                assert b'CLI probe timed out' in child.stderr.read()
        finally:
            if child.poll() is None:
                os.killpg(child.pid, signal.SIGKILL)


def exercise():
    gate = runpy.run_path(str(HERE.with_name('check-cli.py')))
    data = gate['checker']()
    examples(data, gate['build_cli']('cargo'), gate['invocation'])
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        nested = root / 'workspace'
        (nested / '.winter').mkdir(parents=True)
        (nested / '.winter/config.toml').touch()
        marker = root / 'started'
        result = subprocess.run([PYTHON, '-', '--', 'touch', marker], env=dict(os.environ, TMPDIR=str(nested)),
                                input=data, capture_output=True)
        assert result.returncode == 2 and b'unsafe scratch' in result.stderr and not marker.exists()
        for interrupt in (True, False):
            cancellation(data, root, interrupt)
    print('CLI gate controls passed')


if __name__ == '__main__':
    if not __debug__:
        sys.exit('run with Python assertions enabled')
    if len(sys.argv) == 1:
        exercise()
    elif sys.argv[1] == 'proxy':
        proxy(*sys.argv[2:])
    elif sys.argv[1] == 'block':
        with open(sys.argv[2], 'w') as pipe:
            print(os.getpgrp(), file=pipe, flush=True)
            signal.pause()
