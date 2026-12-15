## Phase 1: Witnessed World Commits, Prolly State Early Cutoff & Floating Cell Migrations

- [ ] [serial] Bind `mantle-vcs` code/policy derivations into `molten-world-commit-merge`, `molten-world-head`, `molten-world-promotion`, and `molten-world-witness` (`FreshAdmission`) so running worlds advance as witnessed functional commits. r[aspen.w9.witnessed_world_commits]
- [ ] [parallel] Wire `molten-prolly-map` history-independent $O(\log N)$ structural diff/merge and subtree BLAKE3 early cutoff across live world state and Mneme/Kiln/Cairn indices. r[aspen.w9.prolly_early_cutoff]
- [ ] [parallel] Float `molten-cells/src/recipes.rs` (`storage-migration-recipe-v1` with `lazy.rs` + `rollback` + `receipts.rs`) as reversible schema-migration derivations verified before `molten-world-promotion`. r[aspen.w9.floating_cell_migrations]

## Phase 2: Silicon-to-Commit UKI + GF(256) Threshold Vault & Linearizable DAG Mesh

- [ ] [serial] Bind `aspen-vault` (`molten-vault-core/src/{uki_attest,threshold}.rs`) `ApprovedUkiHash` (`UkiGeneration.uki_blake3`) + GF(256) $k$-of-$n$ Shamir KEK unseal (`UKI_THRESHOLD_STATUS=UNSEALED_ATTESTED`) to Mantle Ed25519 quorum, Noble LMS/HSS, and Lattice UCAN signers, with negative unapproved-UKI and `< k`-share tests failing closed. r[aspen.w9.uki_threshold_vault]
- [ ] [parallel] Replicate world commits, Prolly subtrees, and Derive-the-World evidence proofs via `molten-dag-sync` + `molten-dedupe` + `molten-evidence-cluster-shell` anchored to `molten-raft-runtime` linearizable heads. r[aspen.w9.dag_sync_raft_mesh]

## Phase 3: Shadow-Rebased Live Upgrades & Whole-Cluster Deterministic Time-Travel Replay

- [ ] [parallel] Implement shadow-rebased live service upgrades over `molten-executable-extent` + `molten-spacewasm` + `molten-wasm-policy-core` + `molten-catalog-upgrades-core` gated by `molten-world-verification` and `molten-reliability-model-core`. r[aspen.w9.shadow_live_upgrade]
- [ ] [serial] Implement whole-cluster recorded-trace rebasing over `molten-fabric-time` + `molten-protocol-cluster-core` + `molten-distributed-multinode-core` + `molten-world-replay` prior to Kiln `canary_rollout.rs`, passing `workflows/derive-world-wave9-aspen-world.ncl`. r[aspen.w9.cluster_time_travel]
