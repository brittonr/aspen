## Why

Even after Phases 1–4 (`defragment-monolith-deps-and-build-rail` → `upgrade-multiplexed-iroh-mesh-transport` → `unify-live-fabric-control-and-data-plane` → `build-fabric-wasm-sdk-and-effect-runtime` → `streamline-progressive-authority-and-cli-ux` → `add-live-observability-and-time-travel-debugger`) land every runtime mechanism, Aspen's evidence law (`docs/release-status.md`, `docs/capability-qualification-report.md`) is unambiguous: **loopback or in-process runs cannot populate NixOS-VM or cross-host qualification rows, same-host VM runs can populate only declared `*-nixos-vm` families they actually execute (never `*-cross-host` rows), and multi-host qualification must not rely on ad-hoc Python/Bash glue (such as `counter-flow.py`).**

Static base Raft admission (`admit-live-raft-production-cohort`, using static `declaration.ncl` `[3, 5]` allowlist and static CLI commands `evidence-bundle`, `verify-evidence-bundle`, `verify-policy-evidence`) cannot judge dynamic membership or unrelated capability families (`durable-state-recovery`, `effect-uncertainty`, `cross-process-transport`, `cross-host-transport`, `world-replay-promotion-restore`). Once static H1 is in place, Aspen needs a repeatable, **Lattice-orchestrated golden qualification suite** with a separate versioned dynamic declaration/verifier and per-family native capability producers that consume static H1 cleanly without broadening or bypassing it.

## What Changes

- **Separate Versioned Dynamic Declaration, Verifier & Evidence Classes (Never Broadening Static H1)**:
  - **Consume** `admit-live-raft-production-cohort` cleanly; keep static `declaration.ncl` (`[3, 5]` static allowlist) and static CLI commands (`evidence-bundle`, `verify-evidence-bundle`, `verify-policy-evidence`) strictly untouched for `live-raft-static-v1`.
  - Introduce a **new versioned dynamic declaration schema and parser** (`dynamic-environment-declaration.v1` in `config/consensus-production-admission/dynamic-declaration.ncl`), dedicated dynamic class IDs, admissible dynamic run kinds, and independent content judges (reusing the underlying declaration-key, `selection.json`, digest, and <=128 MiB bounded-reread library machinery from `verify-production-evidence-content`).
  - Author two distinct environment declarations: (a) `onix-home-lan-4vm-dynamic-v1.ncl` declaring four distinct physical host placements, fault domains, member `probe_public_key`s, and `controller_client_public_key` for real multi-host qualification (requiring independent physical placement readback beyond guest endpoint signatures), and (b) `onix-local-nixos-vm-dynamic-v1.ncl` for the hermetic NixOS-VM rail (`checks.nixos-vm-golden-fabric`) permitted to populate ONLY the `*-nixos-vm` families it actually executes (never `*-cross-host`).
  - Exercise `3 → 4 → 3` single-server reconfiguration under network partition, `SIGKILL`, VM reboot, and mandatory `single-member-disk-loss` (distinct from reboot).
- **Reproducible Lattice Golden Qualification Workflow (`workflows/golden-multihost-fabric.ncl`)**:
  - Specify pinned `lattice` executable, isolated `data_dir`, bound roots, explicit `effect_authority`, and exact CLI sequence (`../lattice/README.md:115-149`): `lattice --config <config> import workflows/golden-multihost-fabric.ncl` → `lattice --config <config> authority inspect golden-multihost-fabric` → `lattice --config <config> run golden-multihost-fabric --output json` from an empty store, driving explicit compiled Rust executables (`aspen`, `molten-harness`, `chaoscontrol-explore`, `chaoscontrol-replay` — zero Python/Bash orchestration glue). Distinguish effect-free cassette replay from fresh multi-host execution (only fresh execution supplies new host evidence).
