#!/usr/bin/env python3
"""Positive and negative checks for scripts/ci-coverage.py (no network, temporary fixtures only).

r[verify molten.testing.ci_workspace_member_coverage]
r[verify molten.testing.feature_and_ignore_ci_accounting]
r[verify molten.testing.molten_core_hegel_properties]
r[verify molten.evidence_gates.ci_octet_and_cairn_hermetic]
"""
import contextlib
import importlib.util
import io
import json
import sys
import tempfile
import textwrap
import unittest
from pathlib import Path

sys.dont_write_bytecode = True
SCRIPT = Path(__file__).with_name("ci-coverage.py")
SPEC = importlib.util.spec_from_file_location("ci_coverage", SCRIPT)
coverage = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(coverage)

MEMBERS = ("molten", "molten-core")
FULL_FILTER = "package(molten) | package(molten-core)"
SUMMARY_HEADER = "--- octet summary ---\nFindings: {total}\n\nIndex:\n"
EVIDENCE = "python3 scripts/ci-coverage.py ignored-rail-evidence --rail nix:{rail} --log run.txt"
FLAKE = f"""\
{{
  checks = {{
    some-rail = run ''
      "$binary" --ignored selected_case | tee run.txt
      {EVIDENCE.format(rail="some-rail")}
    '';
    other-rail = run "stale_case";
    aliased-rail = aliasedRail;
  }};
  aliasedRail = import ./nix/aliased.nix {{ inherit pkgs; }};
  unused = "never_run_case";
}}
"""
RESULT_OK = "test result: ok. {passed} passed; 0 failed; {ignored} ignored; 0 measured; 0 filtered out"


def write(root: Path, relative: str, text: str) -> None:
    path = root / relative
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(textwrap.dedent(text))


def run(*argv: str) -> tuple[int, list[str]]:
    stderr = io.StringIO()
    with contextlib.redirect_stderr(stderr), contextlib.redirect_stdout(io.StringIO()):
        status = coverage.main(list(argv))
    return status, stderr.getvalue().splitlines()


class Fixture(unittest.TestCase):
    def setUp(self) -> None:
        self.directory = tempfile.TemporaryDirectory()
        self.root = Path(self.directory.name)
        write(
            self.root,
            "Cargo.toml",
            '[workspace]\nmembers = [".", "crates/molten-core"]\n'
            '[workspace.metadata.octet]\ndefault_scope = ["-p", "molten", "-p", "molten-core"]\n'
            '[package]\nname = "molten"\n',
        )
        write(self.root, "crates/molten-core/Cargo.toml", '[package]\nname = "molten-core"\n')
        (self.root / "flake.nix").write_text(FLAKE)

    def tearDown(self) -> None:
        self.directory.cleanup()

    def nextest(self, ci: str, deterministic: str) -> None:
        write(
            self.root,
            ".config/nextest.toml",
            f"[profile.ci]\ndefault-filter = '{ci}'\n[profile.deterministic]\ndefault-filter = '({deterministic}) & not test(/vm/)'\n",
        )


class NextestScopeTests(Fixture):
    def test_every_member_selected_passes(self):
        self.nextest(FULL_FILTER, FULL_FILTER)
        self.assertEqual(run("--root", str(self.root), "nextest-scope"), (0, []))

    def test_dropped_member_is_reported_per_profile(self):
        self.nextest("package(molten)", FULL_FILTER)
        self.assertEqual(
            run("--root", str(self.root), "nextest-scope"), (1, ["nextest-profile-missing-member:ci:molten-core"])
        )

    def test_all_filter_selects_every_member_including_globbed_ones(self):
        write(self.root, "Cargo.toml", '[workspace]\nmembers = [".", "crates/molten-*"]\n[package]\nname = "molten"\n')
        write(self.root, "crates/molten-planted-core/Cargo.toml", '[package]\nname = "molten-planted-core"\n')
        self.assertEqual(coverage.workspace_members(self.root), ["molten", "molten-core", "molten-planted-core"])
        self.nextest("all()", "all()")
        self.assertEqual(run("--root", str(self.root), "nextest-scope"), (0, []))

    def test_prefixed_glob_skips_non_matching_directory_without_manifest(self):
        write(self.root, "Cargo.toml", '[workspace]\nmembers = [".", "crates/molten-*"]\n[package]\nname = "molten"\n')
        (self.root / "crates/aspen-stray/tests/ui").mkdir(parents=True)
        self.assertEqual(coverage.workspace_members(self.root), ["molten", "molten-core"])
        self.nextest("all()", "all()")
        self.assertEqual(run("--root", str(self.root), "nextest-scope"), (0, []))

    def test_planted_exclusion_from_all_is_reported(self):
        self.nextest("all() & not package(molten-core)", "all() - package(=molten-core)")
        self.assertEqual(
            run("--root", str(self.root), "nextest-scope"),
            (
                1,
                [
                    "nextest-profile-missing-member:ci:molten-core",
                    "nextest-profile-missing-member:deterministic:molten-core",
                ],
            ),
        )

    def test_empty_selection_reports_every_member(self):
        self.nextest("none() | test(/x/) & none()", FULL_FILTER)
        self.assertEqual(
            run("--root", str(self.root), "nextest-scope"),
            (1, ["nextest-profile-missing-member:ci:molten", "nextest-profile-missing-member:ci:molten-core"]),
        )

    def test_unsupported_or_malformed_filter_fails_closed(self):
        self.nextest("all() & kind(lib)", "(all()")
        self.assertEqual(
            run("--root", str(self.root), "nextest-scope"),
            (1, ["nextest-profile-unsupported-filter:ci", "nextest-profile-unsupported-filter:deterministic"]),
        )


