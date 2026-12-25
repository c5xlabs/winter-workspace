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
    if selector in ('extra-operand', 'extra-detail', 'extra-usage', 'missing-shorts'):
        result = subprocess.run([binary, *args], capture_output=True)
        out, err = result.stdout, result.stderr
        if selector == 'extra-operand':
            # Keep the diagnostic usage consistent so only the advertised example is wrong.
            usage = b'Usage: winter-workspace env clean [OPTIONS] <PATTERNS>...'
            if usage in out:
                out = out.replace(usage, usage + b' <SECOND>').replace(
                    b'Arguments:\n', b'Arguments:\n  <SECOND>       Another required value\n')
            err = err.replace(usage, usage + b' <SECOND>')
        if selector == 'missing-shorts' and args in ((), ('-h',), ('--help',), ('help',)):
            def strip_shorts(text):
                return text.replace(b'-h, --help', b'    --help').replace(b'-V, --version', b'    --version')
            out, err = strip_shorts(out), strip_shorts(err)
        if err.startswith(b'error: unknown command '):
            if selector == 'extra-detail':
                err = err.replace(b'\ntip:', b'\ninternal detail\ntip:')
            if selector == 'extra-usage':
                err = err.replace(b'\nFor help,', b'\nUsage: bogus\nFor help,')
        sys.stdout.buffer.write(out)
        sys.stderr.buffer.write(err)
        sys.exit(result.returncode)
    silent = selector == 'no-scope' and args in BARE
    result = subprocess.run([binary, *args], stdout=subprocess.PIPE,
                            stderr=subprocess.DEVNULL if silent else None)
    data = result.stdout
    if selector == 'topic-success':
        sys.stdout.buffer.write(data)
        sys.exit(0 if args[:1] == ('context',) and result.returncode == 1 else result.returncode)
    if selector in ('duplicate-chain', 'duplicate-cut'):
        replacement = b'beta beta main' if selector == 'duplicate-chain' else b'beta main --cut beta'
        data = data.replace(b"restack gamma beta 'origin/{main}' --dry-run", b'restack ' + replacement + b' --dry-run')
        sys.stdout.buffer.write(data)
        sys.exit(result.returncode)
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
    for selector in ('extra-operand', 'extra-detail', 'extra-usage', 'missing-shorts',
                     'topic-success', 'feature.db', 'no-scope', 'adjacent', 'blank', 'variable', 'literal', 'escaped',
                     'history', 'quoted-history', 'missing-repo-example', 'invalid-literal', 'duplicate-chain', 'duplicate-cut'):
        command = [PYTHON, HERE, 'proxy', binaries['winter-workspace'], selector]
        args = invocation(binaries['validate-example'], command)
        assert [args[i + 1] for i, arg in enumerate(args) if arg == '--skip'] == ['bare-help', 'topic-exit']
        result = subprocess.run(args, input=data, stdout=subprocess.PIPE)
        lines = result.stdout.decode().splitlines()
        if selector == 'extra-operand':
            assert result.returncode == 1 and len(lines) == 1, lines
            assert 'env clean: examples: missing required' in lines[0], lines
        elif selector in ('extra-detail', 'extra-usage'):
            assert result.returncode == 1 and lines and all('one Usage: block' in line for line in lines), lines
        elif selector == 'missing-shorts':
            assert result.returncode == 1 and len(lines) == 2, lines
            for flag in ('--help', '--version'):
                assert any(f"'{flag}' takes no short form" in line for line in lines), lines
        elif selector == 'topic-success':
            assert result.returncode == 1 and len(lines) == 1, lines
            assert 'context: topic-exit:' in lines[0] and 'not exit 1' in lines[0], lines
        elif selector in ('duplicate-chain', 'duplicate-cut'):
            assert result.returncode == 1 and len(lines) == 1, lines
            diagnostic = "Invalid --cut 'beta'" if selector == 'duplicate-cut' else "Repeated restack chain element 'beta'"
            assert 'restack: examples:' in lines[0] and diagnostic in lines[0], lines
        elif selector == 'invalid-literal':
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


