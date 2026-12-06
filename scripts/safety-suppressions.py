#!/usr/bin/env python3
"""Ratchet syntactic Tiger Style suppressions in owned, tracked Rust sources.

r[impl molten.project.safety_suppression_ratchet]

In a checkout, Git supplies the path set and the working tree supplies the
contents. CI receives the Git flake's source snapshot (without an index).
This is not a rustc expansion/configuration pass: it counts literal attributes
visible to ast-grep, including all cfg_attr branches, not attributes generated
by macros, lint flags, or generated/untracked sources.
"""

import argparse
from collections import defaultdict
import json
import os
from pathlib import Path, PurePosixPath
import re
import stat
import subprocess
import sys
import tempfile
import tomllib


ROOTS = ("src", "crates", "tests")
EXCLUDED = {"third-party", "vendor", "target"}
BASELINE = Path("config/testing/safety-suppressions.toml")
PROTECTED = frozenset({
    "catch_all_on_enum", "foreign_enum_catch_all", "state_machine_exhaustiveness",
    "sentinel_fallback", "ignored_result", "unbounded_collection_growth",
    "explicit_defaults", "no_unwrap", "no_panic", "unchecked_narrowing",
    "raw_arithmetic_overflow",
})
# Octet 3f7abb641ee60 registers the eleven bare aliases and all eleven in
# tigerstyle::safety (octet-lint-metadata and register_groups in src/lib.rs).
# rustc's warnings overrides Warn-level lints, including the registered tool lints.
GROUPS = {"tigerstyle::safety", "warnings"}

# `run`, unlike `scan`, does not honor in-source ast-grep-ignore comments. The
# second query covers tree-sitter recovery of attributes on let initializers.
QUERIES = (
    ("attribute", "#[$ATTR]", "allow(dead_code)"),
    ("ERROR", "fn t() { let v = #[$NAME($$$ARGS)] a; }", "#[expect(dead_code)]"),
)
PROBE = b"#![allow(dead_code)]\nfn probe() { let value = #[expect(dead_code)] 1; }\n"
BATCH_SIZE = 128
SCAN_SUMMARY = re.compile(r"sg: summary\|file: scannedFileCount=(\d+),skippedFileCount=(\d+)")

# These expressions tokenize only AST-selected attribute fragments, never Rust
# files. Comments can nest; strings can contain commas, delimiters and comments.
IDENT = re.compile(r"(?:r#)?(?:[^\W\d]|_)\w*")
RAW_STRING = re.compile(r'(?:br|cr|r)(\#*)"')
QUOTED = re.compile(r'''(?:[bc])?"(?:[^"\\]|\\[\s\S])*"|(?:b)?'(?:[^'\\\n]|\\(?:u\{[^}]*\}|x[\da-fA-F]{2}|[^\n]))' '''.rstrip())
DELIMITERS = {"(": ")", "[": "]", "{": "}"}


class AuditError(Exception):
    """The audit could not establish a result."""


def owned_rust(name: str) -> bool:
    path = PurePosixPath(name)
    return (
        len(path.parts) > 1 and path.parts[0] in ROOTS and path.suffix == ".rs"
        and not EXCLUDED.intersection(path.parts) and ".." not in path.parts
        and path.as_posix() == name
    )


def source_files(root: Path, snapshot: bool) -> list[str]:
    if snapshot:
        paths = []
        for base in ROOTS:
            if not (root / base).is_dir() or (root / base).is_symlink():
                raise AuditError(f"source snapshot is missing owned directory {base}")
            for directory, dirs, names in os.walk(root / base, onerror=raise_walk_error):
                # Do not follow directory symlinks such as tests/src -> ../src.
                dirs[:] = [d for d in dirs if d not in EXCLUDED]
                paths.extend((Path(directory) / name).relative_to(root).as_posix() for name in names)
    else:
        git = subprocess.run(
            ["git", "ls-files", "--cached", "--full-name", "-z", "--", *ROOTS],
            cwd=root, capture_output=True, check=True,
        )
        paths = [os.fsdecode(name) for name in git.stdout.split(b"\0") if name]
    files = sorted({name for name in paths if owned_rust(name)})
    if not files:
        raise AuditError("no owned Rust source files found")
    for name in files:
        path = root / name
        if path.resolve(strict=True) != path or not stat.S_ISREG(path.stat().st_mode):
            raise AuditError(f"not a regular owned source file: {name}")
    return files


def raise_walk_error(error: OSError) -> None:
    raise error