# r[verify molten.project.explicit_cargo_release_overflow]
class ReleaseOverflowTests(Fixture):
    def with_release_settings(self, settings: str) -> tuple[int, list[str]]:
        manifest = self.root / "Cargo.toml"
        manifest.write_text(manifest.read_text() + "\n[profile.release.package]\n" + settings)
        return run("--root", str(self.root), "release-overflow")

    def test_every_member_is_explicitly_enabled(self):
        result = self.with_release_settings(
            'molten = { overflow-checks = true }\nmolten-core = { overflow-checks = true }\n'
        )
        self.assertEqual(result, (0, []))

    def test_wildcard_does_not_cover_disabled_or_missing_member(self):
        result = self.with_release_settings(
            '"*" = { overflow-checks = true }\nmolten-core = { overflow-checks = false }\n'
        )
        self.assertEqual(result, (1, ["release-overflow-not-enabled:molten", "release-overflow-not-enabled:molten-core"]))


class JunitMemberTests(Fixture):
    def junit(self, suites: dict[str, str]) -> Path:
        cases = "".join(f'<testsuite name="{name}">{body}</testsuite>' for name, body in suites.items())
        path = self.root / "junit.xml"
        path.write_text(f"<testsuites>{cases}</testsuites>")
        return path

    def members(self, junit: Path) -> tuple[int, list[str]]:
        return run("junit-members", "--junit", str(junit), "--member", "molten", "--member", "molten-core")

    def test_members_with_executed_tests_pass(self):
        ran = '<testcase name="t"/>'
        junit = self.junit({"molten::nix-test/0/a": ran * 2, "molten-core::nix-test/0/b": ran})
        self.assertEqual(self.members(junit), (0, []))

    def test_member_without_executed_tests_denies(self):
        junit = self.junit({"molten::nix-test/0/a": '<testcase name="t"/>', "molten-core::nix-test/0/b": ""})
        self.assertEqual(self.members(junit), (1, ["workspace-member-executed-no-tests:molten-core"]))

    def test_member_with_only_skipped_tests_denies(self):
        skipped = '<testcase name="t"><skipped/></testcase>'
        junit = self.junit({"molten::nix-test/0/a": '<testcase name="t"/>', "molten-core::nix-test/0/b": skipped * 3})
        self.assertEqual(self.members(junit), (1, ["workspace-member-executed-no-tests:molten-core"]))

    def test_nested_cases_do_not_credit_parent_member(self):
        child = '<testsuite name="molten-core::child"><testcase name="ran"/></testsuite>'
        junit = self.junit({"molten::wrapper": f"<testsuites>{child}</testsuites>"})
        self.assertEqual(self.members(junit), (1, ["workspace-member-executed-no-tests:molten"]))


