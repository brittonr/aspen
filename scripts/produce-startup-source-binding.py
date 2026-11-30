#!/usr/bin/env python3
"""Measure an executed Nix candidate and its retained gate cohort; never sign or self-trust.

Writes two outputs of one hermetic derivation (`molten-nix-source-binding-v2`): the runtime binding
`$out`, which nodes admit, and the build attestation `$attestation`, which the approval host keeps.
`$out` names the attestation only by `provenance_ref`, the BLAKE3 of its `build-closure` bytes.
"""
import argparse
import json
import os
from pathlib import Path
import re
import shutil
import struct
import subprocess

MAX_FILES = 4096
MAX_BYTES = 256 * 1024 * 1024
MAX_PATHS = 65536
ROLES = ["candidate-build", "candidate-compiler", "candidate-runtime", "gate-build", "gate-compiler", "gate-runtime"]
RUNTIME_ROLES = ["candidate-runtime"]
BUILD_SCHEMA = "molten-measured-build-closure-v1"
RUNTIME_SCHEMA = "molten-measured-runtime-closure-v1"
STORE_HASH = re.compile(rb"[0-9abcdfghijklmnpqrsvwxyz]{32,}")


def digest_stream(feed):
    child = subprocess.Popen(["b3sum", "--no-names"], stdin=subprocess.PIPE, stdout=subprocess.PIPE)
    try:
        feed(child.stdin)
        child.stdin.close()
        result = child.stdout.read(256)
        if child.wait() != 0:
            raise RuntimeError("BLAKE3 measurement failed")
        value = result.decode("ascii").strip()
        if len(value) != 64 or any(ch not in "0123456789abcdef" for ch in value):
            raise RuntimeError("invalid BLAKE3 result")
        return "blake3:" + value
    finally:
        if child.poll() is None:
            child.kill()
            child.wait()


def file_ref(path):
    def feed(sink):
        with path.open("rb") as source:
            shutil.copyfileobj(source, sink, length=65536)
    return digest_stream(feed)


def cohort_ref(root):
    members = sorted(root.rglob("*"), key=lambda path: path.relative_to(root).as_posix())
    if len(members) > MAX_FILES:
        raise RuntimeError("gate cohort entry bound exceeded")
    files = []
    total = 0
    for member in members:
        if member.is_symlink() or not (member.is_file() or member.is_dir()):
            raise RuntimeError("gate cohort contains non-regular member")
        if member.is_file():
            total += member.stat().st_size
            files.append(member)
    if total > MAX_BYTES or not files:
        raise RuntimeError("gate cohort byte bound or empty cohort")
    def feed(sink):
        for member in files:
            name = member.relative_to(root).as_posix().encode("utf-8")
            sink.write(struct.pack("<Q", len(name)))
            sink.write(name)
            sink.write(struct.pack("<Q", member.stat().st_size))
            with member.open("rb") as source:
                shutil.copyfileobj(source, sink, length=65536)
    return digest_stream(feed)


def nar_ref(path):
    def feed(sink):
        subprocess.run(["nix-store", "--dump", str(path)], stdout=sink, check=True)
    return digest_stream(feed)


def read_graphs(attrs_file):
    """The six exportReferencesGraph closures, delivered as path-info JSON by structured attrs."""
    attrs = json.loads(Path(attrs_file).read_text())
    graphs = {}
    for role in ROLES:
        members = sorted({info["path"] for info in attrs[role]})
        if not members or len(members) > MAX_PATHS:
            raise RuntimeError(f"empty or unbounded {role} dependency graph")
        if any(Path(path).parent != Path("/nix/store") for path in members):
            raise RuntimeError("build graph contains a non-root store path")
        graphs[role] = members
    return graphs


def write_closure(output, schema, file, roles, graphs, nar_refs):
    """Writes each role's graph file and the measured union, as `closure::validate` re-reads them."""
    records = []
    union = set()
    for role in roles:
        graph = output / (role + "-closure")
        graph.write_text("".join(path + "\n" for path in graphs[role]))
        records.append(dict(role=role, graph_ref=file_ref(graph), paths=graphs[role]))
        union.update(graphs[role])
    measured = [{"path": path, "nar_ref": nar_refs[path]} for path in sorted(union)]
    target = output / file
    target.write_text(json.dumps({"schema": schema, "graphs": records, "paths": measured},
                                 sort_keys=True, separators=(",", ":")) + "\n")
    return file_ref(target)