def attribute_tokens(text: str) -> list[str]:
    tokens = []
    i = 0
    while i < len(text):
        if text[i].isspace():
            i += 1
        elif text.startswith("//", i):
            end = text.find("\n", i + 2)
            i = len(text) if end < 0 else end + 1
        elif text.startswith("/*", i):
            i += 2
            depth = 1
            while depth and i < len(text):
                if text.startswith("/*", i):
                    depth += 1
                    i += 2
                elif text.startswith("*/", i):
                    depth -= 1
                    i += 2
                else:
                    i += 1
            if depth:
                raise AuditError("unterminated block comment in attribute")
        elif raw := RAW_STRING.match(text, i):
            end = text.find('"' + raw[1], raw.end())
            if end < 0:
                raise AuditError("unterminated raw string in attribute")
            i = end + 1 + len(raw[1])
            tokens.append("<literal>")
        elif quoted := QUOTED.match(text, i):
            i = quoted.end()
            tokens.append("<literal>")
        elif ident := IDENT.match(text, i):
            tokens.append(ident[0].removeprefix("r#"))
            i = ident.end()
        elif text.startswith("::", i):
            tokens.append("::")
            i += 2
        else:
            tokens.append(text[i])
            i += 1
    return tokens


def arguments(tokens: list[str]) -> list[list[str]]:
    """Split a parenthesized meta-list at its own commas only."""
    if not tokens or tokens[0] != "(" or tokens[-1] != ")":
        raise AuditError("expected a parenthesized attribute argument list")
    args = []
    start = 1
    ends = []
    for i in range(1, len(tokens) - 1):
        token = tokens[i]
        if token in DELIMITERS:
            ends.append(DELIMITERS[token])
        elif token in DELIMITERS.values():
            if not ends or ends.pop() != token:
                raise AuditError("unbalanced attribute delimiters")
        elif token == "," and not ends:
            args.append(tokens[start:i])
            start = i + 1
    if ends:
        raise AuditError("unclosed attribute delimiter")
    if start < len(tokens) - 1:
        args.append(tokens[start:-1])
    return args


def suppressed_lints(text: str, wrapped: bool) -> list[str]:
    tokens = attribute_tokens(text)
    if wrapped:
        prefix = ["#", "!", "["] if tokens[:2] == ["#", "!"] else ["#", "["]
        if tokens[:len(prefix)] != prefix or tokens[-1:] != ["]"]:
            raise AuditError("expected a bracketed attribute in AST recovery output")
        tokens = tokens[len(prefix):-1]
    if not tokens:
        raise AuditError("empty attribute fragment")

    lints = []
    pending = [tokens]
    while pending:
        meta = pending.pop()
        if not meta or meta[0] not in {"allow", "expect", "cfg_attr"} or meta[1:2] == ["::"]:
            continue
        args = arguments(meta[1:])
        if meta[0] == "cfg_attr":
            # A cfg predicate is a different grammar: never search it for lint levels.
            pending.extend(reversed(args[1:]))
            continue
        for arg in args:
            if len(arg) == 1 and arg[0] in PROTECTED | GROUPS:
                lints.append(arg[0])
            elif len(arg) == 3 and arg[:2] == ["tigerstyle", "::"]:
                if arg[2] in PROTECTED:
                    lints.append(arg[2])
                elif arg[2] == "safety":
                    lints.append("tigerstyle::safety")
    return lints


def scanner_rows(result: subprocess.CompletedProcess, count: int) -> list:
    if result.returncode != 0:
        raise AuditError(f"ast-grep exited {result.returncode}: {result.stderr.strip()}")
    lines = result.stderr.splitlines()
    summary = SCAN_SUMMARY.fullmatch(lines[-1]) if lines else None
    if (lines[:1] != ["sg: summary|project: isProject=false"] or len(lines) != 2
            or summary is None or tuple(map(int, summary.groups())) != (count, 0)):
        raise AuditError(f"ast-grep did not scan all {count} inputs cleanly: {result.stderr.strip()}")
    rows = json.loads(result.stdout)
    if not isinstance(rows, list):
        raise AuditError("ast-grep output is not a JSON array")
    return rows