class IgnoredTestAuditTests(Fixture):
    def source(self, attribute: str) -> None:
        write(self.root, "src/lib.rs", f"#[test]\n{attribute}\nfn selected_case() {{}}\n")

    def inventory(self, **entry: str) -> None:
        fields = {"path": "src/lib.rs", "test": "selected_case", **entry}
        body = "".join(f'{key} = "{value}"\n' for key, value in fields.items())
        write(self.root, "config/testing/ignored-tests.toml", f"[[test]]\n{body}")

    def railed(self, rail: str, selector: str = "selected_case") -> None:
        self.source('#[ignore = "needs tools"]')
        self.inventory(category="pinned-host-tools", disposition="rail", rail=rail, selector=selector, prerequisite="t")

    def audit(self) -> tuple[int, list[str]]:
        return run("--root", str(self.root), "ignored-tests")

    def test_railed_same_host_test_passes(self):
        self.railed("nix:some-rail")
        self.assertEqual(self.audit(), (0, []))

    def test_aliased_rail_resolves_its_imported_file(self):
        write(self.root, "nix/aliased.nix", f"run ''\n  binary --ignored selected_case\n  {EVIDENCE.format(rail='aliased-rail')}\n''\n")
        self.railed("nix:aliased-rail")
        self.assertEqual(self.audit(), (0, []))

    def test_environment_blocked_test_passes(self):
        self.source('#[ignore = "needs device"]')
        self.inventory(category="nvme-device", disposition="environment-blocked", prerequisite="physical NVMe")
        self.assertEqual(self.audit(), (0, []))

    def test_two_host_lan_test_is_environment_blocked_never_a_same_host_rail(self):
        self.source('#[ignore = "needs two hosts"]')
        self.inventory(category="two-host-lan", disposition="environment-blocked", prerequisite="two LAN hosts")
        self.assertEqual(self.audit(), (0, []))
        self.inventory(category="two-host-lan", disposition="rail", rail="nix:some-rail", selector="selected_case", prerequisite="x")
        self.assertEqual(
            self.audit(), (1, ["ignored-test-disposition-not-allowed:src/lib.rs::selected_case:two-host-lan:rail"])
        )

    def test_unlisted_and_unjustified_ignored_test_denies(self):
        self.source("#[ignore]")
        write(self.root, "config/testing/ignored-tests.toml", "")
        self.assertEqual(
            self.audit(),
            (1, ["ignored-test-without-reason:src/lib.rs::selected_case", "ignored-test-unaccounted:src/lib.rs::selected_case"]),
        )

    def test_same_host_test_cannot_be_marked_environment_blocked(self):
        self.source('#[ignore = "needs tools"]')
        self.inventory(category="pinned-host-tools", disposition="environment-blocked", prerequisite="tools")
        self.assertEqual(
            self.audit(),
            (1, ["ignored-test-disposition-not-allowed:src/lib.rs::selected_case:pinned-host-tools:environment-blocked"]),
        )

    def test_missing_rail_and_unselected_test_deny(self):
        self.railed("nix:absent-rail")
        self.assertEqual(self.audit(), (1, ["ignored-test-rail-missing:src/lib.rs::selected_case:nix:absent-rail"]))
        self.railed("nix:some-rail", "other_case")
        self.assertEqual(
            self.audit(), (1, ["ignored-test-rail-does-not-select:src/lib.rs::selected_case:nix:some-rail:other_case"])
        )

    def test_stale_selector_left_in_another_rail_or_constant_denies(self):
        # The selector text survives elsewhere in flake.nix, but the named rail no longer selects it.
        self.railed("nix:some-rail", "never_run_case")
        self.assertEqual(
            self.audit(),
            (1, ["ignored-test-rail-does-not-select:src/lib.rs::selected_case:nix:some-rail:never_run_case"]),
        )

    def test_rail_without_execution_evidence_denies(self):
        self.railed("nix:other-rail", "stale_case")
        self.assertEqual(self.audit(), (1, ["ignored-test-rail-without-evidence:src/lib.rs::selected_case:nix:other-rail"]))

    def test_workflow_rail_must_pass_selector_to_an_ignored_test_command(self):
        workflow = ".github/workflows/live.yml"
        write(self.root, workflow, "run: |\n  cargo test --locked -p molten --lib selected_case -- --ignored\n")
        self.railed("workflow:live.yml")
        self.assertEqual(self.audit(), (0, []))
        write(self.root, workflow, "run: |\n  echo selected_case\n  cargo test --locked -p molten --lib other -- --ignored\n")
        self.assertEqual(
            self.audit(), (1, ["ignored-test-rail-does-not-select:src/lib.rs::selected_case:workflow:live.yml:selected_case"])
        )

    def test_stale_entry_and_unknown_category_deny(self):
        self.source("")
        self.inventory(category="unknown", disposition="rail", prerequisite="x")
        self.assertEqual(self.audit(), (1, ["ignored-inventory-stale:src/lib.rs::selected_case"]))
        self.source('#[ignore = "x"]')
        self.assertEqual(self.audit(), (1, ["ignored-test-unknown-category:src/lib.rs::selected_case:unknown"]))


