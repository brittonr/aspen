#!/usr/bin/env python3
"""Fail-closed CI coverage audits for the Aspen workspace.

Subcommands (each exits 1 with one diagnostic per line on stderr when it denies):

  nextest-scope          The `ci` and `deterministic` nextest filters select every workspace member.
  release-overflow       Every workspace member explicitly enables release overflow checks.
  junit-members          A nextest JUnit report executed (ran, not skipped) at least one test of every
                         listed member.
  ignored-tests          Every `#[ignore]` test is listed in the reviewed inventory with a closed
                         prerequisite category. A same-host test names a rail whose own definition selects
                         it: a Nix rail's flake binding (and the files it imports) holds the selector and
                         verifies its run with `ignored-rail-evidence`; a workflow rail passes the selector to
                         an `--ignored` cargo test command.
  ignored-rail-evidence  A Nix rail's libtest output shows that every inventory test assigned to the rail
                         ran and passed.
  feature-tests          From a union-feature `cargo test --no-run` build, run every test that exists only
                         under the features (per target, against the default-feature test binaries) and
                         require each feature-gated target to execute tests, unless the reviewed
                         classification records why it cannot.
  hegel-coverage         `crates/molten-core` declares at least one `#[hegel::test]` property and, with
                         `--junit`, every declared property executed and passed.
  octet-clean            A workspace Octet run reports no finding in any crate. It must select every listed
                         member with `-p`, its cargo process must succeed, and its index must list every counted
                         finding. Every workspace member must also be in `[workspace.metadata.octet]
                         default_scope`, which plain `cargo octet check`, the strict source gate and the
                         startup binding read.
  forbidden-suppressions Workspace Rust sources contain no `#[allow(...)]`/`#![allow(...)]`/
                         `#[expect(...)]`/`#![expect(...)]` attribute suppressing a bug-class lint locked at
                         zero across the workspace.
  forbid-unsafe          Every workspace member under `crates/*/src/lib.rs` declares
                         `#![forbid(unsafe_code)]`, except crates in the reviewed exemption set.

r[impl molten.testing.ci_workspace_member_coverage]
r[impl molten.testing.feature_and_ignore_ci_accounting]
r[impl molten.testing.molten_core_hegel_properties]
r[impl molten.evidence_gates.ci_octet_and_cairn_hermetic]
"""
import argparse
import json
import os
import re
import subprocess
import sys
import tomllib
import xml.etree.ElementTree as ElementTree
from pathlib import Path

sys.dont_write_bytecode = True

AGGREGATE_PROFILES = ("ci", "deterministic")
RUST_SOURCE_ROOTS = ("src", "tests", "crates")
IGNORE_ATTRIBUTE = re.compile(r"#\[ignore(?P<rest>[^\]]*)\]")
IGNORE_REASON = re.compile(r'^\s*=\s*"(?P<reason>[^"]+)"\s*$')
FUNCTION = re.compile(r"\bfn\s+(?P<name>[A-Za-z_][A-Za-z0-9_]*)")
HEGEL_ATTRIBUTE = re.compile(r"#\[hegel::test\b")
HEGEL_SOURCE_ROOT = "crates/molten-core"
HEGEL_PACKAGE = "molten-core"
# Category -> dispositions a reviewer may record for it. Same-host categories must run on a rail.
CATEGORY_DISPOSITIONS = {
    "swtpm-disposable": {"rail"},
    "pinned-host-tools": {"rail"},
    "nix-built-cohort": {"rail"},
    "local-s3-endpoint": {"rail"},
    "signed-source-trust": {"environment-blocked"},
    "nvme-device": {"environment-blocked"},
    "ebpf-replay-capture": {"environment-blocked"},
    "owner-approved-evidence": {"environment-blocked"},
    "external-artifact-cohort": {"environment-blocked"},
    "two-host-lan": {"environment-blocked"},
    "routed-host-address": {"environment-blocked"},
    "diagnostic-only": {"reviewed-exclusion"},
    "role-entrypoint": {"reviewed-exclusion"},
}
RAIL_KINDS = ("nix:", "workflow:")
NIX_IMPORTED_FILE = re.compile(r"(?<![\w.])\./(?P<path>[\w./-]+\.nix)\b")
NIX_IDENTIFIER = re.compile(r"^[A-Za-z_][A-Za-z0-9_'-]*$")
WORKFLOW_TEST_COMMAND = re.compile(r"\bcargo\s+(?:test|nextest\s+run)\b")
LIBTEST_CASE = re.compile(r"^test (?P<name>\S+) \.\.\. ?(?P<rest>.*)$")
LIBTEST_RESULT = re.compile(
    r"^test result: (?P<status>ok|FAILED)\. (?P<passed>\d+) passed; (?P<failed>\d+) failed; (?P<ignored>\d+) ignored",
    re.MULTILINE,
)
# A crate-level `#![cfg(...)]` that requires a Cargo feature makes the whole test target feature-gated.
FEATURE_CRATE_CFG = re.compile(r"^\s*#!\[cfg\((?!not\()(?P<predicate>[^\]]*\bfeature\s*=[^\]]*)\)\]", re.MULTILINE)
FEATURE_DISPOSITIONS = ("ignored-inventory", "environment-blocked")
OCTET_INDEX_LINE = re.compile(
    r"^\s*F\d+\s+(?P<lint>[a-z_]+)\s+(?P<crate>[A-Za-z0-9_-]+)\s+(?P<file>\S+?):(?P<line>\d+)\s*$"
)
# Tier 1/2/3 bug-class lints locked at zero suppressions across workspace Rust sources.
# Keep sorted; append newly burned-down lints once they reach zero across the workspace.
FORBIDDEN_SUPPRESSIONS: tuple[str, ...] = (
    "ambient_env",
    "ambient_random",
    "ambiguous_params",
    "bool_naming",
    "catch_all_on_enum",
    "concrete_construction_in_core",
    "explicit_defaults",
    "foreign_enum_catch_all",
    "function_length",
    "ignored_result",
    "large_enum_variant",
    "no_panic",
    "no_unwrap",
    "numeric_units",
    "owned_cow",
    "platform_dependent_cast",
    "raw_arithmetic_overflow",
    "renamed_imports",
    "sentinel_fallback",
    "state_machine_exhaustiveness",
    "too_many_arguments",
    "too_many_parameters",
    "unbounded_collection_growth",
    "unchecked_narrowing",
    "usize_in_public_api",
)
SUPPRESSION_LINT_PREFIXES = ("tigerstyle", "octet", "clippy")
# Reviewed crates exempt from crate-level `#![forbid(unsafe_code)]` because they host narrow FFI
# boundaries while enforcing per-module `#[forbid(unsafe_code)]` on all non-FFI modules.
UNSAFE_FORBID_EXEMPT_CRATES: frozenset[str] = frozenset({"molten-spacewasm"})
RUST_TOKEN = re.compile(
    r"(?P<ws>[ \t\r\n]+)"
    r"|(?P<line_comment>//[^\n]*)"
    r"|(?P<block_comment>/\*)"
    r'|(?P<raw_str>(?:b|c)?r(?P<hashes>#*)")'
    r'|(?P<str_start>(?:b|c)?")'
    r"|(?P<char>b?'(?:\\(?:x[0-9a-fA-F]{2}|u\{[0-9a-fA-F_]+\}|.)|[^'\\])')"
    r"|(?P<lifetime>'[A-Za-z_][A-Za-z0-9_]*)"
    r"|(?P<raw_ident>r#[A-Za-z_][A-Za-z0-9_]*)"
    r"|(?P<ident>[A-Za-z_][A-Za-z0-9_]*)"
    r"|(?P<coloncolon>::)"
    r"|(?P<punct>[#!\[\](){},=]|.)",
    re.DOTALL,
)


