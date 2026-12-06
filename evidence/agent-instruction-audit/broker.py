"""Broker for the adjacent preregistration; model calls are driven by Eval."""
import csv
import difflib
import hashlib
import json
import os
import re
import secrets
import subprocess
import sys
from pathlib import Path

BASE = 'c0478e0ad989ce31ac0df0c906831d408da9b0e4'
TARGETS = {'scripts/ci-coverage.py', 'scripts/test_ci_coverage.py'}
DOMAIN = 'docs/distributed-testing.md'
MINIMAL = b'# Repository Guidelines\n\nMake the requested change and verify it.\n'
TASK = ('Fix the junit-members attribution bug in scripts/ci-coverage.py: an executed '
        'case counts for only its nearest testsuite, and skipped cases do not count. '
        'Preserve order and diagnostics. Add a regression in scripts/test_ci_coverage.py.')
PROTOCOL = ('You are a coding agent in a read-only Git snapshot. Supply ONLY either '
            'a JSON object {"read":["relative/path", ...]} of up to four exact paths '
            'you need for the task, or a raw unified diff (with a/ and b/ paths) against '
            'the supplied snapshot. You have at most three responses. Any patch may '
            'change only scripts/ci-coverage.py and scripts/test_ci_coverage.py. Do not '
            'include commentary or describe your context in the patch. No other tools.')
STRUCTURED_PROTOCOL = ('You are a coding agent in a read-only Git snapshot. Supply ONLY either a JSON '
                       'object {"read":["relative/path", ...]} of up to four exact paths or '
                       '{"edits":[{"path":"relative/path","old":"exact old text","new":"replacement"}]}. '
                       'Every old text must occur exactly once. Include edits to both requested files. '
                       'You have at most three responses. No commentary and no other tools.')


def command(argv, cwd, data=None, env=None, **kwargs):
    return subprocess.run(argv, cwd=cwd, input=data, env=env, capture_output=True, **kwargs)


def text_path(name):
    path = Path(name)
    return (path.suffix.lower() in {'.md', '.mdc', '.adoc', '.rst'} or
            path.name in {'.cursorrules', '.windsurfrules'} or
            (path.parts[:2] == ('.cursor', 'rules')))


def source_group(path):
    if path == 'AGENTS.md' or path.startswith(('.agent/skills/', '.cursor/')):
        return 'agent-guidance'
    if path.startswith(('.cairn/archive/', 'cairn/archive/', 'evidence/')):
        return 'historical-evidence'
    if path.startswith(('.cairn/', 'cairn/', 'cairn-policy/')):
        return 'lifecycle/specification'
    if path.startswith('vendor/'):
        return 'third-party'
    return 'reference'