class IgnoredRailEvidenceTests(Fixture):
    def setUp(self) -> None:
        super().setUp()
        body = 'path = "src/lib.rs"\ntest = "selected_case"\ndisposition = "rail"\nrail = "nix:some-rail"\nselector = "selected_case"\n'
        write(self.root, "config/testing/ignored-tests.toml", f"[[test]]\n{body}")

    def evidence(self, log: str, rail: str = "nix:some-rail") -> tuple[int, list[str]]:
        path = self.root / "run.txt"
        path.write_text(log)
        return run("--root", str(self.root), "ignored-rail-evidence", "--rail", rail, "--log", str(path))

    def test_passed_test_in_rail_output_passes(self):
        self.assertEqual(self.evidence("running 1 test\ntest module::selected_case ... ok\n"), (0, []))

    def test_nocapture_output_between_name_and_status_passes(self):
        self.assertEqual(self.evidence("test module::selected_case ... consumer log line\nmore output\nok\n"), (0, []))

    def test_stale_selector_that_the_rail_no_longer_runs_denies(self):
        denied = (1, ["ignored-rail-test-not-passed:nix:some-rail:src/lib.rs::selected_case"])
        self.assertEqual(self.evidence("test module::other_case ... ok\n"), denied)
        self.assertEqual(self.evidence("test module::selected_case ... FAILED\n"), denied)
        self.assertEqual(self.evidence("test module::selected_case ... ignored\n"), denied)

    def test_rail_without_inventory_entries_denies(self):
        self.assertEqual(self.evidence("", "nix:other-rail"), (1, ["ignored-rail-has-no-entries:nix:other-rail"]))


class FeatureTestsTests(Fixture):
    """`feature-tests` against shell stand-ins for libtest binaries."""

    def binary(self, relative: str, listed: list[str], output: str, status: int = 0) -> str:
        path = self.root / relative
        path.parent.mkdir(parents=True, exist_ok=True)
        listing = "".join(f"{name}: test\\n" for name in listed)
        path.write_text(
            "#!/bin/sh\n"
            f'if [ "$1" = "--list" ]; then printf "{listing}"; exit 0; fi\n'
            f'printf "%s\\n" "$*" > "{path}.args"\n'
            f"printf '%s\\n' '{output}'\n"
            f"exit {status}\n"
        )
        path.chmod(0o755)
        return str(path)

    def build(self, union: dict[tuple[str, str], tuple[list[str], str, int]], static: dict[str, str]) -> None:
        targets = [{"name": "molten", "kind": ["lib"], "src_path": str(self.root / "src/lib.rs")}]
        write(self.root, "src/lib.rs", "")
        for name, gate in static.items():
            write(self.root, f"tests/{name}.rs", gate)
            targets.append({"name": name, "kind": ["test"], "src_path": str(self.root / f"tests/{name}.rs")})
        manifest = str(self.root / "Cargo.toml")
        package = {"name": "molten", "manifest_path": manifest, "targets": targets}
        (self.root / "metadata.json").write_text(json.dumps({"packages": [package]}))
        messages = []
        for (kind, name), (listed, output, status) in union.items():
            executable = self.binary(f"union/{kind}-{name}", listed, output, status)
            target = {"kind": [kind], "name": name}
            messages.append(
                {"reason": "compiler-artifact", "manifest_path": manifest, "target": target, "profile": {"test": True}, "executable": executable}
            )
        (self.root / "artifacts.json").write_text("".join(json.dumps(message) + "\n" for message in messages))
        self.binary("defaults/molten-0123456789", ["default_unit"], RESULT_OK.format(passed=1, ignored=0))
        self.binary("defaults/componentrpc", [], RESULT_OK.format(passed=0, ignored=0))

    def classify(self, *entries: str) -> None:
        write(self.root, "config/testing/feature-gated-targets.toml", "".join(f"[[target]]\n{entry}\n" for entry in entries))

    def features(self) -> tuple[int, list[str]]:
        return run(
            "--root", str(self.root), "feature-tests", "--metadata", str(self.root / "metadata.json"),
            "--artifacts", str(self.root / "artifacts.json"), "--default-binaries", str(self.root / "defaults"),
            "--out", str(self.root / "out"),
        )

    def standard(self, rpc_output: str, rpc_status: int = 0) -> None:
        lib = (["default_unit", "gated_unit"], RESULT_OK.format(passed=1, ignored=0), 0)
        self.build(
            {("lib", "molten"): lib, ("test", "componentrpc"): (["rpc_roundtrip"], rpc_output, rpc_status)},
            {"componentrpc": '#![cfg(feature = "component-rpc")]\n'},
        )

    def test_feature_gated_unit_and_integration_tests_run(self):
        self.classify()
        self.standard(RESULT_OK.format(passed=1, ignored=0))
        self.assertEqual(self.features(), (0, []))
        self.assertEqual((self.root / "union/lib-molten.args").read_text(), "--exact gated_unit\n")
        self.assertEqual((self.root / "union/test-componentrpc.args").read_text(), "--exact rpc_roundtrip\n")

    def test_failing_feature_gated_integration_assertion_denies(self):
        self.classify()
        self.standard("test rpc_roundtrip ... FAILED\ntest result: FAILED. 0 passed; 1 failed; 0 ignored;", 101)
        self.assertEqual(self.features(), (1, ["feature-gated-tests-failed:test:componentrpc"]))

    def test_gated_target_that_executes_nothing_denies_unless_classified(self):
        self.classify()
        self.standard(RESULT_OK.format(passed=0, ignored=1))
        self.assertEqual(self.features(), (1, ["feature-gated-target-executed-no-tests:test:componentrpc"]))
        self.classify('target = "test:componentrpc"\ndisposition = "ignored-inventory"\nreason = "runs on its rail"')
        self.assertEqual(self.features(), (0, []))

    def test_environment_blocked_target_is_recorded_without_running(self):
        self.classify('target = "test:componentrpc"\ndisposition = "environment-blocked"\nreason = "needs a device"')
        self.standard("test result: FAILED. 0 passed; 1 failed; 0 ignored;", 101)
        self.assertEqual(self.features(), (0, []))
        self.assertFalse((self.root / "union/test-componentrpc.args").exists())

    def test_unbuilt_gated_target_and_stale_classification_deny(self):
        self.classify('target = "test:gone"\ndisposition = "ignored-inventory"\nreason = "x"')
        lib = (["default_unit", "gated_unit"], RESULT_OK.format(passed=1, ignored=0), 0)
        self.build({("lib", "molten"): lib}, {"needs_feature": '#![cfg(feature = "x")]\n'})
        self.assertEqual(
            self.features(),
            (1, ["feature-gated-target-not-built:test:needs_feature", "feature-gated-classification-stale:test:gone"]),
        )

    def test_classification_of_a_target_that_runs_tests_is_stale(self):
        self.classify('target = "test:componentrpc"\ndisposition = "ignored-inventory"\nreason = "x"')
        self.standard(RESULT_OK.format(passed=1, ignored=0))
        self.assertEqual(self.features(), (1, ["feature-gated-classification-stale:test:componentrpc"]))


