#!/usr/bin/env python3
"""Reject split governance-tool pins, placeholder Cairn policy hashes and stale backup files.

Each governance tool (Cairn, Octet with its former `slotcar` repository name, ChaosControl) must
name exactly one revision across the root `flake.nix`, `flake.lock`, `Cargo.toml` and `Cargo.lock`.
The generated Cairn policy must accept only Valence policy hashes that equal the digest of a
policy export of the matching evidence kind, and no hash or digest field of a generated Cairn
policy export may hold a single-character placeholder digest (`aaaa...`); `contract-export-drift-gate`
keeps those exports equal to their Nickel sources. No file may end in `.stale-bak`.

The default workspace and release closure carry one Wasmtime cohort: both unit2nix plans may
contain only the manifest-selected `wasmtime` version, and every other Wasmtime cohort in
`Cargo.toml` must be an optional dependency enabled only by the `component-rpc` feature.

The frozen verified-node-replication pilot keeps its historical Octet cohort in its own flake
under `verification/verified-node-replication-pilot/`; it is outside the root pin set by design.

Usage:
    check-governance-pins.py [--root DIR]

Exit status: 0 clean, 1 findings, 2 input error (fail closed).
"""
# r[impl molten.project.unified_governance_pins_and_defect_tracking]
import argparse
import json
import re
import sys
import tomllib
from pathlib import Path

TOOLS = {"cairn": ("cairn",), "octet": ("octet", "slotcar"), "chaoscontrol": ("chaoscontrol",)}
REVISION = r"[0-9a-f]{40}"
FLAKE_URL = re.compile(r'"(?:github|git\+https|git\+ssh)[:/][^"]*?/(?P<repo>[A-Za-z0-9_.-]+?)(?:\.git)?[/?](?:rev=)?(?P<rev>' + REVISION + r')')
CARGO_SOURCE = re.compile(r"/(?P<repo>[A-Za-z0-9_.-]+?)(?:\.git)?\?rev=(?P<rev>" + REVISION + r")")
PLACEHOLDER = re.compile(r"([0-9a-f])\1{63}")
HASH_FIELD = re.compile(r"hash|digest")
SKIPPED_DIRECTORIES = {".git", "target", ".direnv"}
GATE_EVIDENCE_KINDS = {"stack_provenance_gate": "stack-provenance", "function_address_gate": "function-address"}
WASMTIME_PACKAGES = ("wasmtime", "wasmtime-wasi")
RELEASE_PLANS = ("build-plan.json", "release-policy-build-plan.json")
ISOLATED_WASMTIME_FEATURE = "component-rpc"


class InputError(Exception):
    pass


def tool_of(repository: str) -> str | None:
    name = repository.lower()
    return next((tool for tool, names in TOOLS.items() if name in names), None)


def read_text(root: Path, relative: str) -> str:
    try:
        return (root / relative).read_text(encoding="utf-8")
    except (OSError, UnicodeDecodeError) as error:
        raise InputError(f"cannot read {relative}: {error}") from error


def flake_lock_pins(root: Path) -> list[tuple[str, str, str]]:
    try:
        nodes = json.loads(read_text(root, "flake.lock"))["nodes"]
    except (json.JSONDecodeError, KeyError) as error:
        raise InputError(f"malformed flake.lock: {error}") from error
    pins = []
    for key, node in sorted(nodes.items()):
        locked = node.get("locked", {})
        repository = locked.get("repo") or Path(locked.get("url", "")).name.removesuffix(".git")
        tool = tool_of(repository)
        if tool and locked.get("rev"):
            pins.append((tool, locked["rev"], f"flake.lock node {key}"))
    return pins


def flake_nix_pins(root: Path) -> list[tuple[str, str, str]]:
    pins = []
    for number, line in enumerate(read_text(root, "flake.nix").splitlines(), start=1):
        for match in FLAKE_URL.finditer(line):
            tool = tool_of(match["repo"])
            if tool:
                pins.append((tool, match["rev"], f"flake.nix:{number}"))
    return pins


def cargo_manifest_pins(root: Path) -> list[tuple[str, str, str]]:
    try:
        manifest = tomllib.loads(read_text(root, "Cargo.toml"))
    except tomllib.TOMLDecodeError as error:
        raise InputError(f"malformed Cargo.toml: {error}") from error
    tables = [manifest.get(section, {}) for section in ("dependencies", "dev-dependencies", "build-dependencies")]
    tables.append(manifest.get("workspace", {}).get("dependencies", {}))
    pins = []
    for table in tables:
        for name, spec in sorted(table.items()):
            if isinstance(spec, dict) and "git" in spec and "rev" in spec:
                tool = tool_of(Path(spec["git"]).name.removesuffix(".git"))
                if tool:
                    pins.append((tool, spec["rev"], f"Cargo.toml dependency {name}"))
    return pins


def cargo_lock_pins(root: Path) -> list[tuple[str, str, str]]:
    try:
        packages = tomllib.loads(read_text(root, "Cargo.lock")).get("package", [])
    except tomllib.TOMLDecodeError as error:
        raise InputError(f"malformed Cargo.lock: {error}") from error
    pins = []
    for package in packages:
        match = CARGO_SOURCE.search(package.get("source", ""))
        tool = tool_of(match["repo"]) if match else None
        if tool:
            pins.append((tool, match["rev"], f"Cargo.lock package {package['name']}"))
    return pins


