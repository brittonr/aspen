"""Inventory accepted Cairn claims by explicit source and test owners at the pinned base."""
import csv
import re
import subprocess
import sys
from collections import defaultdict

BASE = 'c0478e0ad989ce31ac0df0c906831d408da9b0e4'
MARKER = re.compile(rb'r\[(?:(impl|verify) )?(molten\.[a-zA-Z0-9_.-]+)\]')
SOURCE = ('src/', 'crates/', 'scripts/', 'tests/', 'tools/', 'checks/', 'config/', 'nix/', 'verification/')
SUFFIXES = ('.rs', '.py', '.nix', '.ncl', '.mjs', '.sh', '.tla')


def path_groups():
    listing = subprocess.check_output(['git', 'ls-tree', '-rz', '--name-only', BASE])
    for name in listing.decode().split('\0'):
        if name.startswith('.cairn/specs/') and name.endswith('/spec.md'):
            yield name, 'spec'
        elif name == 'flake.nix' or name.startswith(SOURCE) and name.endswith(SUFFIXES):
            yield name, 'source'


def main(output):
    claims = []
    owners = defaultdict(lambda: defaultdict(set))
    entries = list(path_groups())
    request = ''.join(f'{BASE}:{name}\n' for name, _ in entries).encode()
    data = subprocess.check_output(['git', 'cat-file', '--batch'], input=request)
    cursor = 0
    for name, kind in entries:
        end = data.index(b'\n', cursor)
        oid, item, count = data[cursor:end].split()
        if item != b'blob':
            raise ValueError(f'expected blob: {name}')
        cursor = end + 1
        end = cursor + int(count)
        for number, line in enumerate(data[cursor:end].splitlines(), 1):
            for mark in MARKER.finditer(line):
                role, identity = mark.groups()
                identity = identity.decode()
                if kind == 'spec' and role is None:
                    claims.append((name, number, identity))
                elif kind == 'source' and role is not None:
                    owners[identity][role].add(name)
        cursor = end + 1
    assert cursor == len(data)
    writer = csv.writer(output, delimiter='\t', lineterminator='\n')
    writer.writerow(('specification', 'line', 'claim', 'provisional_disposition', 'impl_paths', 'verify_paths'))
    for name, number, claim in sorted(claims):
        impl, verify = (sorted(owners[claim][role]) for role in (b'impl', b'verify'))
        grade = 'mechanical-candidate-with-trace' if impl and verify else 'review-required'
        writer.writerow((name, number, claim, grade, ';'.join(impl), ';'.join(verify)))


if __name__ == '__main__':
    main(sys.stdout)