class HegelCoverageTests(Fixture):
    def property(self, attribute: str) -> None:
        write(self.root, "crates/molten-core/tests/p.rs", f"{attribute}\nfn hegel_law(tc: hegel::TestCase) {{}}\n")

    def junit(self, body: str) -> Path:
        path = self.root / "junit.xml"
        path.write_text(f'<testsuites><testsuite name="molten-core::nix-test/0/p">{body}</testsuite></testsuites>')
        return path

    def test_declared_and_executed_property_passes(self):
        self.property("#[hegel::test(test_cases = 4)]")
        junit = self.junit('<testcase name="p::hegel_law"/>')
        self.assertEqual(run("--root", str(self.root), "hegel-coverage", "--junit", str(junit)), (0, []))

    def test_zero_properties_fail_closed(self):
        self.property("#[test]")
        self.assertEqual(
            run("--root", str(self.root), "hegel-coverage"), (1, ["hegel-properties-missing:crates/molten-core"])
        )

    def test_unexecuted_and_failed_properties_deny(self):
        self.property("#[hegel::test]")
        junit = self.junit("")
        self.assertEqual(
            run("--root", str(self.root), "hegel-coverage", "--junit", str(junit)),
            (1, ["hegel-property-not-executed:hegel_law"]),
        )
        junit = self.junit('<testcase name="p::hegel_law"><failure/></testcase>')
        self.assertEqual(
            run("--root", str(self.root), "hegel-coverage", "--junit", str(junit)),
            (1, ["hegel-property-failed:hegel_law"]),
        )


SOURCE_A = "crates/molten-core/src/a.rs"
CODEC = "crates/molten-core/src/codec.rs"