- **Per-Family Native Producers Mapped Across `config/capability-report/capabilities.json`**:
  - Map EVERY actual `nixos-vm` and `cross-host` family in `config/capability-report/capabilities.json` to its own dedicated native producer and independent observation:
    - `durable-state-recovery`: `durable-restart-nixos-vm`, `durable-restart-cross-host`
    - `effect-uncertainty`: `post-effect-uncertainty-nixos-vm`, `post-effect-uncertainty-cross-host`
    - `cross-process-transport`: `frame-and-fencing-nixos-vm`
    - `cross-host-transport`: `remote-frame-cross-host`
    - `world-replay-promotion-restore`: `restore-current-admission-nixos-vm`
    - `control-plane-failover`: `quorum-loss-and-recovery-nixos-vm`, `quorum-loss-and-recovery-cross-host`
  - Reject a valid Raft bundle offered for an unrelated capability row, both directions of static↔dynamic substitution, two endpoints on one physical host (without independent distinct-host placement readback), self-supplied keys, wrong run kind, missing `single-member-disk-loss`, bare-metal offered for a VM row, and loopback substitution. Leave unexecuted rows `not-recorded`.
- **Cross-Host Wasm Actor Failover (`Caller A`, Owner `B → C → B`) & Truthful `#15/#19/#20/#31` Mapping**:
  - Qualify a `<50 LOC` Mantle-built `aspen-sdk` Wasm actor invoked by **caller A** with owner failover **B → C → B** under `kill -9` and network partition, proving observed successful progress before failure (on B), after failover (on C), and after return (on B), exactly one committed effect per successful logical request, stale-owner refusal, honest `Uncertain` classification for unresolved requests, federated dataspace per-facet retraction, and empty-root offline `ReplayComplete` `trace debug` verification.
  - Explicitly preserve all four issue dispositions: `#15` (existing scoped two-host direct-LAN evidence), `#19` (preserving dormant-agent and last-effect-handle quiescence gates in `docs/open-issue-triage.md:29` — Wasm owner handoff does not satisfy either), `#20` (cross-host actor failover evidence), and `#31` (preserving the separate native-counter external pilot obligations in `docs/external-pilot-tracker.md`).
- **Dedicated Downstream `OnixResearch/kiln` Conformance & Smoke Requirement**:
  - Add an explicit requirement and verification gate running `OnixResearch/kiln`'s `aspen-molten-distributed-backend` conformance/smoke rail against the live qualified multi-host Aspen cluster.
- **Cross-Repo Rising-Tide Boundaries**: Fix any missing multi-host DAG/barrier primitive upstream in `OnixResearch/lattice`, multi-VM exploration/replay hook upstream in `brittonr/chaoscontrol` (`chaoscontrol-explore` / `chaoscontrol-replay`), and backend bridge friction upstream in `OnixResearch/kiln`.

## Success Criteria

- **SC-01**: `lattice --config <config> import workflows/golden-multihost-fabric.ncl` → `authority inspect` → `lattice --config <config> run golden-multihost-fabric --output json` passes from an empty isolated `data_dir` across declared physical hosts (and locally for the separate NixOS-VM declaration), passes a failed-stage/no-promotion test, and distinguishes effect-free cassette replay from fresh multi-host evidence.
- **SC-02**: `dynamic-environment-declaration.v1` and its independent dynamic verifier judge a valid `live-raft-dynamic-v1` bundle (`3 → 4 → 3`, partition, `SIGKILL`, VM reboot, mandatory `single-member-disk-loss`) cleanly while rejecting both directions of static↔dynamic substitution and keeping static `declaration.ncl` untouched.
- **SC-03**: Every `nixos-vm` and `cross-host` family in `config/capability-report/capabilities.json` is mapped to its own producer and independent observation, rejecting a valid Raft bundle offered for an unrelated row, same-host non-loopback substitution (lacking independent physical placement readback), self-supplied keys, wrong run kind, missing disk-loss rebuild, bare-metal-for-VM substitution, and loopback evidence.
- **SC-04**: Cross-host Wasm actor (`caller A`, owner `B → C → B`) demonstrates observed progress in all three phases, exactly one commit per successful logical request, stale-owner denial, honest uncertainty for unresolved requests, and empty-root offline `ReplayComplete` replay (with `#15`, `#19`, `#20`, `#31` mapped honestly), and `OnixResearch/kiln` passes its dedicated live distributed-backend conformance/smoke rail.

