# Typed metadata for the inherited Tracey debt baseline.
let InventoryObservation = {
  observed_date | String,
  revision | String,
  requirements | Number,
  uncovered | Number,
  note | String,
}
in
let BaselineMetadata = {
  schema | String,
  observed_date | String,
  baseline_origin_revision | String,
  requirement_root | String,
  coverage_roots | Array String,
  cross_reference_roots | Array String,
  requirements | Number,
  referenced | Number,
  covered | Number,
  uncovered | Number,
  dangling | Number,
  uncompiled_marker_files | Number,
  uncovered_list | String,
  uncovered_list_blake3 | String,
  scanner | String,
  previous_observation | InventoryObservation,
  non_claims | Array String,
}
in
let metadata | BaselineMetadata = {
  schema = "molten.inherited-tracey-debt-baseline.v2",
  observed_date = "2026-11-26",
  baseline_origin_revision = "bfb7a7f4a1d19bc81a11624d019e7c183d5fdadc",
  requirement_root = ".cairn/specs",
  # Only Rust sources reachable from a workspace target's module tree under these roots (through `mod`,
  # `#[path]`, and `include!`, excluding always-false `cfg` items) discharge debt, and only with both `impl` and
  # `verify` markers.
  coverage_roots = ["src", "crates", "tests"],
  # Scanned for dangling identities only; markers here never discharge debt.
  cross_reference_roots = ["tools", "docs", "scripts", "pilots", "nix", "flake.nix"],
  # These counts are the guard's own `requirements=`, `referenced=`, `covered=`, `uncovered=`, `dangling=`, and
  # `uncompiled_marker_files=` output lines; the inherited-tracey-debt check compares each of them.
  # `referenced`: accepted requirements named by any marker (any verb, any scanned root).
  # `covered`: accepted requirements with compiled `impl` and `verify` markers (code-backed coverage).
  requirements = 3273,
  referenced = 1291,
  covered = 802,
  uncovered = 2471,
  dangling = 0,
  uncompiled_marker_files = 0,
  uncovered_list = "evidence/tracey/inherited-debt-baseline.txt",
  uncovered_list_blake3 = "1b1bd6f6cd948a6c036617819f87c06c6522dc08350ccc8bfed61f84598f7054",
  scanner = "tools/tracey/inherited_debt_guard.rs",
  # Accepted-inventory change, separate from the coverage-rule change: the 2026-11-13 observation counted 3,057
  # accepted requirements. By base revision bfb7a7f, 78 more accepted requirements had been synced into
  # `.cairn/specs` without refreshing this metadata; the 1,930-entry baseline was unchanged by them. The
  # 2026-11-26 code-backed re-baseline then added 526 entries (requirements whose apparent coverage came from
  # prose, flake comments, uncompiled `tools/tracey/*_proof.rs` stubs, `depends`/`related` markers, or a lone
  # `impl` or `verify` marker) and removed none: 1,930 + 526 = 2,456. Integrating that change with the
  # concurrent swarm changes added two accepted requirements (3,137) and returned four requirements to debt
  # with no removals (2,460); see `evidence/tracey/2026-11-26-code-backed-coverage-corrections.ncl`:
  # `molten.runtime_spine.preserves_boundary_profile.validation{,.core_coupling}` lost their only compiled
  # markers when the dead `crates/molten-core/src/preserves_profile.rs` validator was deleted, and
  # `molten.project.molten_core_no_std` and `molten.testing.molten_core_no_std_ci_gate` are verified only
  # by the `molten-core-no-std` flake check and `scripts/check-molten-core-no-std-sources.sh`. Archiving the
  # code-backed coverage change accepted `molten.testing.traceability_code_backed_coverage` (3,140 requirements
  # after the concurrent merges), and it returned to debt with no removals (2,461): the guard that implements
  # it is implemented and verified in `tools/`, which never discharges coverage. Referenced and covered counts
  # moved with the concurrent CompanionDocs, daemon, and schema de-shard merges. Archiving
  # `repair-companion-doc-source-discrepancies` then accepted seven requirements (3,147), all carrying compiled
  # `impl` and `verify` markers, so covered rose to 686 and the 2,461-entry baseline is unchanged. Archiving
  # `extract-no-std-preserves-packed-kernel`, `extract-no-std-raft-and-consensus-kernels`,
  # `eliminate-time-membership-and-coordination-state-wedges` and
  # `harden-world-promotion-head-and-merge-semantics` then accepted fourteen requirements (3,161), all carrying
  # compiled `impl` and `verify` markers once `molten.project.molten_preserves_core_no_std_gate` gained its
  # verify marker on the kernel's encoder round-trip property, so covered rose to 700 and the 2,461-entry
  # baseline is unchanged. Merging the live Raft liveness repairs gave
  # `molten.collaboration_scope.membership_currentness` a compiled `verify` marker beside its existing `impl`
  # (the applied-index tests in `src/collaborationscope/simulation/indextests.rs`), so it left the debt list
  # (2,460). Archiving `repair-canonical-identity-preserves-replay-and-dataspace-determinism` and
  # `fix-authority-bypasses-and-sandbox-isolation` then accepted twelve requirements (3,173), all carrying
  # compiled `impl` and `verify` markers, so covered rose to 713. Extracting the protocol-session kernel gave
  # `molten.runtime_spine.canonical_content_refs.migration` a compiled `verify` marker on the shared content-ref
  # parser test in `crates/molten-protocol-session-core/src/tests/rules.rs`, beside its compiled `impl` markers,
  # so it left the debt list (2,459) and covered rose to 714. Archiving
  # `repair-live-raft-liveness-safety-and-transport-auth` then accepted four requirements (3,177), all carrying
  # compiled `impl` and `verify` markers, so covered rose to 718 and the 2,459-entry baseline is unchanged.
  # Archiving `close-ci-verification-blind-spots` then accepted four CI-accounting requirements (3,181); their
  # implementations and verifications live in `scripts/`, nextest profiles and flake checks, which never
  # discharge coverage, so all four entered the debt list (2,463) and are recorded as returned to debt in
  # `evidence/tracey/2026-11-26-code-backed-coverage-corrections.ncl`. Archiving
  # `extract-no-std-dataspace-authority-and-protocol-kernels`,
  # `extract-no-std-retention-evidence-job-and-catalog-kernels`, `eliminate-self-certifying-evidence-gates` and
  # `align-formal-models-architecture-and-governance-toolchains` then accepted fifteen requirements (3,196). The
  # eight no_std kernel requirements and the four requirements of `eliminate-self-certifying-evidence-gates`
  # carry compiled `impl` and `verify` markers, so covered rose to 730.
  # `molten.consensus.production_raft_formal_model` (TLA+ and the `production-raft-model` flake check),
  # `molten.project.real_module_encapsulation` and `molten.project.unified_governance_pins_and_defect_tracking`
  # (scripts and flake checks) have none, so those three entered the debt list (2,466) and are recorded as
  # returned to debt in the same corrections file.
  # Archiving `pilot-spacewasm-core-runtime-profile` then accepted the twelve `molten.spacewasm_core.*`
  # requirements (3,208). Each carries compiled `impl` and `verify` markers in the feature-gated
  # `src/spacewasm/` sources: the closeout marked the existing implementations and tests that discharge
  # them, including the configured replay smoke for `fixtures`, `materialization` and `validation`.
  # So covered rose to 742, and the 2,466-entry baseline is unchanged. Archiving
  # `bind-source-gates-to-built-workspace` then accepted
  # `molten.octet_source_gate_receipt_validation.spec.built_workspace_identity` and
  # `molten.octet_source_gate_receipt_validation.spec.candidate_workspace_identity` (3,210) and modified
  # `molten.local_rewrite.upgrade_hook_authority`, which was already covered. Both new requirements carry compiled
  # `impl` markers (`src/octet/parts/gate/p010/body.rs`; `src/octet/parts/gate/p004/body.rs` and
  # `src/operator/parts/dogfood/p004/receipts.rs`) and compiled `verify` markers (the packaged CLI regressions in
  # `tests/parts/cliharness/p030/body.rs`; the dogfood release-promotion tests in
  # `src/operator/parts/dogfood/tests/m000/`), so referenced rose to 1,237, covered rose to 744, and the
  # 2,466-entry baseline is unchanged.
  # `admit-live-service-unicast-binds` and `add-live-consensus-reliability-adapter` then accepted nineteen
  # requirements (3,229). Seventeen carry compiled `impl` and `verify` markers, so covered rose to 761; the
  # `verify` markers of `molten.consensus.live_public_adapter` and `molten.testing.live_reliability_boundary`
  # were added at archive time to the existing public-client, importer and profile-admission tests that exercise
  # them. Two entered the debt list (2,468) and are recorded as returned to debt in
  # `evidence/tracey/2026-11-26-code-backed-coverage-corrections.ncl`: `molten.testing.live_reliability_validation`
  # has only compiled `verify` markers, and `molten.testing.live_reliability_cohort` is implemented in Nix and
  # proven only by the live campaigns.
  # Archiving `add-bounded-chaoscontrol-client` and `add-chaoscontrol-consensus-conformance` then accepted
  # sixteen requirements (3,245). Fifteen carry compiled `impl` and `verify` markers, so covered rose to 776: at
  # archive time `molten.chaoscontrol_client.verification` gained an `impl` marker on the native client's
  # build-binding record that its repeat test compares, and `molten.testing.chaoscontrol_smr_boundary` a `verify`
  # marker on the in-memory guest-bundle import test that re-imports the retained inputs to the same receipt.
  # `molten.testing.chaoscontrol_smr_validation` has only compiled `verify` markers, so it entered the debt list
  # (2,469) and is recorded as returned to debt in the same corrections file.
  # Archiving `admit-direct-lan-streams` then accepted `molten.fabric_transport.direct_lan`,
  # `molten.fabric_transport.receive_gate` and `molten.fabric_transport.direct_stream_bounds` (3,248). All three
  # carry compiled `impl` and `verify` markers in the direct-stream transport and its separate-process suite, so
  # referenced rose to 1,274, covered rose to 779, and the 2,469-entry baseline is unchanged.
  # `split-source-binding-runtime-and-attestation` moved the `molten.startup_binding.guest_producer` `impl`
  # marker from the extensionless `scripts/make-guest-runtime-binding` (never scanned) into
  # `nix/startup-source-binding.nix`, so referenced rose to 1,275. A `nix/` marker is a cross-reference only, so
  # covered and the 2,469-entry baseline are unchanged. Archiving that change then accepted four requirements
  # (3,252): `molten.startup_binding.runtime_profile`, `runtime_closure`, `validation_record` and
  # `attestation_verification` in `node-runtime`. All four carry compiled `impl` and `verify` markers, so
  # referenced rose to 1,279, covered rose to 783, and the 2,469-entry baseline is unchanged.
  # Archiving `pace-node-control-service` and the four Aspen R4 cohort fixes accepted eight requirements (3,260):
  # `molten.node.control_service_pacing`, `nixos_service_lifecycle`, `unclean_run_classification` and
  # `control_service_denied_run_pacing` in `node-runtime`, `molten.consensus.coordination_stop_publication`,
  # `molten.artifacts.local_evidence_ledger.torn_member_repair`, `molten.chunk_store.torn_member_repair` and
  # `molten.testing.live_reliability_import_bounds`. All eight carry compiled `impl` and `verify` markers, so
  # referenced rose to 1,287, covered rose to 791, and the 2,469-entry baseline is unchanged.
  # `publish-node-state-records-durably` (Aspen R5) gave the inherited
  # `molten.testing.nixos_vm_fault_injection.storage_state_faults` a compiled `impl` marker on the typed
  # storage-fault denial of staged node-state publication, next to its existing compiled `verify` markers, so
  # covered rose to 792 and it left the debt list (2,468 entries).
  # Archiving `bound-stopped-peer-send-rounds` (Aspen R4) and `publish-node-state-records-durably` (R5),
  # after the production cohort validated both, accepted `molten.consensus.raft_unreachable_peer_send_bound`
  # and `molten.node.restart_record_publication` (3,262). Both carry compiled `impl` and `verify` markers, so
  # referenced rose to 1,289, covered rose to 794, and the 2,468-entry baseline is unchanged.
  # Archiving `admit-snapshot-catch-up-heal-deadline` (Aspen R6), after the production cohort's snapshot
  # catch-up run imported, accepted `molten.consensus.live_catch_up_heal_deadline` (3,263). It carries
  # compiled `impl` and `verify` markers, so referenced rose to 1,290, covered rose to 795, and the
  # 2,468-entry baseline is unchanged.
  # Archiving `harden-live-cohort-campaign-recovery`, `reprobe-pending-raft-reads` and
  # `fail-fast-leader-without-quorum` (Aspen R3 to R6), after the R6 production cohort campaigns, accepted
  # nine requirements (3,272). Every one carries compiled `impl` and `verify` markers, so referenced rose to
  # 1,299, covered rose to 804, and the 2,468-entry baseline is unchanged.
  # Archiving `extend-live-raft-to-five-static-voters` (validated 2026-11-29, rechecked on `d8c4b40f1`)
  # accepted `molten.consensus.live_raft_static_voter_counts` (3,273). It carries compiled `impl` and
  # `verify` markers, so referenced rose to 1,300, covered rose to 805, and the 2,468-entry baseline is
  # unchanged.
  # Phase 1 of `defragment-monolith-deps-and-build-rail` retired the Wasmtime 33 `component-rpc` /
  # `component-rpc-telemetry` pilot (`src/componentrpc/`, `tests/componentrpc.rs`), replacing it with a
  # fail-closed retired-profile guard and unit test in `molten-wasm-policy-core` covering
  # `molten.component_rpc.profile` and `molten.component_rpc.validation` (removing `validation` from
  # debt), while returning the four retired pilot invariants (`async_scope`, `bridge`, `nonclaims`,
  # `telemetry`) to debt (`returned_to_debt` in `2026-11-26-code-backed-coverage-corrections.ncl`) until
  # a successor versioned Wasmtime 49 component RPC profile implements them: referenced 1,291, covered
  # 802, uncovered 2,471.
  previous_observation = {
    observed_date = "2026-11-13",
    revision = "9842cc6453a00ed943a866549bb4307c8502d575",
    requirements = 3057,
    uncovered = 1930,
    note = "any-marker coverage over src, crates, tests, tools, docs, scripts, pilots, nix, and flake.nix",
  },
  non_claims = [
    "uncovered-requirement-exemption",
    "marker-truth",
    "behavioral-correctness",
    "release-readiness",
    "whole-system-correctness",
  ],
}
in
metadata