class OctetCleanTests(Fixture):
    SCOPE = "molten,molten-core"

    def default_scope(self, scope: str) -> None:
        write(
            self.root,
            "Cargo.toml",
            '[workspace]\nmembers = [".", "crates/molten-core"]\n'
            f"[workspace.metadata.octet]\ndefault_scope = [{scope}]\n"
            '[package]\nname = "molten"\n',
        )

    def artifacts(
        self,
        findings: list[tuple[str, str, str, int]],
        command: str = "cargo octet check -p molten -p molten-core",
        classification: str = "success",
        total: int | None = None,
    ) -> Path:
        directory = self.root / "octet"
        directory.mkdir(exist_ok=True)
        index = "".join(
            f"  F{number}  {lint}  {crate}  {file}:{line}\n" for number, (lint, crate, file, line) in enumerate(findings, 1)
        )
        # Real summaries close the index with a `---` rule.
        (directory / "summary.txt").write_text(SUMMARY_HEADER.format(total=len(findings)) + index + "---\n")
        status = {
            "total_findings": len(findings) if total is None else total,
            "cargo_process_exit": {"classification": classification},
        }
        (directory / "status.json").write_text(json.dumps(status))
        (directory / "command.txt").write_text(command + " --artifact-dir out\n")
        return directory

    def check(self, artifacts: Path, scope: str = SCOPE) -> tuple[int, list[str]]:
        return run("--root", str(self.root), "octet-clean", "--artifacts", str(artifacts), "--scope", scope)

    def test_clean_run_over_every_member_passes(self):
        self.assertEqual(self.check(self.artifacts([])), (0, []))

    def test_any_finding_in_any_member_denies(self):
        artifacts = self.artifacts([("no_unwrap", "molten_core", SOURCE_A, 3), ("bool_naming", "molten", "src/lib.rs", 7)])
        self.assertEqual(
            self.check(artifacts),
            (1, [f"octet-finding:molten_core:{SOURCE_A}:3:no_unwrap", "octet-finding:molten:src/lib.rs:7:bool_naming"]),
        )

    def test_planted_violation_is_the_only_diagnostic(self):
        # `checks.octet-workspace` plants one molten-core violation and requires exactly this diagnostic.
        planted = self.artifacts([("no_unwrap", "molten_core", CODEC, 12)], "cargo octet check -p molten-core")
        self.assertEqual(self.check(planted, "molten-core"), (1, [f"octet-finding:molten_core:{CODEC}:12:no_unwrap"]))

    def test_narrowed_run_scope_denies(self):
        narrowed = self.artifacts([], "cargo octet check -p molten")
        self.assertEqual(self.check(narrowed), (1, ["octet-scope-missing-member:molten-core"]))

    def test_member_outside_default_scope_denies(self):
        self.default_scope('"-p", "molten"')
        self.assertEqual(self.check(self.artifacts([])), (1, ["octet-default-scope-missing-member:molten-core"]))
        self.default_scope('"--package", "molten", "-p", "molten-core"')
        self.assertEqual(self.check(self.artifacts([])), (0, []))

    def test_failed_cargo_and_incomplete_index_deny(self):
        self.assertEqual(self.check(self.artifacts([], classification="failure")), (1, ["octet-cargo-process-failed"]))
        incomplete = self.artifacts([("no_unwrap", "molten_core", SOURCE_A, 3)], total=2)
        self.assertEqual(
            self.check(incomplete),
            (1, ["octet-index-incomplete:2!=1", f"octet-finding:molten_core:{SOURCE_A}:3:no_unwrap"]),
        )

    def test_unparsed_index_line_fails(self):
        artifacts = self.artifacts([])
        (artifacts / "summary.txt").write_text(SUMMARY_HEADER.format(total=1) + "  F1 malformed\n---\n")
        with self.assertRaises(ValueError):
            self.check(artifacts)


