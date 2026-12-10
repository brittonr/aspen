# Dated correction to the 2026-08-10 runtime-spine direct-repair manifests under code-backed coverage.
# The original manifests are preserved unchanged; the inherited-tracey-debt check reads this record alongside
# them. A withdrawn repair is no longer accepted coverage and must stay in the inherited debt baseline.
# r[impl molten.testing.traceability_code_backed_coverage]
let Withdrawal = {
  manifest | String,
  requirement_id | String,
  reason | String,
}
in
let Supersession = {
  manifest | String,
  requirement_id | String,
  verification_path | String,
  reason | String,
}
in
let ReturnedToDebt = {
  requirement_id | String,
  reason | String,
}
in
let Corrections = {
  schema | String,
  observed_date | String,
  base_revision | String,
  rule | String,
  withdrawn_repairs | Array Withdrawal,
  superseded_verifications | Array Supersession,
  returned_to_debt | Array ReturnedToDebt,
  non_claims | Array String,
}
in
let content_refs = "evidence/tracey/runtime-spine-content-refs-direct-repairs.json" in
let preserves_boundary = "evidence/tracey/runtime-spine-preserves-boundary-direct-repairs.json" in
let non_code = "evidence rests on docs/ Nickel fixtures, prose, flake.nix comments, or archived validation notes, which no longer discharge coverage" in
let validator_deleted = "the only compiled implementation and test, the dead crates/molten-core/src/preserves_profile.rs validator, was deleted during integration; the boundary is now enforced by the Nickel contract docs/preserves-boundary-profile/contracts.ncl, whose markers do not discharge coverage" in
let no_std_gate = "verified only by the molten-core-no-std flake check and scripts/check-molten-core-no-std-sources.sh; no compiled Rust test carries a verify marker, and flake/script markers do not discharge coverage" in
let corrections | Corrections = {
  schema = "molten.tracey-coverage-corrections.v1",
  observed_date = "2026-11-26",
  base_revision = "bfb7a7f4a1d19bc81a11624d019e7c183d5fdadc",
  rule = "coverage requires impl and verify markers in compiled src/, crates/, or tests/ Rust sources reachable from a workspace target",
  withdrawn_repairs = [
    {
      manifest = content_refs,
      requirement_id = "molten.runtime_spine.canonical_content_refs.cleanup_tests",
      reason = "implementation and verification markers exist only as flake.nix shell comments",
    },
    { manifest = preserves_boundary, requirement_id = "molten.runtime_spine.preserves_boundary_profile.contract", reason = non_code },
    { manifest = preserves_boundary, requirement_id = "molten.runtime_spine.preserves_boundary_profile.docs", reason = non_code },
    { manifest = preserves_boundary, requirement_id = "molten.runtime_spine.preserves_boundary_profile.docs.non_claims", reason = non_code },
    { manifest = preserves_boundary, requirement_id = "molten.runtime_spine.preserves_boundary_profile.final_validation", reason = non_code },
    { manifest = preserves_boundary, requirement_id = "molten.runtime_spine.preserves_boundary_profile.final_validation.fixtures", reason = non_code },
    { manifest = preserves_boundary, requirement_id = "molten.runtime_spine.preserves_boundary_profile.fixtures.negative", reason = non_code },
    { manifest = preserves_boundary, requirement_id = "molten.runtime_spine.preserves_boundary_profile.fixtures.positive", reason = non_code },
    { manifest = preserves_boundary, requirement_id = "molten.runtime_spine.preserves_boundary_profile.validation", reason = validator_deleted },
    { manifest = preserves_boundary, requirement_id = "molten.runtime_spine.preserves_boundary_profile.validation.core_coupling", reason = validator_deleted },
  ],
  superseded_verifications = [
    {
      manifest = content_refs,
      requirement_id = "molten.runtime_spine.canonical_content_refs.migration",
      verification_path = "crates/molten-protocol-session-core/src/tests/rules.rs",
      reason = "withdrawn here at first because only a flake.nix shell comment verified it; extracting the protocol-session kernel added a compiled verify marker on the shared content-ref parser test, which replaces the manifest's flake.nix verification path",
    },
  ],
  returned_to_debt = [
    {
      requirement_id = "molten.project.molten_core_no_std",
      reason = "implementation marker in crates/molten-core/src/lib.rs, but %{no_std_gate}",
    },
    { requirement_id = "molten.testing.molten_core_no_std_ci_gate", reason = no_std_gate },
    {
      requirement_id = "molten.testing.traceability_code_backed_coverage",
      reason = "the inherited-debt guard that implements this requirement is implemented and verified in tools/, which never discharges coverage; the inherited-tracey-debt flake check verifies it",
    },
    {
      requirement_id = "molten.evidence_gates.ci_octet_and_cairn_hermetic",
      reason = "accepted when close-ci-verification-blind-spots was archived; implemented and verified by scripts/ci-coverage.py, scripts/test_ci_coverage.py and the octet-workspace and cairn-validate-strict flake checks, whose markers do not discharge coverage",
    },
    {
      requirement_id = "molten.testing.ci_workspace_member_coverage",
      reason = "accepted when close-ci-verification-blind-spots was archived; implemented and verified by the nextest profiles, scripts/ci-coverage.py nextest-scope and junit-members, and the nextest-config and nextest flake checks, whose markers do not discharge coverage",
    },
    {
      requirement_id = "molten.testing.feature_and_ignore_ci_accounting",
      reason = "accepted when close-ci-verification-blind-spots was archived; implemented and verified by scripts/ci-coverage.py, nix/feature-matrix.nix and the feature-matrix and ci-coverage-audit flake checks, whose markers do not discharge coverage",
    },
    {
      requirement_id = "molten.testing.molten_core_hegel_properties",
      reason = "accepted when close-ci-verification-blind-spots was archived; the compiled Hegel suite carries the verify marker, but the presence audit that implements the requirement is scripts/ci-coverage.py hegel-coverage, whose markers do not discharge coverage",
    },
    {
      requirement_id = "molten.consensus.production_raft_formal_model",
      reason = "accepted when align-formal-models-architecture-and-governance-toolchains was archived; implemented by the AspenRaft TLA+ specifications in verification/tla/ and verified by the production-raft-model flake check (nix/production-raft-model.nix: exhaustive baselines and single-guard mutants), and neither TLA+ sources, docs nor flake checks discharge coverage; no compiled Rust test model-checks production Raft",
    },
    {
      requirement_id = "molten.project.real_module_encapsulation",
      reason = "accepted when align-formal-models-architecture-and-governance-toolchains was archived; the config-only embed rule is implemented and verified by scripts/check-docs-embeds.py, scripts/test_check_docs_embeds.py and the docs-embed-hygiene flake check, and the shard conversions carry no requirement marker, so no compiled Rust source carries its impl and verify markers",
    },
    {
      requirement_id = "molten.project.unified_governance_pins_and_defect_tracking",
      reason = "accepted when align-formal-models-architecture-and-governance-toolchains was archived; implemented and verified by scripts/check-governance-pins.py, scripts/test_check_governance_pins.py and the governance-pins flake check, whose markers do not discharge coverage",
    },
    {
      requirement_id = "molten.testing.live_reliability_cohort",
      reason = "accepted when add-live-consensus-reliability-adapter was archived; the immutable ChaosControl and OnixOS pins and the molten.live-cohort.v1 manifest are implemented in flake.nix and nix/live-reliability/campaign.nix and exercised only by the disposable live campaigns, so no compiled Rust source carries any marker for it",
    },
    {
      requirement_id = "molten.testing.live_reliability_validation",
      reason = "accepted when add-live-consensus-reliability-adapter was archived; it requires the positive and negative test suite itself, so the public-client, fixture and importer tests carry compiled verify markers, but no compiled source carries an impl marker for it",
    },
    {
      requirement_id = "molten.testing.chaoscontrol_smr_validation",
      reason = "accepted when add-chaoscontrol-consensus-conformance was archived; it requires the positive and negative test suite itself, so the fault and guest-bundle tests carry compiled verify markers, but no compiled source carries an impl marker for it",
    },
    {
      requirement_id = "molten.component_rpc.async_scope",
      reason = "Wasmtime 33 component-rpc pilot was retired in defragment-monolith-deps-and-build-rail; requirement transfers to any future versioned Wasmtime 49 component RPC profile",
    },
    {
      requirement_id = "molten.component_rpc.bridge",
      reason = "Wasmtime 33 component-rpc pilot was retired in defragment-monolith-deps-and-build-rail; requirement transfers to any future versioned Wasmtime 49 component RPC profile",
    },
    {
      requirement_id = "molten.component_rpc.nonclaims",
      reason = "Wasmtime 33 component-rpc pilot was retired in defragment-monolith-deps-and-build-rail; requirement transfers to any future versioned Wasmtime 49 component RPC profile",
    },
    {
      requirement_id = "molten.component_rpc.telemetry",
      reason = "Wasmtime 33 component-rpc-telemetry pilot was retired in defragment-monolith-deps-and-build-rail; requirement transfers to any future versioned Wasmtime 49 component RPC profile",
    },
  ],
  non_claims = [
    "original-manifests-rewritten",
    "withdrawn-requirements-unimplemented",
    "complete-runtime-spine-coverage",
    "release-readiness",
  ],
}
in
corrections