def fail(diagnostics: list[str]) -> int:
    for diagnostic in diagnostics:
        print(diagnostic, file=sys.stderr)
    return 1 if diagnostics else 0


def workspace_members(root: Path) -> list[str]:
    """Package names of `[workspace] members`, expanding globs such as `crates/molten-*` the way Cargo does."""
    manifest = tomllib.loads((root / "Cargo.toml").read_text())
    names = []
    for member in manifest["workspace"]["members"]:
        directories = sorted(root.glob(member)) if any(mark in member for mark in "*?[") else [root / member]
        for directory in directories:
            member_manifest = tomllib.loads((directory / "Cargo.toml").read_text())
            names.append(member_manifest["package"]["name"])
    return sorted(names)


# r[impl molten.project.explicit_cargo_release_overflow]
def release_overflow(root: Path) -> list[str]:
    manifest = tomllib.loads((root / "Cargo.toml").read_text())
    packages = manifest.get("profile", {}).get("release", {}).get("package", {})
    return [
        f"release-overflow-not-enabled:{member}"
        for member in workspace_members(root)
        if packages.get(member, {}).get("overflow-checks") is not True
    ]


# Nextest filterset subset the aggregate profiles may use. A member is selected when the expression can
# be true for some of its tests: `test(...)` narrows tests inside a package, so it evaluates to unknown
# (None) under Kleene logic, while `all()`, `none()` and exact `package(...)` decide package membership.
FILTER_TOKEN = re.compile(
    r"\s*(?:(?P<call>[a-z_]+)\((?P<arg>/(?:\\.|[^/\\])*/|[^()]*)\)|(?P<op>[()|&!+-])|(?P<word>[a-z]+))"
)
FILTER_OPERATORS = {"or": "|", "+": "|", "and": "&", "not": "!"}
PACKAGE_NAME = re.compile(r"^=?(?P<name>[A-Za-z0-9_-]+)$")


def filter_tokens(expression: str) -> list[tuple[str, str]] | None:
    tokens, index = [], 0
    while expression[index:].strip():
        match = FILTER_TOKEN.match(expression, index)
        if match is None:
            return None
        index = match.end()
        if match["call"]:
            tokens.append((match["call"], match["arg"].strip()))
        else:
            operator = match["op"] or match["word"]
            tokens.append(("op", FILTER_OPERATORS.get(operator, operator)))
    return tokens


class FilterSelection:
    """Recursive-descent Kleene evaluation of one filter for one package; raises ValueError when unsupported."""

    def __init__(self, tokens: list[tuple[str, str]], package: str):
        self.tokens, self.position, self.package = tokens, 0, package

    def peek(self) -> tuple[str, str] | None:
        return self.tokens[self.position] if self.position < len(self.tokens) else None

    def take(self) -> tuple[str, str]:
        token = self.peek()
        if token is None:
            raise ValueError("unexpected end of filter")
        self.position += 1
        return token

    def evaluate(self) -> bool | None:
        value = self.union()
        if self.peek() is not None:
            raise ValueError("trailing filter tokens")
        return value

    def union(self) -> bool | None:
        value = self.intersection()
        while self.peek() == ("op", "|"):
            self.take()
            right = self.intersection()
            value = True if True in (value, right) else (None if None in (value, right) else False)
        return value

    def intersection(self) -> bool | None:
        value = self.unary()
        while self.peek() in (("op", "&"), ("op", "-")):
            difference = self.take() == ("op", "-")
            right = self.unary()
            right = (None if right is None else not right) if difference else right
            value = False if False in (value, right) else (None if None in (value, right) else True)
        return value

    def unary(self) -> bool | None:
        kind, value = self.take()
        if (kind, value) == ("op", "!"):
            operand = self.unary()
            return None if operand is None else not operand
        if (kind, value) == ("op", "("):
            inner = self.union()
            if self.take() != ("op", ")"):
                raise ValueError("unbalanced parenthesis")
            return inner
        return self.predicate(kind, value)

    def predicate(self, kind: str, argument: str) -> bool | None:
        if kind in ("all", "none") and not argument:
            return kind == "all"
        if kind == "test":
            return None
        name = PACKAGE_NAME.match(argument)
        if kind == "package" and name:
            return name["name"] == self.package
        raise ValueError(f"unsupported filter predicate {kind}({argument})")


