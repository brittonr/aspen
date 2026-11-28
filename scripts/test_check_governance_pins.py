#!/usr/bin/env python3
"""Positive and negative probes for scripts/check-governance-pins.py (no git, no network).

r[verify molten.project.unified_governance_pins_and_defect_tracking]
"""
import contextlib
import importlib.util
import io
import json
import shutil
import sys
import tempfile
import unittest
from pathlib import Path

sys.dont_write_bytecode = True
SCRIPT = Path(__file__).with_name("check-governance-pins.py")
SPEC = importlib.util.spec_from_file_location("check_governance_pins", SCRIPT)
guard = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(guard)

CAIRN = "1" * 39 + "a"
OCTET = "2" * 39 + "b"
CHAOS = "3" * 39 + "c"
OTHER = "4" * 39 + "d"
STACK_DIGEST = "5" * 63 + "e"
FUNCTION_DIGEST = "6" * 63 + "f"
PLACEHOLDER = "a" * 64


def github_node(repo: str, rev: str) -> dict:
    return {"locked": {"owner": "OnixResearch", "repo": repo, "rev": rev, "type": "github"}}


def policy(stack: list[str], function: list[str]) -> dict:
    return {
        "stack_provenance_gate": {"accepted_valence_policy_hashes": stack},
        "function_address_gate": {"accepted_valence_policy_hashes": function},
        "authenticated_evidence_policy": {
            "policy_exports": [
                {"evidence_kind": "stack-provenance", "digest_blake3": STACK_DIGEST},
                {"evidence_kind": "function-address", "digest_blake3": FUNCTION_DIGEST},
            ]
        },
        "determinism_replay_policy": {"cases": [{"args": ["--subject-hash", "c" * 64]}]},
    }