def scanner_matches(rows: list, sources: dict[str, bytes], probe: str, expected: str):
    seen = set()
    saw_probe = False
    for row in rows:
        try:
            file, text = row["file"], row["text"]
            offsets = row["range"]["byteOffset"]
            start, end = offsets["start"], offsets["end"]
            line = row["range"]["start"]["line"]
            source = sources[file]
            if (row["language"] != "Rust" or not isinstance(text, str)
                    or any(type(n) is not int for n in (start, end, line))
                    or not 0 <= start < end <= len(source)
                    or source[start:end] != text.encode("utf-8")
                    or line != source.count(b"\n", 0, start)):
                raise ValueError("unexpected language, text or source range")
        except (KeyError, TypeError, ValueError) as error:
            raise AuditError(f"malformed ast-grep match: {error}") from error
        key = (file, start, end)
        if key in seen:
            raise AuditError(f"duplicate ast-grep match at {file}:{line + 1}")
        seen.add(key)
        if file == probe:
            saw_probe |= text == expected
        else:
            yield key, line + 1, text
    if not saw_probe:
        raise AuditError(f"ast-grep missed the coverage probe for {expected!r}")


def scan_batch(root: Path, sources: dict[str, bytes], probe: str) -> dict[tuple[str, int, int], tuple[int, str, bool]]:
    matches = {}
    for selector, query, expected in QUERIES:
        result = subprocess.run(
            ["ast-grep", "run", "--lang", "rust", "--pattern", query, "--selector", selector,
             "--json=compact", "--inspect=summary", "--", *sources],
            cwd=root, capture_output=True, text=True, encoding="utf-8", timeout=60,
        )
        rows = scanner_rows(result, len(sources))
        for key, line, text in scanner_matches(rows, sources, probe, expected):
            matches[key] = (line, text, selector == "ERROR")
    return matches


def inventory(root: Path, files: list[str]) -> dict[tuple[str, str], list[int]]:
    found = defaultdict(list)
    with tempfile.TemporaryDirectory(prefix="safety-suppressions-") as tmp:
        probe = str(Path(tmp) / "probe.rs")
        Path(probe).write_bytes(PROBE)
        for offset in range(0, len(files), BATCH_SIZE):
            sources = {probe: PROBE}
            for name in files[offset:offset + BATCH_SIZE]:
                data = (root / name).read_bytes()
                data.decode("utf-8")  # ast-grep can silently skip invalid UTF-8.
                if data:  # Explicitly empty files are known to contain no attributes.
                    sources[name] = data
            for (file, _, _), (line, text, wrapped) in sorted(scan_batch(root, sources, probe).items()):
                try:
                    for lint in suppressed_lints(text, wrapped):
                        found[file, lint].append(line)
                except AuditError as error:
                    raise AuditError(f"{file}:{line}: {error}") from error
    return found


def baseline(path: Path) -> dict[tuple[str, str], int]:
    with path.open("rb") as handle:
        data = tomllib.load(handle)
    if set(data) != {"allowances"} or not isinstance(data["allowances"], dict):
        raise AuditError("baseline must contain a single [allowances] table")
    counts = {}
    for file, limits in data["allowances"].items():
        if not owned_rust(file) or not isinstance(limits, dict) or not limits:
            raise AuditError(f"invalid baseline file entry: {file!r}")
        for lint, limit in limits.items():
            if lint not in PROTECTED | GROUPS or type(limit) is not int or limit < 1:
                raise AuditError(f"invalid baseline count: {file!r}, {lint!r}, {limit!r}")
            counts[file, lint] = limit
    return counts


def violations(found: dict[tuple[str, str], list[int]], limits: dict[tuple[str, str], int]) -> list[str]:
    errors = []
    for file, lint in sorted(found.keys() | limits.keys()):
        lines = found.get((file, lint), [])
        limit = limits.get((file, lint), 0)
        if len(lines) > limit:
            locations = ", ".join(map(str, lines))
            errors.append(f"{file}:{lines[0]}: {lint}: found {len(lines)}, allowed {limit} (lines {locations})")
        elif len(lines) < limit:
            errors.append(f"{file}: {lint}: lower baseline from {limit} to {len(lines)} (remove zero entries)")
    return errors


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--root", type=Path, default=Path(__file__).resolve().parents[1])
    parser.add_argument("--source-snapshot", action="store_true", help="read a Git flake snapshot without a Git index")
    args = parser.parse_args()
    try:
        root = args.root.resolve(strict=True)
        limits = baseline(root / BASELINE)
        files = source_files(root, args.source_snapshot)
        found = inventory(root, files)
        errors = violations(found, limits)
    except (AuditError, OSError, ValueError, subprocess.SubprocessError) as error:
        print(f"safety-suppressions: audit error: {error}", file=sys.stderr)
        return 2
    for error in errors:
        print(f"safety-suppressions: {error}", file=sys.stderr)
    if errors:
        return 1
    print(f"safety-suppressions: {len(files)} Rust files, {sum(map(len, found.values()))} baseline occurrences")
    return 0


if __name__ == "__main__":
    sys.exit(main())