def split_pin_findings(pins: list[tuple[str, str, str]]) -> list[str]:
    findings = []
    for tool in TOOLS:
        revisions: dict[str, list[str]] = {}
        for pin_tool, revision, location in pins:
            if pin_tool == tool:
                revisions.setdefault(revision, []).append(location)
        if len(revisions) > 1:
            listed = "; ".join(f"{revision} ({', '.join(places)})" for revision, places in sorted(revisions.items()))
            findings.append(f"{tool} is pinned at {len(revisions)} revisions: {listed}")
    return findings


def policy_hash_findings(root: Path) -> list[str]:
    try:
        policy = json.loads(read_text(root, "cairn-policy/generated/cairn-policy.json"))
        exports = policy["authenticated_evidence_policy"]["policy_exports"]
        digests = {(export["evidence_kind"], export["digest_blake3"]) for export in exports}
        gates = {gate: policy[gate]["accepted_valence_policy_hashes"] for gate in GATE_EVIDENCE_KINDS}
    except (json.JSONDecodeError, KeyError, TypeError) as error:
        raise InputError(f"malformed cairn-policy/generated/cairn-policy.json: {error}") from error
    findings = []
    for gate, accepted in gates.items():
        if not accepted:
            findings.append(f"cairn policy {gate} accepts no reviewed Valence policy hash")
        for digest in accepted:
            if (GATE_EVIDENCE_KINDS[gate], digest) not in digests:
                findings.append(f"cairn policy {gate} accepts {digest}, which is no {GATE_EVIDENCE_KINDS[gate]} export digest")
    return findings


def placeholder_values(value: object, path: str, hash_field: bool) -> list[str]:
    if isinstance(value, dict):
        return [
            found
            for key, child in sorted(value.items())
            for found in placeholder_values(child, f"{path}.{key}", bool(HASH_FIELD.search(key)))
        ]
    if isinstance(value, list):
        return [found for index, child in enumerate(value) for found in placeholder_values(child, f"{path}[{index}]", hash_field)]
    return [path] if hash_field and isinstance(value, str) and PLACEHOLDER.fullmatch(value) else []


def placeholder_findings(root: Path) -> list[str]:
    exports = sorted((root / "cairn-policy" / "generated").glob("*.json"))
    if not exports:
        raise InputError("cairn-policy/generated/ has no policy export")
    findings = []
    for path in exports:
        relative = path.relative_to(root)
        try:
            document = json.loads(read_text(root, str(relative)))
        except json.JSONDecodeError as error:
            raise InputError(f"malformed {relative}: {error}") from error
        findings.extend(f"{relative}: placeholder digest at {field}" for field in placeholder_values(document, "$", False))
    return findings


def stale_backup_findings(root: Path) -> list[str]:
    findings = []
    for path in sorted(root.rglob("*.stale-bak")):
        relative = path.relative_to(root)
        if SKIPPED_DIRECTORIES.isdisjoint(relative.parts):
            findings.append(f"{relative}: stale backup file")
    return findings


def plan_wasmtime_versions(root: Path, plan: str) -> set[str]:
    try:
        crates = json.loads(read_text(root, plan))["crates"]
    except (json.JSONDecodeError, KeyError) as error:
        raise InputError(f"malformed {plan}: {error}") from error
    return {key.rpartition("@")[2] for key in crates if key.rpartition("#")[2].startswith("wasmtime@")}


def wasmtime_cohort_findings(root: Path) -> list[str]:
    try:
        manifest = tomllib.loads(read_text(root, "Cargo.toml"))
    except tomllib.TOMLDecodeError as error:
        raise InputError(f"malformed Cargo.toml: {error}") from error
    dependencies = manifest.get("dependencies", {})
    selected = dependencies.get("wasmtime")
    selected = selected.get("version") if isinstance(selected, dict) else selected
    if not isinstance(selected, str):
        raise InputError("Cargo.toml selects no wasmtime version")
    selected = selected.lstrip("=")
    findings = [
        f"{plan} carries Wasmtime {version}, not the manifest-selected {selected}"
        for plan in RELEASE_PLANS
        for version in sorted(plan_wasmtime_versions(root, plan) - {selected})
    ]
    features = manifest.get("features", {})
    for name, spec in sorted(dependencies.items()):
        if name in WASMTIME_PACKAGES or not isinstance(spec, dict) or spec.get("package") not in WASMTIME_PACKAGES:
            continue
        enabling = sorted(feature for feature, members in features.items() if f"dep:{name}" in members)
        if not spec.get("optional") or enabling != [ISOLATED_WASMTIME_FEATURE]:
            findings.append(f"Cargo.toml dependency {name} is a second Wasmtime cohort outside the optional {ISOLATED_WASMTIME_FEATURE} feature")
    return findings


def all_findings(root: Path) -> list[str]:
    pins = flake_lock_pins(root) + flake_nix_pins(root) + cargo_manifest_pins(root) + cargo_lock_pins(root)
    return (
        split_pin_findings(pins)
        + policy_hash_findings(root)
        + placeholder_findings(root)
        + stale_backup_findings(root)
        + wasmtime_cohort_findings(root)
    )


def main(argv: list[str]) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--root", type=Path, default=Path("."))
    root = parser.parse_args(argv).root.resolve()
    if not root.is_dir():
        print(f"check-governance-pins: root {root} is not a directory", file=sys.stderr)
        return 2
    try:
        findings = all_findings(root)
    except InputError as error:
        print(f"check-governance-pins: {error}", file=sys.stderr)
        return 2
    for finding in findings:
        print(f"check-governance-pins: {finding}", file=sys.stderr)
    return 1 if findings else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
