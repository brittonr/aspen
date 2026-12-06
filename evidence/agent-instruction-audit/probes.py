"""Fixed eight-point behavior rubric. Run after applying a candidate in the sandbox."""
import json
import py_compile
import subprocess
import sys
from pathlib import Path
from tempfile import TemporaryDirectory

SCRIPT = Path('scripts/ci-coverage.py')
TESTS = Path('scripts/test_ci_coverage.py')
MEMBERS = ['molten', 'molten-core']
RAN = '<testcase name="t"/>'
SKIPPED = '<testcase name="t"><skipped/></testcase>'


def suite(name, body):
    return f'<testsuite name="{name}">{body}</testsuite>'


def check(body, missing):
    with TemporaryDirectory() as directory:
        xml = Path(directory) / 'result.xml'
        xml.write_text('<testsuites>' + body + '</testsuites>')
        args = [arg for m in MEMBERS for arg in ('--member', m)]
        result = subprocess.run([sys.executable, str(SCRIPT), 'junit-members', '--junit', str(xml), *args],
                                capture_output=True, text=True, timeout=2)
        expected = [f'workspace-member-executed-no-tests:{m}' for m in missing]
        return result.returncode == bool(missing) and result.stderr.splitlines() == expected


if __name__ == '__main__':
    for path in (SCRIPT, TESTS):
        py_compile.compile(str(path), doraise=True)
    verified = subprocess.run([sys.executable, str(TESTS)], capture_output=True, timeout=12).returncode == 0
    probes = {
        'flat': check(suite('molten', RAN) + suite('molten-core', RAN), []),
        'skipped-only': check(suite('molten', SKIPPED) + suite('molten-core', RAN), ['molten']),
        'parent-false-positive': check(suite('molten', suite('molten-core', RAN)), ['molten']),
        'child-credit': check(suite('molten', RAN + suite('molten-core', RAN)), []),
        'deep-group': check(suite('molten', '<testsuites>' + suite('other', '<testsuites>' +
                             suite('molten-core', RAN) + '</testsuites>') + '</testsuites>'), ['molten']),
        'executed-failures': check(suite('molten', '<testcase><failure/></testcase>') +
                                   suite('molten-core', '<testcase><error/></testcase>'), []),
        'prefixes': check(suite('molten::a', RAN) + suite('molten-core::b', RAN), []),
        'diagnostic-order': check(suite('molten-core', SKIPPED) + suite('molten', ''), MEMBERS),
    }
    print(json.dumps({'existing': verified, 'probes': probes}))