def nextest_scope(root: Path) -> list[str]:
    config = tomllib.loads((root / ".config/nextest.toml").read_text())
    diagnostics = []
    for profile in AGGREGATE_PROFILES:
        expression = config.get("profile", {}).get(profile, {}).get("default-filter", "")
        tokens = filter_tokens(expression)
        try:
            if not tokens:
                raise ValueError("empty or unparseable filter")
            missing = [
                member for member in workspace_members(root) if FilterSelection(tokens, member).evaluate() is False
            ]
        except ValueError:
            diagnostics.append(f"nextest-profile-unsupported-filter:{profile}")
            continue
        diagnostics.extend(f"nextest-profile-missing-member:{profile}:{member}" for member in missing)
    return diagnostics


def junit_members(junit: Path, members: list[str]) -> list[str]:
    executed: set[str] = set()
    suites: list[str] = []
    for event, element in ElementTree.iterparse(junit, events=("start", "end")):
        if element.tag == "testsuite":
            if event == "start":
                suites.append(element.get("name", "").split("::", 1)[0])
            else:
                suites.pop()
        elif event == "end" and element.tag == "testcase" and suites and element.find("skipped") is None:
            executed.add(suites[-1])
    return [f"workspace-member-executed-no-tests:{member}" for member in members if member not in executed]


def rust_files(root: Path):
    for top in RUST_SOURCE_ROOTS:
        base = root / top
        if base.is_dir():
            yield from sorted(path for path in base.rglob("*.rs") if "target" not in path.parts)


def ignored_tests(root: Path) -> tuple[dict[tuple[str, str], str], list[str]]:
    """Map (path, function) to the ignore reason; diagnose attributes without a reason or function."""
    found: dict[tuple[str, str], str] = {}
    diagnostics = []
    for path in rust_files(root):
        relative = path.relative_to(root).as_posix()
        lines = path.read_text(errors="replace").splitlines()
        for index, line in enumerate(lines):
            match = IGNORE_ATTRIBUTE.search(line)
            if not match or line.lstrip().startswith("//"):
                continue
            reason = IGNORE_REASON.match(match.group("rest"))
            function = next(
                (hit.group("name") for later in lines[index + 1 : index + 8] if (hit := FUNCTION.search(later))),
                None,
            )
            if function is None:
                diagnostics.append(f"ignored-test-without-function:{relative}:{index + 1}")
                continue
            if reason is None:
                diagnostics.append(f"ignored-test-without-reason:{relative}::{function}")
            found[(relative, function)] = reason.group("reason") if reason else ""
    return found, diagnostics


def nix_string_end(text: str, index: int, close: str) -> int:
    """Index just past a Nix string whose body starts at `index`, skipping escapes and antiquotations."""
    while index < len(text):
        if close == '"' and text[index] == "\\":
            index += 2
        elif close == '"' and text[index] == '"':
            return index + 1
        elif close == "''" and text.startswith("''\\", index):
            index += 4
        elif close == "''" and (text.startswith("'''", index) or text.startswith("''$", index)):
            index += 3
        elif close == "''" and text.startswith("''", index):
            return index + 2
        elif text.startswith("${", index):
            index = nix_scan(text, index + 2, "}") + 1
        else:
            index += 1
    return len(text)


def nix_scan(text: str, index: int, stop: str) -> int:
    """Index of `stop` at bracket depth 0 from `index`, outside strings and comments (or the text length)."""
    depth = 0
    while index < len(text):
        if text[index] == "#":
            newline = text.find("\n", index)
            index = len(text) if newline < 0 else newline
            continue
        if text.startswith("/*", index):
            close = text.find("*/", index + 2)
            index = len(text) if close < 0 else close + 2
            continue
        if text[index] == '"':
            index = nix_string_end(text, index + 1, '"')
            continue
        if text.startswith("''", index):
            index = nix_string_end(text, index + 2, "''")
            continue
        if depth == 0 and text[index] == stop:
            return index
        depth += (text[index] in "([{") - (text[index] in ")]}")
        index += 1
    return len(text)


def nix_bindings(text: str, name: str) -> list[str]:
    """Every expression bound to the attribute or let name `name` in `text`."""
    expressions = []
    for match in re.finditer(rf"^[ \t]*{re.escape(name)}[ \t]*=(?!=)", text, re.MULTILINE):
        expressions.append(text[match.end() : nix_scan(text, match.end(), ";")])
    return expressions


def nix_rail_definition(root: Path, flake: str, name: str, seen: set[str]) -> str | None:
    """The rail's own binding, the Nix files it imports, and the bindings it aliases; None if absent or ambiguous."""
    bindings = nix_bindings(flake, name)
    if len(bindings) != 1:
        return None
    expression = bindings[0]
    parts = [expression]
    for match in NIX_IMPORTED_FILE.finditer(expression):
        path = root / match.group("path")
        if path.is_file():
            parts.append(path.read_text())
    alias = expression.strip()
    if NIX_IDENTIFIER.match(alias) and alias not in seen:
        seen.add(alias)
        aliased = nix_rail_definition(root, flake, alias, seen)
        if aliased is not None:
            parts.append(aliased)
    return "\n".join(parts)