class ForbiddenSuppressionsTests(Fixture):
    def check(self, *extra: str) -> tuple[int, list[str]]:
        return run("--root", str(self.root), "forbidden-suppressions", *extra)

    def test_forbidden_list_is_sorted_and_clean_fixture_passes(self):
        self.assertEqual(coverage.FORBIDDEN_SUPPRESSIONS, tuple(sorted(coverage.FORBIDDEN_SUPPRESSIONS)))
        self.assertGreater(len(coverage.FORBIDDEN_SUPPRESSIONS), 0)
        write(self.root, "src/lib.rs", "#![allow(dead_code)]\npub fn clean() -> u32 { 1 }\n")
        write(self.root, "crates/molten-core/src/lib.rs", "#[allow(unused_variables)]\npub fn core_fn() {}\n")
        write(self.root, "tests/smoke.rs", "#[test]\nfn ok() {}\n")
        self.assertEqual(self.check(), (0, []))

    def test_single_line_allow_denies(self):
        write(
            self.root,
            "src/lib.rs",
            "#[allow(tigerstyle::sentinel_fallback)]\npub fn fallback() -> u32 { 0 }\n",
        )
        self.assertEqual(self.check(), (1, ["forbidden-suppression:src/lib.rs:1:sentinel_fallback"]))

    def test_multiline_inner_allow_with_reason_denies(self):
        write(
            self.root,
            "crates/molten-core/src/lib.rs",
            """\
            #![allow(
                tigerstyle::ignored_result,
                reason = "excuse"
            )]
            pub fn f() {}
            """,
        )
        self.assertEqual(
            self.check(), (1, ["forbidden-suppression:crates/molten-core/src/lib.rs:2:ignored_result"])
        )

    def test_expect_octet_prefix_and_bare_lint_names_deny(self):
        write(
            self.root,
            "src/lib.rs",
            """\
            #[expect(tigerstyle::no_panic)]
            pub fn a() {}
            #[allow(octet::catch_all_on_enum)]
            pub fn b() {}
            #[allow(raw_arithmetic_overflow)]
            pub fn c() {}
            #![expect(
                foreign_enum_catch_all,
                reason = "temporary"
            )]
            """,
        )
        self.assertEqual(
            self.check(),
            (
                1,
                [
                    "forbidden-suppression:src/lib.rs:1:no_panic",
                    "forbidden-suppression:src/lib.rs:3:catch_all_on_enum",
                    "forbidden-suppression:src/lib.rs:5:raw_arithmetic_overflow",
                    "forbidden-suppression:src/lib.rs:8:foreign_enum_catch_all",
                ],
            ),
        )

    def test_cfg_attr_and_multi_lint_attributes_deny(self):
        write(
            self.root,
            "tests/integration.rs",
            """\
            #[cfg_attr(test, allow(tigerstyle::ambient_env))]
            #[allow(dead_code, tigerstyle::unchecked_narrowing, reason = "still forbidden")]
            fn helper() {}
            """,
        )
        self.assertEqual(
            self.check(),
            (
                1,
                [
                    "forbidden-suppression:tests/integration.rs:1:ambient_env",
                    "forbidden-suppression:tests/integration.rs:2:unchecked_narrowing",
                ],
            ),
        )

    def test_comments_strings_and_char_literals_do_not_false_positive(self):
        write(
            self.root,
            "src/lib.rs",
            """\
            // #[allow(tigerstyle::no_panic)]
            /// #[expect(tigerstyle::sentinel_fallback)]
            /* outer /* inner #[allow(raw_arithmetic_overflow)] */ #[allow(tigerstyle::ignored_result)] */
            #[allow(dead_code, reason = "not #[allow(tigerstyle::no_panic)]")]
            pub fn literals<'a>(_x: &'a str) -> (&'static str, &'static str, char, char) {
                let s = "#[allow(tigerstyle::no_panic)]";
                let r = r#"#[expect(octet::catch_all_on_enum)]"#;
                let _b = br##"#[allow(tigerstyle::ambient_random)]"##;
                (s, r, '#', '"')
            }
            """,
        )
        self.assertEqual(self.check(), (0, []))

    def test_suppression_after_comments_strings_and_lifetimes_is_still_caught(self):
        write(
            self.root,
            "src/lib.rs",
            """\
            pub fn first<'a>(x: &'a str) -> char {
                let _s = "quote \\" #[allow(tigerstyle::no_panic)]";
                let _r = r#"#[allow(tigerstyle::no_panic)]"#;
                let _c = '"';
                let _h = '#';
                x.chars().next().unwrap_or('a')
            }
            /* nested /* comment */ still comment */
            #[allow(
                // comment mentioning tigerstyle::no_panic
                tigerstyle::numeric_units,
            )]
            pub fn second() {}
            """,
        )
        self.assertEqual(self.check(), (1, ["forbidden-suppression:src/lib.rs:11:numeric_units"]))

    def test_lint_flag_overrides_and_non_workspace_crates_are_ignored(self):
        write(self.root, "src/lib.rs", "#[allow(tigerstyle::ambient_clock)]\npub fn f() {}\n")
        write(self.root, "crates/aspen-stray/src/lib.rs", "#[allow(tigerstyle::no_panic)]\npub fn stray() {}\n")
        self.assertEqual(self.check(), (0, []))
        self.assertEqual(
            self.check("--lint", "tigerstyle::ambient_clock"),
            (1, ["forbidden-suppression:src/lib.rs:1:ambient_clock"]),
        )

    def test_no_unwrap_and_unbounded_collection_growth_banned_by_default(self):
        write(
            self.root,
            "src/lib.rs",
            "#[allow(tigerstyle::no_unwrap)]\n#[allow(tigerstyle::unbounded_collection_growth)]\npub fn f() {}\n",
        )
        self.assertEqual(
            self.check(),
            (
                1,
                [
                    "forbidden-suppression:src/lib.rs:1:no_unwrap",
                    "forbidden-suppression:src/lib.rs:2:unbounded_collection_growth",
                ],
            ),
        )

    def test_explicit_defaults_banned_by_default(self):
        write(
            self.root,
            "src/lib.rs",
            "#[allow(tigerstyle::explicit_defaults)]\npub fn f() {}\n",
        )
        self.assertEqual(
            self.check(),
            (1, ["forbidden-suppression:src/lib.rs:1:explicit_defaults"]),
        )

    def test_concrete_construction_in_core_banned_by_default(self):
        write(
            self.root,
            "src/lib.rs",
            "#[allow(tigerstyle::concrete_construction_in_core)]\npub fn f() {}\n",
        )
        self.assertEqual(
            self.check(),
            (1, ["forbidden-suppression:src/lib.rs:1:concrete_construction_in_core"]),
        )

    def test_wave5_tigerstyle_and_clippy_lints_banned_by_default(self):
        write(
            self.root,
            "src/lib.rs",
            (
                "#[allow(tigerstyle::bool_naming)]\n"
                "#[allow(tigerstyle::function_length)]\n"
                "#[allow(tigerstyle::renamed_imports)]\n"
                "#[allow(tigerstyle::too_many_parameters)]\n"
                "#[allow(clippy::large_enum_variant)]\n"
                "#[allow(clippy::owned_cow)]\n"
                "#[allow(clippy::too_many_arguments)]\n"
                "pub fn f() {}\n"
            ),
        )
        self.assertEqual(
            self.check(),
            (
                1,
                [
                    "forbidden-suppression:src/lib.rs:1:bool_naming",
                    "forbidden-suppression:src/lib.rs:2:function_length",
                    "forbidden-suppression:src/lib.rs:3:renamed_imports",
                    "forbidden-suppression:src/lib.rs:4:too_many_parameters",
                    "forbidden-suppression:src/lib.rs:5:large_enum_variant",
                    "forbidden-suppression:src/lib.rs:6:owned_cow",
                    "forbidden-suppression:src/lib.rs:7:too_many_arguments",
                ],
            ),
        )