def copy_binaries(candidate, output):
    members = []
    for member in (candidate / "bin").iterdir():
        members.append(member)
        if len(members) > 64:
            raise RuntimeError("candidate binary count bound exceeded")
    required = {"molten", "molten-native-extension-fixture", "molten-collaboration-scope", "molten-addressable-counter"}
    if not required.issubset({member.name for member in members}):
        raise RuntimeError("candidate is missing a required production-built host binary")
    total = 0
    (output / "bin").mkdir(parents=True)
    for member in sorted(members):
        if member.is_symlink() or not member.is_file():
            raise RuntimeError("candidate bin contains a link or non-regular member")
        metadata = member.stat()
        total += metadata.st_size
        if metadata.st_size > 2 * 1024 ** 3 or total > 8 * 1024 ** 3 or not metadata.st_mode & 0o111:
            raise RuntimeError("candidate binary size or executable-mode bound exceeded")
        with member.open("rb") as executable:
            if executable.read(4) != b"\x7fELF":
                raise RuntimeError("candidate bin must contain actual Linux ELFs, not wrappers")
        shutil.copy2(member, output / "bin" / member.name)


def require_runtime_references(output, attestation, graphs):
    """Scans `$out` the way Nix scans references; every referenced input must be a listed runtime path.

    This refuses a reference to the attestation, to any derivation or to any other build-time path
    before Nix registers the output.
    """
    known = {Path(path).name[:32]: path for role in ROLES for path in graphs[role]}
    known[Path(attestation).name[:32]] = attestation
    listed = set(graphs["candidate-runtime"])
    referenced = set()
    for member in sorted(output.rglob("*")):
        if member.is_file() and not member.is_symlink():
            for run in STORE_HASH.finditer(member.read_bytes()):
                text = run.group().decode("ascii")
                referenced.update(known[text[i:i + 32]] for i in range(len(text) - 31) if text[i:i + 32] in known)
    unlisted = sorted(referenced - listed)
    if unlisted:
        raise RuntimeError("runtime output references unlisted build paths: " + ", ".join(unlisted[:8]))


def produce(args):
    output = Path(os.environ["out"])
    attestation = Path(os.environ["attestation"])
    attestation.mkdir(parents=True)
    graphs = read_graphs(args.attrs)
    nar_refs = {path: nar_ref(Path(path)) for path in sorted({path for role in ROLES for path in graphs[role]})}
    copy_binaries(args.candidate, output)
    shutil.copytree(args.gates / "primary", output / "primary", symlinks=True)
    shutil.copytree(args.gates / "library", output / "library", symlinks=True)
    artifacts = []
    for role, directory in [("primary-cohort", "primary"), ("library-cohort", "library")]:
        artifacts.append({"role": role, "content_ref": cohort_ref(output / directory)})
    for role, name in [("gate-receipt", "gate-receipt.preserves"),
                       ("remediation-receipt", "remediation-plan.preserves")]:
        shutil.copy2(args.gates / name, output / name)
        artifacts.append({"role": role, "content_ref": file_ref(output / name)})
    shutil.copy2(args.policy, output / "policy")
    shutil.copy2(args.profile, output / "profile")
    provenance_ref = write_closure(attestation, BUILD_SCHEMA, "build-closure", ROLES, graphs, nar_refs)
    dependencies_ref = write_closure(output, RUNTIME_SCHEMA, "runtime-closure", RUNTIME_ROLES, graphs, nar_refs)
    shutil.copy2(args.derivation, attestation / "candidate.drv")
    identity = dict(executable_ref=file_ref(output / "bin/molten"), source_ref=nar_ref(args.source),
                    toolchain_ref=nar_ref(args.toolchain), policy_ref=file_ref(output / "policy"),
                    profile_ref=file_ref(output / "profile"))
    manifest = dict(identity, schema="molten-source-build-attestation-v1", build_closure_ref=provenance_ref,
                    derivation_ref=file_ref(attestation / "candidate.drv"), derivation=str(args.derivation),
                    candidate=str(args.candidate))
    (attestation / "attestation.json").write_text(json.dumps(manifest, sort_keys=True, separators=(",", ":")) + "\n")
    binding = dict(identity, schema="molten-node-source-binding-v2", producer_profile="molten-nix-source-binding-v2",
                   dependencies_ref=dependencies_ref, provenance_ref=provenance_ref, artifacts=artifacts)
    (output / "binding.json").write_text(json.dumps(binding, sort_keys=True, separators=(",", ":")) + "\n")
    require_runtime_references(output, str(attestation), graphs)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ["attrs", "candidate", "source", "gates", "toolchain", "derivation", "policy", "profile"]:
        parser.add_argument("--" + name, type=Path, required=True)
    produce(parser.parse_args())


if __name__ == "__main__":
    main()