def control(wrapper, pipe, mode):
    Path(pipe).with_suffix('.ids').write_text(f'{os.getpid()} {os.getppid()}')
    gate = runpy.run_path(wrapper)
    invocation = gate['invocation']

    # Keep check() and its group detection in the actual step leader. Substitute
    # only the built executables and shorten the checker's own timeout.
    def bounded(parser, command):
        args = invocation(parser, [*command, HERE, 'block', pipe])
        args[2:2] = ['--timeout', '12' if mode == 'interrupt' else '1']
        return args

    gate['check'].__globals__.update(
        invocation=bounded,
        build_cli=lambda cargo: {'winter-workspace': PYTHON, 'validate-example': PYTHON},
    )
    sys.exit(gate['check']('cargo'))


def cancellation(root, interrupt):
    mode = 'interrupt' if interrupt else 'timeout'
    pipe = root / mode
    os.mkfifo(pipe)
    read = os.open(pipe, os.O_RDONLY | os.O_NONBLOCK)
    with os.fdopen(read, 'rb', buffering=0) as seen, tempfile.TemporaryFile() as err, subprocess.Popen(
        ['cargo', 'test', '--offline', '--locked', '-p', 'winter-workspace-dev', '--lib',
         '--', '--ignored', '--exact', 'step::tests::cli_cancellation_driver', '--nocapture'],
        cwd=HERE.parents[1], stderr=err,
        env=dict(os.environ, CLI_CONTROL_PIPE=str(pipe), CLI_CONTROL_MODE=mode),
    ) as child:
        try:
            assert select.select([seen], [], [], 120)[0], 'probe did not start'
            group, scratch = seen.readline().decode().strip().split(' ', 1)
            leader, driver = pipe.with_suffix('.ids').read_text().split()
            if interrupt:
                os.kill(int(driver), signal.SIGINT)
            status = child.wait(timeout=10)
            err.seek(0)
            errors = err.read()
            assert group == leader, 'probe escaped the group'
            assert status == 0, errors
            assert select.select([seen], [], [], 2)[0] and seen.read() == b'', 'probe survived'
            assert not Path(scratch).exists(), 'step scratch survived'
            if not interrupt:
                assert b'CLI probe timed out' in errors, errors
        finally:
            if child.poll() is None:
                child.kill()


def exercise():
    gate = runpy.run_path(str(HERE.with_name('check-cli.py')))
    data = gate['checker']()
    examples(data, gate['build_cli']('cargo'), gate['invocation'])
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        nested = root / 'workspace'
        (nested / '.winter').mkdir(parents=True)
        marker = root / 'started'
        for config in (nested / '.winter/config.toml', nested / '.winterrc'):
            config.touch()
            result = subprocess.run([PYTHON, '-', '--', PYTHON, '-c', 'import sys; open(sys.argv[1], "w").close()', marker], env=dict(os.environ, TMPDIR=str(nested)),
                                    input=data, capture_output=True)
            assert result.returncode == 2 and b'unsafe scratch' in result.stderr and not marker.exists(), result
            config.unlink()
        for interrupt in (True, False):
            cancellation(root, interrupt)
    print('CLI gate controls passed')


if __name__ == '__main__':
    if not __debug__:
        sys.exit('run with Python assertions enabled')
    if len(sys.argv) == 1:
        exercise()
    elif sys.argv[1] == 'proxy':
        proxy(*sys.argv[2:])
    elif sys.argv[1] == 'control':
        control(*sys.argv[2:])
    elif sys.argv[1] == 'block':
        # Even a probe accidentally started in its own session must eventually exit.
        signal.alarm(15)
        with open(sys.argv[2], 'w') as pipe:
            print(os.getpgrp(), Path(os.environ['TMPDIR']).parent, file=pipe, flush=True)
            signal.pause()