## Out of Scope

- Closing, modifying, or broadening static `admit-live-raft-production-cohort` (`declaration.ncl` `[3, 5]` static allowlist).
- Claiming that this Wasm actor qualification closes `#19`'s dormant-agent/last-effect-handle quiescence gates or `#31`'s native-counter external pilot.
- Automatically committing production environment policies from CI/campaign runners (committed policy admission remains an explicit human operator step).

## Capabilities

### Added Capabilities
- `capability-qualification`: Per-family native exact-build producers mapped to every `nixos-vm` and `cross-host` family in `config/capability-report/capabilities.json` with independent physical placement readback and cross-family/cross-profile rejection.
- `testing-harness`: Reproducible Lattice workflow (`workflows/golden-multihost-fabric.ncl`) invoked from an empty isolated `data_dir` over atomic Rust executables (`aspen`, `molten-harness`, `chaoscontrol-explore`, `chaoscontrol-replay`) plus a dedicated downstream `OnixResearch/kiln` live distributed-backend smoke/conformance gate.
- `consensus`: Versioned `dynamic-environment-declaration.v1` schema, parser, class IDs, admissible run kinds, and independent content judges qualifying `live-raft-dynamic-v1` (including mandatory `single-member-disk-loss`) completely disjoint from static H1.
- `addressable-actor-runtime`: Cross-host Wasm actor failover qualification (`caller A`, owner `B → C → B`) proving progress across every phase, exactly-once committed effects per successful request, stale-owner refusal, honest uncertainty, offline `ReplayComplete` replay, and accurate `#15/#19/#20/#31` disposition.

## Impact

- **Files (Post-C2 Vertical Crate Paths)**:
  - `workflows/lattice.ncl` & `workflows/golden-multihost-fabric.ncl` (isolated Lattice config & golden qualification DAG)
  - `config/consensus-production-admission/dynamic-declaration.ncl` (new versioned dynamic declaration contract leaving static `declaration.ncl` untouched)
  - `config/consensus-production-admission/environments/onix-home-lan-4vm-dynamic-v1.ncl` (4-host dynamic declaration) and `onix-local-nixos-vm-dynamic-v1.ncl` (hermetic NixOS-VM declaration)
  - `crates/molten-harness/src/` (atomic fault/observer/checker verbs, versioned dynamic evidence verifier reusing declaration-key/selection/digest/<=128 MiB reread library code, per-family native producers mapped to `config/capability-report/capabilities.json`)
  - `tools/capability-report.rs` & `nix/checks/vm-tests.nix` (`checks.nixos-vm-golden-fabric`)
  - `docs/external-pilot-tracker.md`, `docs/capability-qualification-report.md`, `docs/release-status.md`, `docs/open-issue-triage.md`
- **Upstream Rising-Tide Repos (Exact Consumed Sources)**:
  - `OnixResearch/lattice` (any missing multi-host execution, conditional barrier, or failure-retention DAG primitive)
  - `brittonr/chaoscontrol` (`https://github.com/brittonr/chaoscontrol.git`: `chaoscontrol-explore` / `chaoscontrol-replay` multi-VM fault observation hooks)
  - `OnixResearch/kiln` (`aspen-molten-distributed-backend` conformance/smoke rail against live qualified Aspen)
- **Testing**: Hermetic NixOS-VM rail (`checks.nixos-vm-golden-fabric` against `onix-local-nixos-vm-dynamic-v1.ncl`), real multi-host Lattice execution from empty `data_dir` against `onix-home-lan-4vm-dynamic-v1.ncl`, failed-stage/no-promotion test, effect-free cassette replay vs fresh execution verification, valid dynamic bundle + all 9 planted provenance/cross-family negative controls, downstream Kiln smoke rail, `nix run .#cairn-validate-strict`, and `nix flake check`.
- **Non-Claims**: Passing the golden qualification establishes evidence only for its declared environment, verified physical placement, profile (`live-raft-dynamic-v1`), and exact startup `binding_ref`; it never populates static H1 rows, never closes `#19` quiescence or `#31` native-counter pilot gates, and never auto-commits a production policy.