class ForbidUnsafeTests(Fixture):
    def check(self) -> tuple[int, list[str]]:
        return run("--root", str(self.root), "forbid-unsafe")

    def test_exempt_set_and_crate_declaring_forbid_unsafe_pass(self):
        self.assertEqual(coverage.UNSAFE_FORBID_EXEMPT_CRATES, frozenset({"molten-spacewasm"}))
        write(
            self.root,
            "crates/molten-core/src/lib.rs",
            """\
            //! Pure core crate.
            #![cfg_attr(not(test), no_std)]
            #![forbid(unsafe_code)]
            pub fn ok() {}
            """,
        )
        self.assertEqual(self.check(), (0, []))
        write(
            self.root,
            "crates/molten-core/src/lib.rs",
            """\
            #![forbid(
                clippy::all,
                unsafe_code,
            )]
            pub fn ok() {}
            """,
        )
        self.assertEqual(self.check(), (0, []))

    def test_missing_forbid_unsafe_denies(self):
        write(self.root, "crates/molten-core/src/lib.rs", "pub fn missing() {}\n")
        self.assertEqual(
            self.check(),
            (1, ["forbid-unsafe-missing:molten-core:crates/molten-core/src/lib.rs"]),
        )

    def test_exempt_crate_is_allowed_without_crate_level_forbid(self):
        write(
            self.root,
            "Cargo.toml",
            '[workspace]\nmembers = [".", "crates/molten-*"]\n[package]\nname = "molten"\n',
        )
        write(self.root, "crates/molten-core/src/lib.rs", "#![forbid(unsafe_code)]\npub fn core_fn() {}\n")
        write(self.root, "crates/molten-spacewasm/Cargo.toml", '[package]\nname = "molten-spacewasm"\n')
        write(
            self.root,
            "crates/molten-spacewasm/src/lib.rs",
            "#[forbid(unsafe_code)]\npub mod admission;\npub mod allocation;\n",
        )
        self.assertEqual(self.check(), (0, []))

    def test_comments_strings_outer_cfg_and_nested_mod_do_not_satisfy(self):
        expected = (1, ["forbid-unsafe-missing:molten-core:crates/molten-core/src/lib.rs"])
        cases = (
            "// #![forbid(unsafe_code)]\n/* #![forbid(unsafe_code)] */\npub fn commented() {}\n",
            'pub const S: &str = "#![forbid(unsafe_code)]";\n',
            "#[forbid(unsafe_code)]\npub mod outer_only {}\n",
            "#![cfg_attr(not(test), forbid(unsafe_code))]\npub fn conditional() {}\n",
            "pub mod nested {\n    #![forbid(unsafe_code)]\n}\n",
        )
        for source in cases:
            with self.subTest(source=source):
                write(self.root, "crates/molten-core/src/lib.rs", source)
                self.assertEqual(self.check(), expected)

    def test_non_workspace_crates_and_root_crate_are_ignored(self):
        write(self.root, "src/lib.rs", "pub fn root_crate() {}\n")
        write(self.root, "crates/molten-core/src/lib.rs", "#![forbid(unsafe_code)]\npub fn ok() {}\n")
        write(self.root, "crates/aspen-stray/Cargo.toml", '[package]\nname = "aspen-stray"\n')
        write(self.root, "crates/aspen-stray/src/lib.rs", "pub fn stray() {}\n")
        self.assertEqual(self.check(), (0, []))


if __name__ == "__main__":
    unittest.main()