class GovernancePinGuardTests(unittest.TestCase):
    def setUp(self):
        self.root = Path(tempfile.mkdtemp(prefix="governance-pins-test-"))
        self.addCleanup(shutil.rmtree, self.root)
        chaos_url = "https://github.com/brittonr/chaoscontrol.git"
        self.nodes = {
            "root": {"inputs": {"cairn-validator": "cairn-validator"}},
            "cairn-validator": github_node("cairn", CAIRN),
            "octet-toolchain": github_node("octet", OCTET),
            "chaoscontrol-src": {"locked": {"rev": CHAOS, "type": "git", "url": chaos_url}},
        }
        self.write_lock()
        self.write(
            "flake.nix",
            f'{{ inputs.cairn-validator.url = "github:OnixResearch/cairn/{CAIRN}";\n'
            f'  inputs.octet-toolchain.url = "github:OnixResearch/octet?rev={OCTET}";\n'
            f'  inputs.chaoscontrol-src.url = "git+{chaos_url}?rev={CHAOS}"; }}\n',
        )
        self.write_manifest(f'chaoscontrol-smr = {{ git = "{chaos_url}", rev = "{CHAOS}" }}\n')
        self.write_plan("build-plan.json", ["wasmtime@49.0.5", "wasmtime-environ@49.0.5"])
        self.write_plan("release-policy-build-plan.json", [])
        self.write(
            "Cargo.lock",
            f'version = 4\n\n[[package]]\nname = "chaoscontrol-smr"\nversion = "0.1.0"\n'
            f'source = "git+{chaos_url}?rev={CHAOS}#{CHAOS}"\n',
        )
        self.write_policy(policy([STACK_DIGEST], [FUNCTION_DIGEST]))

    def write(self, path: str, text: str) -> None:
        target = self.root / path
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_text(text)

    def write_lock(self) -> None:
        self.write("flake.lock", json.dumps({"nodes": self.nodes, "root": "root", "version": 7}))

    def write_policy(self, document: dict) -> None:
        self.write("cairn-policy/generated/cairn-policy.json", json.dumps(document))

    def write_manifest(self, dependencies: str, features: str = 'component-rpc = ["dep:wasmtime-rpc"]\n') -> None:
        self.write(
            "Cargo.toml",
            f"[features]\n{features}\n[dependencies]\n{dependencies}"
            'wasmtime = "49.0.5"\n'
            'wasmtime-rpc = { package = "wasmtime", version = "=33.0.0", optional = true }\n',
        )

    def write_plan(self, name: str, crates: list[str]) -> None:
        registry = "registry+https://github.com/rust-lang/crates.io-index#"
        self.write(name, json.dumps({"crates": {registry + crate: {} for crate in crates}}))

    def run_guard(self) -> tuple[int, str]:
        stderr = io.StringIO()
        with contextlib.redirect_stderr(stderr):
            status = guard.main(["--root", str(self.root)])
        return status, stderr.getvalue()

    def test_single_reviewed_pins_and_reviewed_policy_hashes_pass(self):
        self.assertEqual(self.run_guard(), (0, ""))

    def test_octet_split_across_current_and_legacy_repository_names_is_rejected(self):
        self.nodes["slotcar"] = github_node("slotcar", OTHER)
        self.write_lock()
        status, output = self.run_guard()
        self.assertEqual(status, 1)
        self.assertIn(f"octet is pinned at 2 revisions: {OCTET}", output)
        self.assertIn(f"{OTHER} (flake.lock node slotcar)", output)

    def test_cargo_chaoscontrol_revision_differing_from_the_flake_is_rejected(self):
        self.write_manifest(f'chaoscontrol-snapshot-descriptor = {{ git = "https://github.com/brittonr/chaoscontrol.git", rev = "{OTHER}" }}\n')
        status, output = self.run_guard()
        self.assertEqual(status, 1)
        self.assertIn("Cargo.toml dependency chaoscontrol-snapshot-descriptor", output)

    def test_second_cairn_flake_url_is_rejected_with_its_line(self):
        self.write("flake.nix", f'{{ inputs.cairn-src.url = "github:OnixResearch/cairn/{OTHER}"; }}\n')
        status, output = self.run_guard()
        self.assertEqual(status, 1)
        self.assertIn(f"{OTHER} (flake.nix:1)", output)

    def test_placeholder_policy_hash_is_rejected(self):
        self.write_policy(policy([PLACEHOLDER], [FUNCTION_DIGEST]))
        status, output = self.run_guard()
        self.assertEqual(status, 1)
        self.assertIn(f"stack_provenance_gate accepts {PLACEHOLDER}", output)
        self.assertIn("placeholder digest at $.stack_provenance_gate.accepted_valence_policy_hashes[0]", output)

    def test_policy_hash_of_the_other_evidence_kind_is_rejected(self):
        self.write_policy(policy([FUNCTION_DIGEST], [FUNCTION_DIGEST]))
        status, output = self.run_guard()
        self.assertEqual(status, 1)
        self.assertIn("which is no stack-provenance export digest", output)

    def test_empty_accepted_hashes_are_rejected(self):
        self.write_policy(policy([STACK_DIGEST], []))
        status, output = self.run_guard()
        self.assertEqual(status, 1)
        self.assertIn("function_address_gate accepts no reviewed Valence policy hash", output)

    def test_stale_backup_anywhere_is_rejected(self):
        self.write("cairn-policy/generated/cairn-policy.json.stale-bak", "{}")
        status, output = self.run_guard()
        self.assertEqual(status, 1)
        self.assertIn("cairn-policy/generated/cairn-policy.json.stale-bak: stale backup file", output)

    def test_missing_lock_fails_closed(self):
        (self.root / "flake.lock").unlink()
        status, output = self.run_guard()
        self.assertEqual(status, 2)
        self.assertIn("cannot read flake.lock", output)

    def test_release_plan_carrying_a_second_wasmtime_cohort_is_rejected(self):
        self.write_plan("build-plan.json", ["wasmtime@49.0.5", "wasmtime@33.0.0"])
        status, output = self.run_guard()
        self.assertEqual(status, 1)
        self.assertIn("build-plan.json carries Wasmtime 33.0.0, not the manifest-selected 49.0.5", output)

    def test_second_wasmtime_cohort_outside_the_component_rpc_feature_is_rejected(self):
        self.write_manifest("", features='component-rpc = []\nspacewasm-pilot = ["dep:wasmtime-rpc"]\n')
        status, output = self.run_guard()
        self.assertEqual(status, 1)
        self.assertIn("wasmtime-rpc is a second Wasmtime cohort outside the optional component-rpc feature", output)


if __name__ == "__main__":
    unittest.main()