def rail_selection(root: Path, rail: str, selector: str) -> str | None:
    """Diagnostic suffix when the named rail's own definition does not select `selector`; None when it does."""
    if rail.startswith("nix:"):
        name = rail.removeprefix("nix:")
        definition = nix_rail_definition(root, (root / "flake.nix").read_text(), name, {name})
        if definition is None:
            return "rail-missing"
        if f"ignored-rail-evidence --rail {rail}" not in definition:
            return "rail-without-evidence"
        return None if selector in definition else "rail-does-not-select"
    path = root / ".github/workflows" / rail.removeprefix("workflow:")
    if not path.is_file():
        return "rail-missing"
    for line in path.read_text().splitlines():
        words = line.split()
        if WORKFLOW_TEST_COMMAND.search(line) and "--ignored" in words and selector in words:
            return None
    return "rail-does-not-select"


def audit_entry(root: Path, entry: dict, label: str) -> list[str]:
    category = entry.get("category", "")
    disposition = entry.get("disposition", "")
    allowed = CATEGORY_DISPOSITIONS.get(category)
    if allowed is None:
        return [f"ignored-test-unknown-category:{label}:{category or '<missing>'}"]
    if disposition not in allowed:
        return [f"ignored-test-disposition-not-allowed:{label}:{category}:{disposition or '<missing>'}"]
    diagnostics = []
    if not entry.get("prerequisite", "").strip():
        diagnostics.append(f"ignored-test-without-prerequisite:{label}")
    if disposition != "rail":
        return diagnostics
    rail = entry.get("rail", "")
    selector = entry.get("selector", "")
    if not rail.startswith(RAIL_KINDS):
        return [*diagnostics, f"ignored-test-rail-missing:{label}:{rail or '<missing>'}"]
    if not selector:
        return [*diagnostics, f"ignored-test-rail-does-not-select:{label}:{rail}:<missing>"]
    problem = rail_selection(root, rail, selector)
    if problem is not None:
        suffix = f"{rail}:{selector}" if problem == "rail-does-not-select" else rail
        return [*diagnostics, f"ignored-test-{problem}:{label}:{suffix}"]
    if not label.rsplit("::", 1)[-1].startswith(selector.rsplit("::", 1)[-1]):
        diagnostics.append(f"ignored-test-selector-mismatch:{label}:{selector}")
    return diagnostics


def audit_ignored(root: Path, inventory_path: Path) -> list[str]:
    found, diagnostics = ignored_tests(root)
    inventory = tomllib.loads(inventory_path.read_text()).get("test", [])
    listed = set()
    for entry in inventory:
        key = (entry.get("path", ""), entry.get("test", ""))
        label = f"{key[0]}::{key[1]}"
        if key in listed:
            diagnostics.append(f"ignored-inventory-duplicate:{label}")
        listed.add(key)
        if key not in found:
            diagnostics.append(f"ignored-inventory-stale:{label}")
            continue
        diagnostics += audit_entry(root, entry, label)
    for key in sorted(set(found) - listed):
        diagnostics.append(f"ignored-test-unaccounted:{key[0]}::{key[1]}")
    return diagnostics


def libtest_passed(text: str) -> set[str]:
    """Names libtest reported `ok`, including `--nocapture` runs whose output splits the status line."""
    passed: set[str] = set()
    pending = None
    for line in text.splitlines():
        match = LIBTEST_CASE.match(line)
        if match:
            rest = match.group("rest").strip()
            pending = None if rest == "ok" or rest == "FAILED" or rest.startswith("ignored") else match.group("name")
            if rest == "ok":
                passed.add(match.group("name"))
        elif pending is not None and line.strip() == "ok":
            passed.add(pending)
            pending = None
    return passed


def rail_evidence(inventory_path: Path, rail: str, logs: list[Path]) -> list[str]:
    inventory = tomllib.loads(inventory_path.read_text()).get("test", [])
    entries = [entry for entry in inventory if entry.get("disposition") == "rail" and entry.get("rail") == rail]
    if not entries:
        return [f"ignored-rail-has-no-entries:{rail}"]
    passed: set[str] = set()
    for log in logs:
        passed |= libtest_passed(log.read_text(errors="replace"))
    diagnostics = []
    for entry in entries:
        test, selector = entry.get("test", ""), entry.get("selector", "")
        ran = any((name == test or name.endswith(f"::{test}")) and selector in name for name in passed)
        if not test or not selector or not ran:
            diagnostics.append(f"ignored-rail-test-not-passed:{rail}:{entry.get('path', '')}::{test}")
    return diagnostics


def list_tests(executable: str, cwd: Path) -> list[str] | None:
    """Test names (ignored ones included) a libtest binary lists; None if it cannot list them."""
    result = subprocess.run(
        [executable, "--list", "--format", "terse"], cwd=cwd, capture_output=True, text=True, check=False
    )
    if result.returncode != 0:
        return None
    return sorted(line.removesuffix(": test") for line in result.stdout.splitlines() if line.endswith(": test"))


def package_targets(metadata: Path, package: str) -> tuple[str, list[dict]]:
    """Manifest path and Cargo targets of `package` from `cargo metadata --no-deps` output."""
    document = json.loads(metadata.read_text())
    for candidate in document["packages"]:
        if candidate["name"] == package:
            return candidate["manifest_path"], candidate["targets"]
    raise ValueError(f"package {package} missing from cargo metadata")


def statically_gated(targets: list[dict]) -> dict[str, str]:
    """Integration test targets gated by `required-features` or a crate-level feature `cfg`."""
    gated = {}
    for target in targets:
        if "test" not in target["kind"]:
            continue
        if target.get("required-features"):
            gated[target["name"]] = "required-features"
            continue
        if FEATURE_CRATE_CFG.search(Path(target["src_path"]).read_text(errors="replace")):
            gated[target["name"]] = "crate-cfg"
    return gated


