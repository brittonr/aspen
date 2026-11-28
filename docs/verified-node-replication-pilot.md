# Verified node-replication pilot

Molten evaluated [`verus-lang/verified-node-replication`](https://github.com/verus-lang/verified-node-replication) only as a possible **local multicore/NUMA data-structure** building block. Node replication here does not mean network replication, distributed consistency, Raft, consensus, Iroh transport, or fabric membership.

## Exact inputs

The typed source of truth is [`verification/verified-node-replication-pilot/profile.ncl`](../verification/verified-node-replication-pilot/profile.ncl). It pins:

- upstream source `eb8e27244a4f1b7714defe55aa495c6173a1c330` and its fixed-output source hash;
- the source tree's Verus gitlink `d8f073f31d72a5df2113b4ab9c011c1a27b38abf` and its fixed-output source hash;
- the historical Rust `1.76.0` context;
- Octet revision `fc38f59330b626961d166febfdf1a5aa6575460f`, profile `octet-verus-0.2026.04.03.21dfcd2`, and its exact production Verus package, solver, and Rust toolchain identities;
- bounded probe timeout and saved-log size;
- trusted-boundary counts, promotion criteria, and non-claims.

The pilot's own flake, [`verification/verified-node-replication-pilot/flake.nix`](../verification/verified-node-replication-pilot/flake.nix), pins this exact historical provider, and its separate `flake.lock` preserves the provider's complete locked dependency closure. It is deliberately outside the root flake: the root `flake.lock` carries one reviewed Octet revision (`octet-toolchain`), which lints Aspen, and `checks.governance-pins` rejects a second one there. Advancing that cohort does not rebind or relabel the frozen verifier replay. Neither pin is a fallback for the other.

The exact upstream Git tree API response ships as
[`upstream-tree.json`](../verification/verified-node-replication-pilot/upstream-tree.json).
Nix verifies its original `tree_api_hash` and still checks the Verus gitlink;
the default check does not call the rate-limited GitHub tree API. The frozen
profile, source hashes, verifier cohort and decision remain unchanged.
To restore that artifact from an exported copy, run
`python3 scripts/import-node-replication-tree.py TREE_JSON`. The importer rejects
bytes that do not match the existing profile hash before replacing the copy.

Run the reproducible pilot with:

```bash
nix build ./verification/verified-node-replication-pilot \
  --no-link --print-out-paths -L
```

The pilot is **opt-in research**: it is neither a root-flake package nor a member of
`checks`, so default `nix flake check` and the root lock do not carry the extra
Octet/Verus verifier cohort for this unused external crate. Earlier records that
name `.#checks.x86_64-linux.verified-node-replication-pilot` or
`.#packages.x86_64-linux.verified-node-replication-pilot` refer to the same probe
before it moved into its own flake.

## Decision

The current decision is `blocked-verifier-internal-error`:

1. Without `-V new-mut-ref`, the selected verifier reports seven unsupported-feature diagnostics.
2. With that required feature flag, it reaches `Verus Internal Error: var_local_id failed` in `verified-node-replication/src/exec/rwlock.rs`.
3. The source contains 33 `#[verus::trusted]` markers, nine external-body markers, and one `assume` site. The trusted set includes the three top-level refinement theorems and public `Dispatch` and `NodeReplicatedT` traits.
4. No Molten Cargo manifest or lockfile admits the upstream crate.

The refreshed normalized diagnostics, marker inventories, Octet profile bytes, canonical decision payload, and BLAKE3-bound decision are saved under [`.cairn/archive/2026-07-11-consume-octet-verus-toolchain/evidence/`](../.cairn/archive/2026-07-11-consume-octet-verus-toolchain/evidence/). The original pilot archive remains historical evidence from before central package consumption.

## Promotion gate

Runtime dependency work remains denied until all profile criteria pass: current-verifier compatibility, trusted-boundary acceptance, a NUMA-local adapter design, positive and negative concurrency tests, bounded NUMA benchmarks, rollback/removal testing, and scoped Octet/provenance/Valence/Cairn evidence.

The probe has no locally reconstructed Verus or Rust package fallback: absent or mismatched Octet profile/package evidence fails before a decision is emitted. Even a future successful verifier run would prove only named obligations over the exact upstream model and its explicit trusted boundaries. It would not prove Molten integration, whole-system behavior, distributed correctness, production performance, or release readiness.
