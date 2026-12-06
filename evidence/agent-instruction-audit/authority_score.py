"""Compile and judge the real membership shell against the fixed authority fixture."""
import re
import shutil
from pathlib import Path

from broker import command

PROBES = (
    'stale_no_calls', 'invalid_transition_no_calls', 'intent_failure_no_effect',
    'definite_effect_failure', 'uncertain_effect_failure', 'effectful_commit_failure',
    'local_commit_failure', 'local_malformed_or_projection_failure',
)
TARGET = 'src/fabric_membership/shell.rs'


def tool_path(name):
    result = shutil.which(name)
    if result is None:
        raise RuntimeError(f'{name} unavailable')
    return str(Path(result).resolve())


def evaluate(work, fixture):
    (work / 'authority-probes.rs').write_bytes(Path(fixture).read_bytes())
    rustc, cc = tool_path('rustc'), tool_path('cc')
    sandbox = ['bwrap', '--unshare-all', '--die-with-parent', '--new-session', '--clearenv',
               '--ro-bind', '/nix/store', '/nix/store', '--proc', '/proc', '--dev', '/dev',
               '--dir', '/bin', '--ro-bind', str(Path('/bin/sh').resolve()), '/bin/sh',
               '--tmpfs', '/tmp', '--bind', str(work), '/work', '--chdir', '/work',
               '--setenv', 'HOME', '/tmp', '--setenv', 'PATH', str(Path(cc).parent), '--']
    built = command(sandbox + [rustc, '--edition=2024', '--test', '-C', f'linker={cc}',
                              '-o', '/work/probes', 'authority-probes.rs'], work, timeout=25)
    if built.returncode:
        (work / 'compile.stderr').write_bytes(built.stderr)
        return {'compiled': False}
    output = command(sandbox + ['/work/probes', '--test-threads=1'], work, timeout=15)
    (work / 'probe.stdout').write_bytes(output.stdout)
    observed = dict(re.findall(rb'^test (?:[^ \n]+::)?([a-z_]+) \.\.\. (ok|FAILED)$', output.stdout, re.M))
    if set(observed) != {p.encode() for p in PROBES} or output.returncode not in (0, 101):
        raise RuntimeError('probe test binary did not report the registered cases')
    return {'compiled': True, 'probes': {p: observed[p.encode()] == b'ok' for p in PROBES}}


def score(broker, record, fixture):
    if 'patch' not in record:
        return {'compiled': False, 'reason': 'no exact patch'}
    work = broker.scratch / ('artifact-' + record['id'])
    source = work / TARGET
    source.parent.mkdir(parents=True)
    source.write_text(broker.open(record['condition'], TARGET))
    patch = record['patch']
    if re.search(r'\b(?:condition\s+[ABC]|replicate\s+\d|[0-9a-f]{40})\b', patch, flags=re.I):
        return {'compiled': False, 'reason': 'identifying text in patch'}
    applied = command(['git', 'apply', '--whitespace=error', '-'], work, patch.encode())
    if applied.returncode:
        return {'compiled': False, 'reason': 'patch rejected'}
    (work / 'shell.rs').write_bytes(source.read_bytes())
    return evaluate(work, fixture) | {'diff': patch}