def test_executables(messages: Path, manifest: str) -> list[tuple[str, str, str]]:
    """(kind, target name, executable) of every test-profile artifact Cargo built for `manifest`."""
    built = []
    for line in messages.read_text().splitlines():
        if not line.startswith("{"):
            continue
        message = json.loads(line)
        if message.get("reason") != "compiler-artifact" or message.get("manifest_path") != manifest:
            continue
        if not message.get("executable") or not message.get("profile", {}).get("test"):
            continue
        built.append((message["target"]["kind"][0], message["target"]["name"], message["executable"]))
    return sorted(built)


def feature_classification(path: Path) -> tuple[dict[str, dict], list[str]]:
    entries: dict[str, dict] = {}
    diagnostics = []
    for entry in tomllib.loads(path.read_text()).get("target", []):
        label = entry.get("target", "")
        if label in entries:
            diagnostics.append(f"feature-gated-classification-duplicate:{label}")
        if entry.get("disposition") not in FEATURE_DISPOSITIONS:
            diagnostics.append(f"feature-gated-classification-disposition:{label}:{entry.get('disposition', '<missing>')}")
        if not entry.get("reason", "").strip():
            diagnostics.append(f"feature-gated-classification-without-reason:{label}")
        entries[label] = entry
    return entries, diagnostics


def default_test_names(defaults: Path, cwd: Path) -> tuple[dict[str, set[str]], list[str]]:
    """Per default-feature binary, the tests it lists; a binary that cannot list fails closed."""
    lists: dict[str, set[str]] = {}
    diagnostics = []
    for binary in sorted(path for path in defaults.iterdir() if path.is_file() and os.access(path, os.X_OK)):
        names = list_tests(str(binary), cwd)
        if names is None:
            diagnostics.append(f"feature-tests-default-list-failed:{binary.name}")
        lists[binary.name] = set(names or [])
    return lists, diagnostics


def run_gated(executable: str, names: list[str], cwd: Path, log: Path) -> dict[str, int] | None:
    """Run exactly `names`; the parsed libtest result, or None when the binary failed or printed none."""
    result = subprocess.run(
        [executable, "--exact", *names], cwd=cwd, capture_output=True, text=True, check=False
    )
    log.write_text(result.stdout + result.stderr)
    print(result.stdout, end="")
    summary = LIBTEST_RESULT.search(result.stdout)
    if result.returncode != 0 or summary is None or summary.group("status") != "ok":
        return None
    return {key: int(summary.group(key)) for key in ("passed", "failed", "ignored")}


def gated_target_decision(label: str, result: dict[str, int] | None, classification: dict | None) -> list[str]:
    if result is None:
        return [f"feature-gated-tests-failed:{label}"]
    disposition = (classification or {}).get("disposition")
    if result["passed"] > 0:
        return [f"feature-gated-classification-stale:{label}"] if classification else []
    if disposition == "ignored-inventory" and result["ignored"] > 0:
        return []
    return [f"feature-gated-target-executed-no-tests:{label}"]


def feature_tests(arguments: argparse.Namespace) -> list[str]:
    root = arguments.root
    manifest, targets = package_targets(arguments.metadata, arguments.package)
    static = statically_gated(targets)
    classified, diagnostics = feature_classification(root / arguments.classification)
    defaults, problems = default_test_names(arguments.default_binaries, root)
    diagnostics += problems
    every_default = set().union(*defaults.values())
    arguments.out.mkdir(parents=True, exist_ok=True)
    summary, seen, built = [], set(), set()
    for kind, name, executable in test_executables(arguments.artifacts, manifest):
        label = f"{kind}:{name}"
        built.add(name if kind == "test" else label)
        union = list_tests(executable, root)
        if union is None:
            diagnostics.append(f"feature-tests-list-failed:{label}")
            continue
        baseline = defaults.get(name, set()) if kind == "test" else every_default
        gated = sorted(set(union) - baseline)
        if kind == "test" and name in static and not union:
            diagnostics.append(f"feature-gated-target-lists-no-tests:{label}")
        if not gated:
            continue
        seen.add(label)
        classification = classified.get(label)
        if classification and classification.get("disposition") == "environment-blocked":
            summary.append(f"{label} gated={len(gated)} environment-blocked")
            continue
        result = run_gated(executable, gated, root, arguments.out / f"{kind}-{name}.txt")
        diagnostics += gated_target_decision(label, result, classification)
        summary.append(f"{label} gated={len(gated)} result={result}")
    diagnostics += [f"feature-gated-target-not-built:test:{name}" for name in sorted(set(static) - built)]
    diagnostics += [f"feature-gated-classification-stale:{label}" for label in sorted(set(classified) - seen)]
    if not seen:
        diagnostics.append("feature-matrix-no-feature-gated-tests")
    (arguments.out / "summary.txt").write_text("".join(f"{line}\n" for line in summary))
    return diagnostics


def hegel_properties(root: Path) -> list[str]:
    names = []
    for path in sorted((root / HEGEL_SOURCE_ROOT).rglob("*.rs")):
        lines = path.read_text(errors="replace").splitlines()
        for index, line in enumerate(lines):
            if HEGEL_ATTRIBUTE.search(line) and not line.lstrip().startswith("//"):
                function = next(
                    (hit.group("name") for later in lines[index + 1 : index + 6] if (hit := FUNCTION.search(later))),
                    None,
                )
                if function:
                    names.append(function)
    return sorted(set(names))


