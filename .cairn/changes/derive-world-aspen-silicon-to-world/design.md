## Silicon-to-World Version Control Architecture (Wave 9)

```text
Bare-Metal TPM2/UKI Silicon Boot (OnixOS UkiGeneration.uki_blake3)
  --[aspen-vault: uki_attest.rs ApprovedUkiHash + threshold.rs GF(256) k-of-n KEK]-->
      unseals Ed25519 builder quorum / Noble LMS-HSS / Lattice UCAN signing keys
  --[mantle-vcs + molten-executable-extent + molten-spacewasm + molten-wasm-policy-core]-->
      shadow world branch: rebase live molten-prolly-map + floating molten-cells storage-migration-recipe-v1
  --[molten-fabric-time + molten-distributed-multinode-core + molten-world-replay]-->
      whole-cluster deterministic time-travel replay + molten-world-verification
  --[molten-world-witness (FreshAdmission Basalt/UCAN) + molten-raft-runtime]-->
      linearizable CanonicalWorldHeadClaim promotion (molten-world-promotion)
  --[molten-dag-sync + molten-dedupe + molten-evidence-cluster-shell]-->
      zero-copy fleet replication of Prolly subtrees + world commits + evidence proofs
```

### Security & Determinism Laws
1. **Fail-Closed Hardware Root (`uki_attest.rs` + `threshold.rs`)**: Any missing, malformed, or unapproved `measured_uki_blake3` OR fewer than `k` valid GF(256) Shamir shares refuses KEK unseal fail-closed (`UKI_THRESHOLD_STATUS != UNSEALED_ATTESTED`).
2. **Independent Branch Witness (`molten-world-witness`)**: `FreshAdmission::recheck` always verifies live Basalt/UCAN branch authority independently; a provider response is never trusted as branch authority.
3. **Subtree Early Cutoff (`molten-prolly-map`)**: Identical Prolly subtree BLAKE3 roots skip re-hashing, re-syncing (`molten-dag-sync`), and re-migrating (`molten-cells/src/lazy.rs`) unchanged partitions.
4. **Reversible Live Upgrades (`molten-catalog-upgrades-core`)**: Every `storage-migration-recipe-v1` carries an explicit `rollback` ref and `test-evidence` ref verified in a shadow world before live head promotion.
