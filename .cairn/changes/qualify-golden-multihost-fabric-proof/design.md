## Context

This capstone change consumes the integrated static production-admission baseline (`admit-live-raft-production-cohort`, static CLI commands `evidence-bundle` / `verify-evidence-bundle` / `verify-policy-evidence` from `verify-production-evidence-content`, and `add-live-disk-loss-campaign` on `origin/molten`) and the completed Phases 1–4 roadmap (`C2 → C1 → C3 → C4 → C5 → C6`). Because the static `declaration.ncl` contract admits only `[3, 5]` static counts and excludes membership change from its failure model (`origin/molten:config/consensus-production-admission/declaration.ncl:43,58,91-94`), and because its 15-class Raft run-kind table does not judge unrelated capability families (`durable-state-recovery`, `effect-uncertainty`, `cross-process-transport`, `cross-host-transport`, `world-replay-promotion-restore`), this design defines a clean versioned dynamic declaration/verifier and per-family native capability producers without broadening the static allowlist.

## Decisions

### Decision 1: Separate Versioned Dynamic Declaration, Parser & Verifier (`dynamic-environment-declaration.v1`)

**Choice:** Leave static `config/consensus-production-admission/declaration.ncl` (`[3, 5]` static allowlist), `CLASS_RUN_KINDS`, and static H1 CLI commands (`molten reliability {evidence-bundle, verify-evidence-bundle, verify-policy-evidence}`, explicitly preserved intact in C5's `molten` compatibility entrypoint so negative static-vs-dynamic verification tests reach the real static verifier rather than failing CLI parsing) strictly untouched for `live-raft-static-v1`. Introduce a separate versioned contract `config/consensus-production-admission/dynamic-declaration.ncl` (`dynamic-environment-declaration.v1`), dedicated dynamic class IDs, admissible dynamic run kinds (including `dynamic-reconfiguration-3-4-3`, `partition`, `process-kill`, `vm-reboot`, and mandatory `single-member-disk-loss`), and dedicated CLI/library content judges (`molten-harness dynamic-evidence-bundle` / `verify-dynamic-evidence-bundle`) reusing the underlying declaration-key, `selection.json` / `selection_ref`, digest, and bounded <=128 MiB re-read verification library machinery. Enforce fail-closed rejection in **both** directions of static↔dynamic substitution (`live-raft-dynamic-v1` bundle offered to static `molten reliability verify-policy-evidence` OR `live-raft-static-v1` bundle offered to `molten-harness verify-dynamic-evidence-bundle`).

Author two explicitly scoped dynamic declarations with distinct placement semantics:
1. **`onix-local-nixos-vm-dynamic-v1.ncl`**: Hermetic multi-VM NixOS declaration executed by `checks.nixos-vm-golden-fabric`. Permitted to populate **only** the `*-nixos-vm` capability families it actually executes—strictly NEVER `*-cross-host` rows. (Similarly, C1's Linux dev-only `patchbay 0.7.0` simulated-network test outputs are strictly segregated and can NEVER populate `*-nixos-vm` or `*-cross-host` rows.)
2. **`onix-home-lan-4vm-dynamic-v1.ncl`**: Real 4-member distinct-physical-host declaration specifying all four voters' identities, distinct physical hosts, fault domains, member `probe_public_key`s, and `controller_client_public_key`. Requires **independent physical placement readback** (host-layer placement proof outside guest-signed `EndpointId` alone, since a signed guest endpoint proves guest identity rather than which physical machine hosts the VM) before populating any `*-cross-host` row.

Add an **`iroh-doctor`-inspired read-only network pre-flight diagnostic** (`aspen verify net` / `molten-harness verify-net`) run ahead of multi-host Lattice campaigns to check self-hosted `iroh-relay` reachability, NAT/hole-punch class, and direct-path upgrade cleanly; this pre-flight is strictly advisory/read-only and never substitutes for independent physical placement readback or qualification evidence.

**Rationale:** Resolves both the static-verifier mismatch and the VM-vs-cross-host contradiction cleanly without weakening static H1.

### Decision 2: Reproducible Lattice Workflow Contract (`workflows/golden-multihost-fabric.ncl`)

**Choice:** Define a pinned `lattice` executable, isolated `data_dir` configuration (`workflows/lattice.ncl`), bound roots, and explicit `effect_authority` following the verified Lattice CLI contract (`../lattice/README.md:115-149`):
1. `lattice --config <config> import workflows/golden-multihost-fabric.ncl` (validates and records workflow revision in the empty isolated `data_dir`);
2. `lattice --config <config> authority inspect golden-multihost-fabric` (prints workflow/machine/policy identities and required grant tuples before granting effects);
3. `lattice --config <config> run golden-multihost-fabric --output json` (invoking explicit compiled Rust executables: `aspen`, `molten-harness`, `chaoscontrol-explore`, `chaoscontrol-replay` — zero Python/Bash orchestration glue).
Put iteration across arms, barriers, bounded retries, failure-artifact retention, and pass/fail promotion gates directly inside the Lattice DAG. Explicitly distinguish **effect-free cassette replay** (verifying workflow determinism without executing host effects) from **fresh multi-host execution** (the ONLY source of new host evidence). Test both from an empty isolated `data_dir` plus a planted failed-stage/no-promotion negative test.

### Decision 3: Explicit Per-Family Mapping Across `config/capability-report/capabilities.json`

**Choice:** Map every actual `nixos-vm` and `cross-host` family in `config/capability-report/capabilities.json` to its own dedicated native producer and independent observation in `crates/molten-harness` and `tools/capability-report.rs` (leaving `harness-simulation` and local families untouched, and leaving any unexecuted row strictly `not-recorded`):

| Capability (`capabilities.json`) | Family ID(s) | Dedicated Native Producer & Independent Observation |
| --- | --- | --- |
| `durable-state-recovery` | `durable-restart-nixos-vm`, `durable-restart-cross-host` | Dedicated Redb/WAL crash-restart producer verifying independent pre/post durable store readback on VM (`onix-local-nixos-vm-dynamic-v1`) or distinct physical hosts (`onix-home-lan-4vm-dynamic-v1`) |
| `effect-uncertainty` | `post-effect-uncertainty-nixos-vm`, `post-effect-uncertainty-cross-host` | Dedicated interrupted-effect producer with independent external observer proving `Uncertain` projection without silent replay |
| `cross-process-transport` | `frame-and-fencing-nixos-vm` | Dedicated NixOS-VM transport producer verifying authenticated frames, wrong-peer/stale-generation denial, and cleanup |
| `cross-host-transport` | `remote-frame-cross-host` | Dedicated multi-host transport producer with independent physical placement readback, non-loopback direct/mesh-relay path, and wrong-peer/stale-generation denial |
| `world-replay-promotion-restore` | `restore-current-admission-nixos-vm` | Dedicated NixOS-VM world-restore producer verifying current-admission restore and deterministic continuation across VM restart |
| `control-plane-failover` | `quorum-loss-and-recovery-nixos-vm`, `quorum-loss-and-recovery-cross-host` | Dedicated Raft quorum-loss, partition, `SIGKILL`, reboot, and `single-member-disk-loss` producer judged by the versioned verifier |

Enforce cross-family isolation: a valid Raft bundle MUST be rejected fail-closed if offered for any non-Raft family (e.g., `durable-restart-cross-host`, `remote-frame-cross-host`, or `post-effect-uncertainty-cross-host`).

### Decision 4: Truthful Cross-Host Actor Failover (`Caller A`, Owner `B → C → B`), Complete `#15/#19/#20/#31` Mapping & Dedicated Kiln Gate

**Choice:** Structure the cross-host Wasm actor failover arm with explicit roles: **caller A** invokes logical requests against a `<50 LOC` Mantle-built `aspen-sdk` actor initially owned by **host B**, fails over to **host C** when host B is killed via `SIGKILL` / partitioned, and returns ownership to **host B** after recovery. Assert four non-vacuous predicates:
1. Observed successful committed progress **before failure (on B)**, **after failover (on C)**, and **after return (on B)**;
2. Exactly **one** committed effect per successful logical request across retries;
3. Fail-closed refusal of stale-incarnation commits from an isolated or healed former owner;
4. Honest `Uncertain` classification for genuinely unresolved in-flight requests, paired with live federated dataspace per-facet disconnect retraction and empty-root network-disabled `ReplayComplete` `trace debug` verification.

Map all four referenced issues honestly to their exact gates:
- **`#15`** (cross-host direct transport): preserves existing scoped two-host and Kiln migration evidence (`docs/direct-lan-streaming.md:132`) and adds `remote-frame-cross-host` native producer evidence.
- **`#19`** (hosted addressable actor): explicitly **preserves `#19`'s open dormant-agent and last-effect-handle quiescence gates** (`docs/open-issue-triage.md:29`)—a successful Wasm owner handoff is NOT evidence for either quiescence gate.
- **`#20`** (cross-host actor owner-loss/return & contradictory handoff): supplies concrete cross-host Wasm failover, stale-owner refusal, and persisted ambiguous-effect evidence toward `#20`.
- **`#31`** (selected native-counter external pilot): explicitly **preserves `#31`'s separate native-counter, same-store recovery, independent trust, and fresh public entry-path obligations** (`docs/external-pilot-tracker.md:9-13,34-50`)—this Wasm workload does not close `#31`.

Give downstream `OnixResearch/kiln` (`aspen-molten-distributed-backend`) its own dedicated requirement (`r[molten.testing_harness.kiln_distributed_backend_smoke]`) and verification gate.

## Cross-Repo Rising-Tide Boundaries

- **`OnixResearch/lattice`**: Fix any missing multi-host remote dispatch, conditional barrier, or failure-retention DAG primitive upstream with regression tests merged to `main`.
- **`brittonr/chaoscontrol`** (`https://github.com/brittonr/chaoscontrol.git`): Fix any missing multi-VM fault observation or replay hook in `chaoscontrol-explore` / `chaoscontrol-replay` upstream and bump Aspen's pin.
- **`OnixResearch/kiln`**: Run and fix any cross-repo friction in `OnixResearch/kiln`'s `aspen-molten-distributed-backend` conformance/smoke rail upstream rather than adding local shims.

## Risks and Mitigations

- **Controller host stalls causing soak gaps**: Run the Lattice controller on an isolated, resource-protected host/cgroup with explicit memory/CPU reservations; retain raw failure diagnostics without relaxing bounds.
- **Guest endpoint signature mistaken for physical host placement**: Require independent host-layer physical placement readback bound into `--environment-declaration` for all `*-cross-host` rows and explicitly test rejecting two endpoints on one physical host.

## Testing and Verification Strategy

- **Hermetic NixOS-VM Rail**: `checks.nixos-vm-golden-fabric` executing against `onix-local-nixos-vm-dynamic-v1.ncl`, populating ONLY the executed `*-nixos-vm` families.
- **Real Multi-Host Execution**: Fresh execution from an empty isolated `data_dir` via `lattice --config <config> import workflows/golden-multihost-fabric.ncl` → `authority inspect` → `lattice --config <config> run golden-multihost-fabric --output json` against `onix-home-lan-4vm-dynamic-v1.ncl` (separate from effect-free cassette replay), verifying a valid dynamic bundle end-to-end.
- **All 9 Planted Provenance & Cross-Family Negative Controls** (recording initial state, planted negative, retained receipt, and pass predicate):
  1. Valid `live-raft-dynamic-v1` bundle offered to static `live-raft-static-v1` H1 → denied;
  2. Valid `live-raft-static-v1` bundle offered to `live-raft-dynamic-v1` verifier → denied;
  3. Valid Raft bundle offered for an unrelated capability row (e.g., `durable-restart-cross-host` or `remote-frame-cross-host`) → denied;
  4. Two distinct endpoints on one physical host (non-loopback `direct-ip`, lacking independent distinct-host placement readback) offered for `*-cross-host` → denied;
  5. Self-supplied member/controller keys absent from `--environment-declaration` → denied;
  6. Valid digest with wrong run kind for the target class → denied;
  7. VM reboot substituted for mandatory `single-member-disk-loss` rebuild evidence → denied;
  8. Bare-metal evidence offered for a `*-nixos-vm` row → denied;
  9. Loopback path or mismatched `binding_ref` → denied.
- **Downstream Kiln Gate & Static/Policy Rails**: Execute `OnixResearch/kiln` positive + negative smoke gate; run `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, Octet zero-finding gates, `nix run .#cairn-validate-strict`, and `nix flake check`.

## Claim and Non-Claim Boundaries

- **Claims**: Reproducible empty-store Lattice multi-host qualification for `live-raft-dynamic-v1` (with `single-member-disk-loss`), federated dataspace retraction, cross-host `aspen-sdk` actor failover (`caller A`, owner `B → C → B`) + empty-root offline replay, per-family native producers mapped across `config/capability-report/capabilities.json`, and downstream Kiln conformance smoke.
- **Non-Claims**: Does not close or broaden static H1 (`admit-live-raft-production-cohort`), does not satisfy `#19`'s dormant-agent/last-effect-handle quiescence gates, does not close `#31`'s native-counter external pilot, does not auto-commit production environment policies, and does not treat cassette replay as fresh host evidence.