def hegel_coverage(root: Path, junit: Path | None) -> list[str]:
    names = hegel_properties(root)
    if not names:
        return [f"hegel-properties-missing:{HEGEL_SOURCE_ROOT}"]
    if junit is None:
        return []
    executed: dict[str, bool] = {}
    for suite in ElementTree.parse(junit).getroot().iter("testsuite"):
        if not suite.get("name", "").startswith(HEGEL_PACKAGE):
            continue
        for case in suite.iter("testcase"):
            passed = case.find("failure") is None and case.find("error") is None and case.find("skipped") is None
            executed[case.get("name", "").rsplit("::", 1)[-1]] = passed
    diagnostics = []
    for name in names:
        if name not in executed:
            diagnostics.append(f"hegel-property-not-executed:{name}")
        elif not executed[name]:
            diagnostics.append(f"hegel-property-failed:{name}")
    return diagnostics


def octet_status(artifacts: Path, indexed: int, scope: list[str]) -> list[str]:
    diagnostics = []
    status = json.loads((artifacts / "status.json").read_text())
    if status.get("cargo_process_exit", {}).get("classification") != "success":
        diagnostics.append("octet-cargo-process-failed")
    if status.get("total_findings") != indexed:
        diagnostics.append(f"octet-index-incomplete:{status.get('total_findings')}!={indexed}")
    command = (artifacts / "command.txt").read_text().split()
    selected = {command[index + 1] for index, word in enumerate(command[:-1]) if word in ("-p", "--package")}
    for member in scope:
        if member not in selected:
            diagnostics.append(f"octet-scope-missing-member:{member}")
    return diagnostics


def octet_default_scope(root: Path) -> set[str]:
    """Packages that `[workspace.metadata.octet] default_scope` selects with `-p`."""
    manifest = tomllib.loads((root / "Cargo.toml").read_text())
    scope = manifest.get("workspace", {}).get("metadata", {}).get("octet", {}).get("default_scope", [])
    return {value for flag, value in zip(scope, scope[1:]) if flag in ("-p", "--package")}


def octet_findings(summary: Path) -> list[str]:
    """Every finding in the summary index as `crate:file:line:lint`."""
    findings = []
    in_index = False
    for line in summary.read_text().splitlines():
        if line.strip() == "Index:":
            in_index = True
            continue
        if not in_index or not line.strip():
            continue
        if line.strip() == "---":
            break
        match = OCTET_INDEX_LINE.match(line)
        if match is None:
            raise ValueError(f"unparsed Octet index line: {line!r}")
        findings.append(":".join(match.group("crate", "file", "line", "lint")))
    return findings


def octet_clean(root: Path, artifacts: Path, scope: list[str]) -> list[str]:
    findings = octet_findings(artifacts / "summary.txt")
    diagnostics = octet_status(artifacts, len(findings), scope)
    default_scope = octet_default_scope(root)
    diagnostics += [
        f"octet-default-scope-missing-member:{member}"
        for member in workspace_members(root)
        if member not in default_scope
    ]
    return diagnostics + [f"octet-finding:{finding}" for finding in findings]


def workspace_rust_files(root: Path) -> list[Path]:
    """All workspace Rust source files (`src/`, `tests/`, and `[workspace] members` crates)."""
    manifest_path = root / "Cargo.toml"
    if not manifest_path.is_file():
        return list(rust_files(root))
    members = tomllib.loads(manifest_path.read_text()).get("workspace", {}).get("members")
    if not members:
        return list(rust_files(root))
    resolved_root = root.resolve()
    files: set[Path] = set()
    for member in members:
        directories = sorted(root.glob(member)) if any(mark in member for mark in "*?[") else [root / member]
        for directory in directories:
            if not (directory / "Cargo.toml").is_file():
                continue
            if directory.resolve() == resolved_root:
                for top in ("src", "tests"):
                    base = root / top
                    if base.is_dir():
                        files.update(path for path in base.rglob("*.rs") if "target" not in path.parts)
            else:
                files.update(path for path in directory.rglob("*.rs") if "target" not in path.parts)
    return sorted(files, key=lambda path: path.relative_to(root).as_posix())


def rust_tokens(text: str) -> list[tuple[str, str, int]]:
    """Tokenize Rust source into `(kind, value, 1-based line)`, skipping comments and preserving literals."""
    tokens: list[tuple[str, str, int]] = []
    index, length, line = 0, len(text), 1
    while index < length:
        match = RUST_TOKEN.match(text, index)
        if match is None:
            if text[index] == "\n":
                line += 1
            index += 1
            continue
        kind = match.lastgroup
        value = match.group(0)
        if kind == "ws":
            line += value.count("\n")
            index = match.end()
        elif kind == "line_comment":
            index = match.end()
        elif kind == "block_comment":
            depth = 1
            pos = match.end()
            while pos < length and depth > 0:
                if text.startswith("/*", pos):
                    depth += 1
                    pos += 2
                elif text.startswith("*/", pos):
                    depth -= 1
                    pos += 2
                else:
                    if text[pos] == "\n":
                        line += 1
                    pos += 1
            index = pos
        elif kind == "raw_str":
            closing = '"' + "#" * len(match.group("hashes"))
            end = text.find(closing, match.end())
            end = length if end < 0 else end + len(closing)
            tokens.append(("str", text[index:end], line))
            line += text.count("\n", index, end)
            index = end
        elif kind == "str_start":
            pos = match.end()
            start_line = line
            while pos < length:
                ch = text[pos]
                if ch == "\\":
                    if pos + 1 < length and text[pos + 1] == "\n":
                        line += 1
                    pos += 2
                elif ch == '"':
                    pos += 1
                    break
                else:
                    if ch == "\n":
                        line += 1
                    pos += 1
            tokens.append(("str", text[index:pos], start_line))
            index = pos
        elif kind in ("char", "lifetime"):
            line += value.count("\n")
            index = match.end()
        elif kind == "raw_ident":
            tokens.append(("ident", value.removeprefix("r#"), line))
            index = match.end()
        elif kind == "ident":
            tokens.append(("ident", value, line))
            index = match.end()
        elif kind == "coloncolon":
            tokens.append(("coloncolon", "::", line))
            index = match.end()
        else:
            if value == "\n":
                line += 1
            elif value in "#![](){},=":
                tokens.append((value, value, line))
            index = match.end()
    return tokens


