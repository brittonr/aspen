# Wave 9: Aspen/Molten Silicon-to-World Version Control Specification Delta

## Purpose

Extend Derive-the-World downward to TPM2/UKI hardware boot + GF(256) threshold key custody (`aspen-vault`) and upward to live running distributed actor worlds (`molten-world-*`, `molten-prolly-map`, `molten-cells`, `molten-dag-sync`, `molten-executable-extent`, and deterministic multi-node replay).

## ADDED Requirements

### Requirement: Live distributed worlds advance as Basalt/UCAN-witnessed functional commits

r[aspen.w9.witnessed_world_commits] World state transitions MUST encode `(parent_world_head, code_drv_id, policy_drv_id, migration_recipe)` in `molten-world-commit-merge` and pass independent `molten-world-witness` `FreshAdmission` checks before `molten-world-promotion`.

### Requirement: Prolly state trees provide $O(\log N)$ early cutoff and conflict-free merges

r[aspen.w9.prolly_early_cutoff] `molten-prolly-map` MUST provide history-independent BLAKE3 subtree roots enabling $O(\log N)$ conflict-free merges and subtree early cutoff across concurrent state writers.

### Requirement: Floating cell migrations execute lazily with verified rollback and test evidence

r[aspen.w9.floating_cell_migrations] `molten-cells` `storage-migration-recipe-v1` derivations MUST execute lazily with explicit `rollback` and `test-evidence` refs verified prior to world-head promotion.

### Requirement: Signing keys require measured OnixOS UKI boot attestation plus GF(256) $k$-of-$n$ threshold unseal

r[aspen.w9.uki_threshold_vault]
- GIVEN a fleet host requesting Ed25519 builder quorum, Noble LMS/HSS, or Lattice UCAN signing keys from `aspen-vault`
- WHEN `measured_uki_blake3` does not match an `ApprovedUkiHash` (`UkiGeneration.uki_blake3`) OR fewer than `k` valid GF(256) Shamir shares are supplied
- THEN `aspen-vault` MUST refuse unseal fail-closed; only `UKI_THRESHOLD_STATUS=UNSEALED_ATTESTED` may release signing capability

### Requirement: Linearizable DAG sync replicates world commits and proof artifacts

r[aspen.w9.dag_sync_raft_mesh] `molten-dag-sync` + `molten-dedupe` + `molten-raft-runtime` MUST replicate world commits and proof artifacts with 100% core determinism and linearizable `CanonicalWorldHeadClaim` heads.

### Requirement: Shadow-rebased live upgrades gate atomic promotion and auto-rollback

r[aspen.w9.shadow_live_upgrade] Live service upgrades MUST rebase `molten-prolly-map` state onto `molten-executable-extent` + `molten-spacewasm` in a verified shadow world before atomic promotion and auto-rollback on `molten-reliability-model-core` SLO regression.

### Requirement: Whole-cluster time-travel replay verifies candidate upgrades before canary rollout

r[aspen.w9.cluster_time_travel] Recorded multi-node traces MUST replay deterministically over `molten-fabric-time` + `molten-distributed-multinode-core` + `molten-world-replay` against candidate code/protocol upgrades before Kiln `canary_rollout.rs`.
