#!/usr/bin/env python3
"""Derive a declared runtime-only guest source binding from a full binding output; never sign.

The guest output retains the executing binary, the gate cohort, the policy and profile, and a
measured closure of the candidate's runtime cohort only, so a VM needs the node binary and its
runtime libraries rather than the full build closure. Build provenance stays recorded as hashes
in the full binding; admission of this profile is runtime-only (molten-nix-guest-runtime-binding-v1).
"""
import argparse
import importlib.util
import json
import os
from pathlib import Path
import shutil

ROLES = ["candidate-build", "candidate-compiler", "candidate-runtime", "gate-build", "gate-compiler", "gate-runtime"]
GUEST_PROFILE = "molten-nix-guest-runtime-binding-v1"
RETAINED_FILES = ["policy", "profile", "gate-receipt.preserves", "remediation-plan.preserves"]


def load_full_producer(path):
    spec = importlib.util.spec_from_file_location("full_producer", path)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def runtime_paths(full):
    paths = sorted({line for line in (full / "candidate-runtime-closure").read_text().splitlines()
                    if line.startswith("/nix/store/")})
    if not paths or len(paths) > 65536:
        raise RuntimeError("candidate runtime cohort is empty or exceeds its bound")
    for path in paths:
        if Path(path).parent != Path("/nix/store"):
            raise RuntimeError("runtime cohort contains a non-root store path")
    return paths


def produce(full, output, producer):
    (output / "bin").mkdir(parents=True)
    shutil.copy2(full / "bin/molten", output / "bin/molten")
    for name in RETAINED_FILES:
        shutil.copy2(full / name, output / name)
    for directory in ["primary", "library"]:
        shutil.copytree(full / directory, output / directory, symlinks=True)
    paths = runtime_paths(full)
    graph = "".join(path + "\n" for path in paths)
    records = []
    for role in ROLES:
        target = output / f"{role}-closure"
        target.write_text(graph)
        records.append(dict(role=role, graph_ref=producer.file_ref(target), paths=paths))
    measured = [dict(path=path, nar_ref=producer.nar_ref(Path(path))) for path in paths]
    closure = output / "build-closure"
    closure.write_text(json.dumps({"schema": "molten-measured-build-closure-v1", "graphs": records, "paths": measured},
                                  sort_keys=True, separators=(",", ":")) + "\n")
    binding = json.loads((full / "binding.json").read_text())
    binding.update(producer_profile=GUEST_PROFILE, executable_ref=producer.file_ref(output / "bin/molten"),
                   dependencies_ref=producer.file_ref(closure))
    (output / "binding.json").write_text(json.dumps(binding, sort_keys=True, separators=(",", ":")) + "\n")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--full", type=Path, required=True)
    parser.add_argument("--full-producer", type=Path, required=True)
    args = parser.parse_args()
    produce(args.full, Path(os.environ["out"]), load_full_producer(args.full_producer))


if __name__ == "__main__":
    main()