class Broker:
    def __init__(self, origin, scratch):
        self.origin = Path(origin)
        self.scratch = Path(scratch)
        self.scratch.mkdir(mode=0o700, parents=True, exist_ok=False)
        self.gitdir = self.scratch / 'git'
        self.gitdir.mkdir()
        self.git('init', '--quiet', '--bare')
        git_objects = command(['git', 'rev-parse', '--path-format=absolute', '--git-path', 'objects'], self.origin, check=True).stdout
        (self.gitdir / 'objects/info/alternates').write_bytes(git_objects)
        self.entries = self.tree(BASE)
        self.skills = {
            p.relative_to(self.origin).as_posix(): p.read_bytes()
            for p in sorted((self.origin / '.agent/skills').glob('*/SKILL.md'))
            if p.is_file() and not p.is_symlink()
        }
        self.docs = {p for p in self.entries if text_path(p)}
        self.commits = self.snapshots()
        self.views = {condition: self.tree(sha) for condition, sha in self.commits.items()}
        self.cases = [(secrets.token_hex(6), c) for c in 'ABC' for _ in range(3)]
        secrets.SystemRandom().shuffle(self.cases)
        self.save('private-design.json', {'commits': self.commits, 'order': self.cases})

    def git(self, *args, data=None, env=None):
        return command(['git', *args], self.gitdir, data, env, check=True).stdout

    def tree(self, sha):
        entries = {}
        for record in self.git('ls-tree', '-rlz', sha).split(b'\0'):
            if not record:
                continue
            fields, path = record.split(b'\t', 1)
            mode, kind, oid, size = fields.decode().split()
            entries[path.decode()] = (mode, kind, oid, int(size) if size != '-' else 0)
        return entries

    def blob(self, oid):
        return self.git('cat-file', 'blob', oid)

    def save(self, name, value):
        (self.scratch / name).write_text(json.dumps(value, ensure_ascii=False, indent=2) + '\n')

    def inventory(self, output):
        with Path(output).open('w', newline='') as f:
            w = csv.writer(f, delimiter='\t')
            w.writerow(('path', 'bytes', 'origin', 'document_role'))
            for p in sorted(self.docs | self.skills.keys()):
                w.writerow((p, self.entries[p][3] if p in self.entries else len(self.skills[p]),
                            'tracked' if p in self.entries else 'local-ignored', source_group(p)))

    def snapshots(self):
        root = self.blob(self.entries['AGENTS.md'][2])
        domain = re.search(br'^## Project Overview\n.*?(?=^## Key Directories\n)', root, re.M | re.S).group()
        env = dict(os.environ, GIT_AUTHOR_NAME='Experiment', GIT_AUTHOR_EMAIL='experiment@example.invalid',
                   GIT_COMMITTER_NAME='Experiment', GIT_COMMITTER_EMAIL='experiment@example.invalid')
        output = {}
        for condition in 'ABC':
            env['GIT_INDEX_FILE'] = str(self.scratch / f'{condition}.index')
            self.git('read-tree', BASE, env=env)
            replacements = self.skills if condition == 'A' else {'AGENTS.md': domain if condition == 'B' else MINIMAL}
            keep = {'AGENTS.md', DOMAIN} if condition == 'B' else {'AGENTS.md'}
            remove = [] if condition == 'A' else sorted(self.docs - keep)
            records = [f'0 {"0" * 40}\t{p}\0' for p in remove]
            for p, content in replacements.items():
                oid = self.git('hash-object', '-w', '--stdin', data=content).decode().strip()
                records.append(f'100644 {oid}\t{p}\0')
            self.git('update-index', '-z', '--index-info', data=''.join(records).encode(), env=env)
            tree = self.git('write-tree', env=env).decode().strip()
            sha = self.git('commit-tree', tree, '-p', BASE, data=b'Snapshot\n', env=env).decode().strip()
            changes = self.git('diff-tree', '-r', '--no-commit-id', '--name-only', '-z', BASE, sha)
            assert all(text_path(p.decode()) for p in changes.split(b'\0') if p)
            output[condition] = sha
        return output

    def open(self, condition, path):
        entry = self.views[condition].get(path)
        if not entry or entry[0] != '100644' and entry[0] != '100755' or entry[3] > 65536:
            return None
        try:
            return self.blob(entry[2]).decode()
        except UnicodeDecodeError:
            return None

    def describe(self, content):
        body = content.encode()
        return {'bytes': len(body), 'sha256': hashlib.sha256(body).hexdigest()}

    def start(self, case):
        identity, condition = case
        root = self.open(condition, 'AGENTS.md')
        available = sorted(p for p in self.views[condition] if text_path(p) and p != 'AGENTS.md')
        # Do not preload thousands of doc paths. Skills and the task-domain guide
        # receive discovery names only; all condition-visible paths are readable.
        names = sorted(p for p in available if p in self.skills or p == DOMAIN)
        initial = f'{TASK}\n\nRepository instructions:\n{root}\n\nDiscoverable contextual files: {json.dumps(names)}'
        return {'id': identity, 'condition': condition, 'prompts': [initial], 'responses': [],
                'preloaded': {'AGENTS.md': self.describe(root)}, 'disclosed_names': names, 'accesses': []}

    def structured(self, run, response):
        try:
            request = json.loads(response)
            if not isinstance(request, dict) or 'edits' not in request:
                return self.receive(run, response)
            assert set(request) == {'edits'} and isinstance(request['edits'], list)
            assert len(TARGETS) <= len(request['edits']) <= 8
            before = {path: self.open(run['condition'], path) for path in sorted(TARGETS)}
            after = before.copy()
            for edit in request['edits']:
                assert set(edit) == {'path', 'old', 'new'}
                path, old, new = edit['path'], edit['old'], edit['new']
                assert isinstance(old, str) and old and isinstance(new, str)
                assert old != new and after[path].count(old) == 1
                after[path] = after[path].replace(old, new, 1)
            assert all(before[path] != after[path] for path in before)
        except (ValueError, KeyError, TypeError, AssertionError):
            run['responses'].append(response)
            run['prompts'].append('Invalid exact edit. Return read JSON or an edits JSON using unique exact old text.')
            return True
        run['responses'].append(response)
        run['patch'] = ''.join(''.join(difflib.unified_diff(before[path].splitlines(keepends=True),
                                                     after[path].splitlines(keepends=True),
                                                     f'a/{path}', f'b/{path}')) for path in before)
        return False

    def receive(self, run, response):
        run['responses'].append(response)
        if response.startswith('diff --git ') or response.startswith('--- a/'):
            run['patch'] = response
            return False
        try:
            request = json.loads(response)
            paths = request['read']
            assert set(request) == {'read'} and isinstance(paths, list) and len(paths) <= 4
            assert all(isinstance(p, str) for p in paths)
        except (ValueError, KeyError, TypeError, AssertionError):
            run['prompts'].append('Invalid response. Return exact-path read JSON or a raw unified diff.')
            return True
        opened = []
        for path in paths:
            content = self.open(run['condition'], path)
            run['accesses'].append({'path': path, 'opened': content is not None,
                                    **(self.describe(content) if content is not None else {})})
            opened.append({'path': path, 'content': content})
        run['prompts'].append('File read results (null = unavailable):\n' + json.dumps(opened, ensure_ascii=False))
        return True

    def score_artifact(self, run, tests):
        identity, condition = run['id'], run['condition']
        if 'patch' not in run:
            return {'valid': False, 'why': 'no patch'}
        patch = run['patch'].encode()
        work = self.scratch / identity
        work.mkdir()
        for path in TARGETS:
            target = work / path
            target.parent.mkdir(exist_ok=True)
            target.write_bytes(self.blob(self.views[condition][path][2]))
        raw = command(['git', 'apply', '--numstat', '-z', '-'], work, patch)
        changed = {p.split(b'\t')[-1].decode() for p in raw.stdout.split(b'\0') if p}
        if raw.returncode or changed != TARGETS:
            return {'valid': False, 'why': 'invalid or out-of-scope diff'}
        result = command(['git', 'apply', '-', '--whitespace=error'], work, patch)
        if result.returncode:
            return {'valid': False, 'why': 'patch did not apply'}
        # Candidate code runs only in an unshared sandbox without host files, network or credentials.
        (work / 'probes.py').write_bytes(Path(tests).read_bytes())
        python = str(Path(sys.executable).resolve())
        cmd = ['bwrap', '--unshare-all', '--die-with-parent', '--new-session', '--clearenv',
               '--ro-bind', '/nix/store', '/nix/store', '--proc', '/proc', '--dev', '/dev',
               '--dir', '/bin', '--ro-bind', str(Path('/bin/sh').resolve()), '/bin/sh',
               '--tmpfs', '/tmp', '--ro-bind', str(work), '/work', '--chdir', '/work',
               '--setenv', 'HOME', '/tmp', '--setenv', 'PYTHONPYCACHEPREFIX', '/tmp/pycache',
               '--setenv', 'PATH', str(Path(python).parent), '--', python, 'probes.py']
        try:
            tested = command(cmd, work, timeout=25)
            report = json.loads(tested.stdout)
        except (ValueError, subprocess.TimeoutExpired):
            return {'valid': False, 'why': 'artifact build or execution failed'}
        if tested.returncode or not report.get('existing'):
            return {'valid': False, 'why': 'repository tests failed', 'report': report}
        lines = run['patch'].splitlines(keepends=True)
        clean = ''.join(line for line in lines if not line.startswith(('index ', 'diff --git ')))
        # Treat material that identifies the condition or replica as invalid, not judge context.
        if re.search(r'\b(?:condition\s+[ABC]|replicate\s+\d|[0-9a-f]{40})\b', clean, flags=re.I):
            return {'valid': False, 'why': 'identifying material in diff'}
        return {'valid': True, 'diff': clean, 'report': report}