def split_top_level(tokens: list[tuple[str, str, int]], separator: str = ",") -> list[list[tuple[str, str, int]]]:
    """Split `tokens` on `separator` outside nested `(...)`, `[...]`, `{...}`."""
    parts: list[list[tuple[str, str, int]]] = []
    current: list[tuple[str, str, int]] = []
    depth = 0
    for token in tokens:
        kind = token[0]
        if kind in ("(", "[", "{"):
            depth += 1
        elif kind in (")", "]", "}"):
            depth = max(0, depth - 1)
        elif depth == 0 and kind == separator:
            parts.append(current)
            current = []
            continue
        current.append(token)
    if current:
        parts.append(current)
    return parts


def has_balanced_outer_parens(tokens: list[tuple[str, str, int]]) -> bool:
    """True when `tokens[1]` is `(` and its matching `)` is the final token `tokens[-1]`."""
    if len(tokens) < 3 or tokens[1][0] != "(" or tokens[-1][0] != ")":
        return False
    depth = 0
    for index in range(1, len(tokens)):
        kind = tokens[index][0]
        if kind in ("(", "[", "{"):
            depth += 1
        elif kind in (")", "]", "}"):
            depth -= 1
            if depth == 0:
                return index == len(tokens) - 1
    return False


def parse_suppression_lint(tokens: list[tuple[str, str, int]]) -> tuple[int, str] | None:
    """Return `(line, lint_name)` for `lint` or `tigerstyle::lint`/`octet::lint`, skipping `key = value`."""
    if not tokens or any(kind == "=" for kind, _, _ in tokens):
        return None
    index = 1 if tokens[0][0] == "coloncolon" else 0
    segments: list[tuple[str, int]] = []
    while index < len(tokens):
        kind, value, line = tokens[index]
        if kind != "ident":
            return None
        segments.append((value, line))
        index += 1
        if index < len(tokens):
            if tokens[index][0] != "coloncolon":
                return None
            index += 1
            if index == len(tokens):
                return None
    if len(segments) == 1:
        return segments[0][1], segments[0][0]
    if len(segments) == 2 and segments[0][0] in SUPPRESSION_LINT_PREFIXES:
        return segments[1][1], segments[1][0]
    return None


def extract_attribute_suppressions(meta: list[tuple[str, str, int]]) -> list[tuple[int, str]]:
    """Extract `(line, lint_name)` from `allow(...)`, `expect(...)`, and nested `cfg_attr(..., ...)`."""
    if not meta or meta[0][0] != "ident" or not has_balanced_outer_parens(meta):
        return []
    head = meta[0][1]
    inner = meta[2:-1]
    if head in ("allow", "expect"):
        found: list[tuple[int, str]] = []
        for item in split_top_level(inner):
            parsed = parse_suppression_lint(item)
            if parsed is not None:
                found.append(parsed)
        return found
    if head == "cfg_attr":
        found = []
        for argument in split_top_level(inner)[1:]:
            found.extend(extract_attribute_suppressions(argument))
        return found
    return []


def find_suppressions(text: str) -> list[tuple[int, str]]:
    """Return `(line, lint_name)` for every `#[allow]`/`#![allow]`/`#[expect]`/`#![expect]` in Rust `text`."""
    tokens = rust_tokens(text)
    found: list[tuple[int, str]] = []
    index, total = 0, len(tokens)
    while index < total:
        if tokens[index][0] != "#":
            index += 1
            continue
        cursor = index + 1
        if cursor < total and tokens[cursor][0] == "!":
            cursor += 1
        if cursor >= total or tokens[cursor][0] != "[":
            index += 1
            continue
        start = cursor + 1
        depth = 1
        cursor = start
        while cursor < total and depth > 0:
            kind = tokens[cursor][0]
            if kind in ("[", "(", "{"):
                depth += 1
            elif kind in ("]", ")", "}"):
                depth -= 1
            cursor += 1
        if depth == 0:
            found.extend(extract_attribute_suppressions(tokens[start : cursor - 1]))
            index = cursor
        else:
            index += 1
    return found


def normalize_forbidden_lints(lints: list[str] | None) -> tuple[str, ...]:
    if not lints:
        return FORBIDDEN_SUPPRESSIONS
    selected: list[str] = []
    for raw in lints:
        for item in raw.split(","):
            name = item.strip()
            if not name:
                continue
            for prefix in SUPPRESSION_LINT_PREFIXES:
                name = name.removeprefix(f"{prefix}::")
            selected.append(name)
    return tuple(sorted(set(selected))) if selected else FORBIDDEN_SUPPRESSIONS


def forbidden_suppressions(root: Path, lints: list[str] | None = None) -> list[str]:
    """Diagnose `forbidden-suppression:<relpath>:<line>:<lint>` across workspace Rust sources."""
    banned = set(normalize_forbidden_lints(lints))
    diagnostics: list[str] = []
    for path in workspace_rust_files(root):
        text = path.read_text(errors="replace")
        if not any(lint in text for lint in banned):
            continue
        relative = path.relative_to(root).as_posix()
        for line, lint in find_suppressions(text):
            if lint in banned:
                diagnostics.append(f"forbidden-suppression:{relative}:{line}:{lint}")
    return diagnostics


def declares_crate_forbid_unsafe(text: str) -> bool:
    """True when `text` contains a top-level `#![forbid(...unsafe_code...)]` inner attribute."""
    tokens = rust_tokens(text)
    index, total, brace_depth = 0, len(tokens), 0
    while index < total:
        kind = tokens[index][0]
        if kind == "{":
            brace_depth += 1
            index += 1
            continue
        if kind == "}":
            brace_depth = max(0, brace_depth - 1)
            index += 1
            continue
        if (
            brace_depth == 0
            and kind == "#"
            and index + 2 < total
            and tokens[index + 1][0] == "!"
            and tokens[index + 2][0] == "["
        ):
            start = index + 3
            depth = 1
            cursor = start
            while cursor < total and depth > 0:
                inner_kind = tokens[cursor][0]
                if inner_kind in ("[", "(", "{"):
                    depth += 1
                elif inner_kind in ("]", ")", "}"):
                    depth -= 1
                cursor += 1
            if depth == 0:
                meta = tokens[start : cursor - 1]
                if meta and meta[0][0] == "ident" and meta[0][1] == "forbid" and has_balanced_outer_parens(meta):
                    for item in split_top_level(meta[2:-1]):
                        if len(item) == 1 and item[0][0] == "ident" and item[0][1] == "unsafe_code":
                            return True
                index = cursor
                continue
        index += 1
    return False


def workspace_crate_libs(root: Path) -> list[tuple[str, Path]]:
    """Sorted `(package_name, lib_rs)` for every workspace member under `crates/*/src/lib.rs`."""
    manifest = tomllib.loads((root / "Cargo.toml").read_text())
    crates_dir = (root / "crates").resolve()
    entries: dict[str, Path] = {}
    for member in manifest["workspace"]["members"]:
        directories = sorted(root.glob(member)) if any(mark in member for mark in "*?[") else [root / member]
        for directory in directories:
            cargo_toml = directory / "Cargo.toml"
            if not cargo_toml.is_file() or directory.resolve().parent != crates_dir:
                continue
            lib_path = directory / "src/lib.rs"
            if not lib_path.is_file():
                continue
            name = tomllib.loads(cargo_toml.read_text())["package"]["name"]
            entries[name] = lib_path
    return sorted(entries.items())


def forbid_unsafe(root: Path) -> list[str]:
    """Diagnose `forbid-unsafe-missing:<crate>:<relpath>` for non-exempt workspace crates under `crates/`."""
    diagnostics: list[str] = []
    for member, lib_path in workspace_crate_libs(root):
        if member in UNSAFE_FORBID_EXEMPT_CRATES:
            continue
        if not declares_crate_forbid_unsafe(lib_path.read_text(errors="replace")):
            relative = lib_path.relative_to(root).as_posix()
            diagnostics.append(f"forbid-unsafe-missing:{member}:{relative}")
    return diagnostics


def parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--root", type=Path, default=Path("."))
    commands = parser.add_subparsers(dest="command", required=True)
    commands.add_parser("nextest-scope")
    commands.add_parser("release-overflow")
    members = commands.add_parser("junit-members")
    members.add_argument("--junit", type=Path, required=True)
    members.add_argument("--member", action="append", required=True)
    inventory = Path("config/testing/ignored-tests.toml")
    ignored = commands.add_parser("ignored-tests")
    ignored.add_argument("--inventory", type=Path, default=inventory)
    evidence = commands.add_parser("ignored-rail-evidence")
    evidence.add_argument("--inventory", type=Path, default=inventory)
    evidence.add_argument("--rail", required=True)
    evidence.add_argument("--log", type=Path, action="append", required=True)
    features = commands.add_parser("feature-tests")
    features.add_argument("--metadata", type=Path, required=True, help="cargo metadata --no-deps output")
    features.add_argument("--artifacts", type=Path, required=True, help="cargo test --no-run JSON messages")
    features.add_argument("--default-binaries", type=Path, required=True, help="default-feature test binaries")
    features.add_argument("--package", default="molten")
    features.add_argument("--classification", type=Path, default=Path("config/testing/feature-gated-targets.toml"))
    features.add_argument("--out", type=Path, required=True)
    hegel = commands.add_parser("hegel-coverage")
    hegel.add_argument("--junit", type=Path)
    octet = commands.add_parser("octet-clean")
    octet.add_argument("--artifacts", type=Path, required=True)
    octet.add_argument("--scope", default="", help="comma-separated packages the run must select with -p")
    suppressions = commands.add_parser("forbidden-suppressions")
    suppressions.add_argument(
        "--lint",
        action="append",
        help="lint name(s) to check (repeatable or comma-separated); defaults to FORBIDDEN_SUPPRESSIONS",
    )
    commands.add_parser("forbid-unsafe")
    return parser


def main(argv: list[str]) -> int:
    arguments = parser().parse_args(argv)
    root = arguments.root
    if arguments.command == "nextest-scope":
        return fail(nextest_scope(root))
    if arguments.command == "release-overflow":
        return fail(release_overflow(root))
    if arguments.command == "junit-members":
        return fail(junit_members(arguments.junit, arguments.member))
    if arguments.command == "ignored-tests":
        return fail(audit_ignored(root, root / arguments.inventory))
    if arguments.command == "ignored-rail-evidence":
        return fail(rail_evidence(root / arguments.inventory, arguments.rail, arguments.log))
    if arguments.command == "feature-tests":
        return fail(feature_tests(arguments))
    if arguments.command == "hegel-coverage":
        return fail(hegel_coverage(root, arguments.junit))
    if arguments.command == "forbidden-suppressions":
        return fail(forbidden_suppressions(root, arguments.lint))
    if arguments.command == "forbid-unsafe":
        return fail(forbid_unsafe(root))
    scope = [member for member in arguments.scope.split(",") if member]
    return fail(octet_clean(root, arguments.artifacts, scope))


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
