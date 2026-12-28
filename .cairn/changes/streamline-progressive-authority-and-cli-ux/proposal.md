## Why

Aspen's security architecture is strong, but its developer and operator surfaces expose every internal mechanism as manual CLI ceremony:

1. **448 CLI leaf commands & surprising side effects**: The CLI exposes 71 `clap::Subcommand` enums and 448 leaf commands (with 38 core operational/runtime families buried under `molten test`, 8 separate `world*` top-level families, and 35 `*Fixture*` leaves). `molten node run` exits immediately instead of running a daemon, `molten node status` mutates state and writes ledger receipts, and `molten cluster start` loops sequentially over local folders on one host.
2. **Impossible local dev loop**: Unsigned `cargo run` builds cannot start a node because startup source-gate admission requires a signed Nix derivation output and provisioned `source-gate-trust.json`, and there is no unified `dev build` / `dev up` / `dev deploy` workflow connecting `aspen-sdk` + pinned Mantle to a real local multi-node mesh.
3. **Manual Nickel→JSON→BLAKE3→20-flag ritual**: Operators must evaluate 205 Nickel files offline, hand-hash outputs, and wire 20+ explicit `blake3:` CLI flags (including 12 `--adapter-profile` entries) into `molten node init`, plus run interactive `SIGN`/`READY` stdio loops for actors.
4. **Disruptive 24-hour operational grant rotation**: Coordination operational grants cap at 24h and currently rely on external daily systemd timers (`molten-coordination-renew.timer`) rather than clean in-place hot rotation—while production admission itself is already strictly governed once per start by the committed environment policy matched to startup `source_binding_ref` (`origin/molten` 2026-12-02 amendment to `admit-live-raft-production-cohort`), which must remain completely separate from operational grant rotation.

## What Changes

- **Type-Isolated Progressive Authority (`dev` vs Production) & `dev build` Handoff**:
  - Introduce `dev build`, `dev up --nodes N`, `dev deploy <path>`, and `dev down` under the `dev` CLI noun. `dev build` invokes C4's pinned `OnixResearch/mantle` producer with verified bundle readback; `dev up --nodes N` launches a real N-node local Iroh + Raft + federated dataspace + Wasmtime 49 cluster in <2s from an unsigned dev build on an explicit dev-only listener with isolated state roots/keyrings.
  - Enforce non-interconvertible verified anchor types with private constructors (`DevTrustAnchor` vs `ProductionTrustAnchor`) in `crates/molten-capability-authority-core` plus authenticated wire domain separation, verified by compile-fail consumer tests, cross-domain tests, and cross-cluster tests.
- **Declarative `cluster init <topology.ncl>` & Durable Single-Use `cluster join <join-token>`**:
  - Execute bounded Nickel topology/policy compilation behind a single `aspen cluster init <topology.ncl>` CLI command by retaining the bounded `nickel-eval` worker subprocess (`https://seed.radicle.garden/z21miuQLqLwe1HkaMu2mEZy5fdG9F.git`) unless the pinned upstream producer proves equivalent bounded in-process limits.
  - Implement `aspen cluster join <join-token>` backed by a signed `JoinToken` binding `(audience, endpoint, role, config_epoch, expiry, nonce)` whose nonce is consumed **durably** once (safe across concurrent redemption and restart after reservation), explicitly rejecting unsigned `iroh-tickets` routing tickets. Strictly preserve `.cairn/specs/peer-bootstrap-negotiation/spec.md`: bootstrap authenticates and onboards a peer/learner only and NEVER confers Raft voter-promotion authority, which remains a separate admitted step.
- **In-Place Hot Rotation for Operational Grants ONLY (Preserving Committed-Policy Production Admission)**:
  - Keep `origin/molten`'s committed-policy production admission untouched (no production operator approvals, no approval windows, no approval reload, no expiry fail-stop; startup decision is made once per start against `source_binding_ref`, and a changed binding keeps serving under bound denial).
  - Add zero-downtime in-place hot rotation strictly for **operational UCAN grants** (`Active` → `RenewalWarning` → `ExpiredNewOpsDenied`, with immediate fail-closed enforcement on `Revoked` and zero new protected effects allowed under an expired grant), propagating latest-generation swaps cleanly via the workspace's existing **`n0-watcher 1.0.0`** primitive. Prove that a valid operational grant reload cannot alter the startup production admission decision.
- **Clean 3-Binary CLI Architecture (`aspen`, `molten-harness`, Preserved `molten` Compatibility Entrypoint) & Strictly Read-Only Status**: Introduce the public **`aspen`** primary CLI (`crates/molten-cli`) organized into <=10 top-level nouns (`dev`, `node`, `cluster`, `actor`, `dataspace`, `world`, `blob`, `trace`, `verify`, `policy`, with `aspen dev build`, `aspen dev up`, read-only `status` via `NodeStateView`, and zero `*Fixture*` commands); house all 35 `*Fixture*`, conformance, soak, and atomic Lattice runners in **`molten-harness`** (`crates/molten-harness`); and **preserve the `molten` compatibility entrypoint verbatim** for ALL accepted literal `molten reliability {evidence-bundle, verify-evidence-bundle, verify-policy-evidence, verify-production-policy, ...}`, `molten dogfood local-node`, and `molten test {catalog, remote, nixos-vm, artifact, ...}` contracts until a separate compatibility-removal change.
- **Cross-Repo Rising-Tide Boundaries**: Distinguish `OnixResearch/basalt` (policy integration) from `OnixResearch/ucan-public` (UCAN token format/issuance/renewal helpers), and track bounded `nickel-eval` worker/in-process limits upstream at `https://seed.radicle.garden/z21miuQLqLwe1HkaMu2mEZy5fdG9F.git`.

## Success Criteria

- **SC-01**: `aspen dev build` (verifying Mantle bundle readback), `aspen dev up --nodes 3` (<2s cold local dev startup), and `aspen dev deploy` run an `aspen-sdk` actor end-to-end from an unsigned dev build; compile-fail, cross-domain, and cross-cluster tests prove `DevTrustAnchor` cannot compile into or authenticate against `ProductionTrustAnchor` paths.
- **SC-02**: `aspen cluster init <topology.ncl>` compiles topology via the bounded `nickel-eval` worker in one command; `aspen cluster join <join-token>` consumes its bound nonce durably once (denying concurrent double-redemption, post-restart replay, and unsigned `iroh-tickets`) without granting Raft voter promotion.
- **SC-03**: Hot rotation of **operational UCAN grants** (propagated via `n0-watcher`) completes in place with zero dropped requests, while tests prove: (a) grant reload cannot change the startup committed-policy production decision, (b) a changed startup `source_binding_ref` stays denied, (c) expired operational grants admit zero new protected effects, and (d) explicit revocation terminates immediately fail-closed.
- **SC-04**: Primary `aspen` CLI exposes <=10 top-level nouns (including `dev build`) with zero `*Fixture*` commands (relocated to `molten-harness`), `status` performs zero filesystem/ledger mutations against a read-only state root, AND the preserved `molten` compatibility entrypoint keeps all accepted literal `molten reliability` (explicitly verifying `molten reliability verify-policy-evidence` reaches the static verifier), `molten dogfood local-node`, and `molten test` commands working verbatim.

## Out of Scope

- Reintroducing expiring production operator approvals, approval signatures, or approval-expiry fail-stop (superseded on `origin/molten` by committed environment policy + `source_binding_ref`).
- Removing or breaking legacy literal `molten reliability`, `molten dogfood`, or `molten test` compatibility commands (deferred to a separate compatibility-removal change).
- Building live Prometheus/OTLP exporters, `crates/aspen-tui`, or interactive time-travel replay debugging (owned by `add-live-observability-and-time-travel-debugger`).
- Treating `dev-ephemeral` cluster runs or peer bootstrap tokens as production authority or Raft voter promotion.

## Capabilities

### Modified Capabilities
- `node-runtime`: Preserves the full signed-production and unsigned-production rejection contract (`Nix local-build or content-addressed trust alone MUST NOT suffice. Startup MUST NOT need, read or measure the build closure.`) verbatim on fresh production startup while carving out the separate dev-only `aspen dev up` startup entry point and `dev-ephemeral-startup-receipt-v1`.

### Added Capabilities
- `operator-workflow`: Clean `aspen` <=10-noun primary CLI (including `aspen dev build`, `dev up`, `dev deploy`, `dev down`), strictly read-only `status` via `NodeStateView`, dedicated `molten-harness` binary, preserved `molten` compatibility entrypoint keeping all accepted literal `molten reliability`/`dogfood`/`test` commands intact, and single-command bounded Nickel `cluster init`.
- `authority-identity-revocation`: Non-interconvertible `DevTrustAnchor` vs `ProductionTrustAnchor` verified types with compile-fail isolation and zero-downtime hot rotation strictly for operational UCAN grants.
- `peer-bootstrap-negotiation`: Durable single-use `JoinToken` (`audience`, `endpoint`, `role`, `config_epoch`, `expiry`, `nonce`) for `cluster join` (rejecting unsigned `iroh-tickets`), strictly separate from Raft voter promotion.
- `node-runtime`: In-place operational UCAN grant reload (`n0-watcher` latest-generation propagation) that cannot mutate startup committed-policy production admission.

## Impact

- **Files (Post-C2 Vertical Crate Paths)**:
  - `crates/molten-capability-authority-core/src/` (non-interconvertible `DevTrustAnchor` / `ProductionTrustAnchor` private constructors, operational-grant hot-renewal FSM)
  - `crates/molten-catalog-upgrades-core/src/` (durable single-use `JoinToken` rules)
  - `crates/molten-cli/src/` & `crates/molten-harness/src/` (10-noun CLI including `dev build`, bounded `nickel-eval` worker invocation for `cluster init`, read-only `status`, separated fixture binary)
  - `crates/molten-runtime-shell/src/node/` (dev-only listener isolation, read-only `NodeStateView`, operational-grant in-place reload decoupled from startup committed-policy decision)
  - `docs/runtime-reference.md`, `docs/production-operator-runbooks.md`, `docs/handbook/README.md`, `README.md`
- **Upstream Rising-Tide Repos (Exact Consumed Sources)**:
  - `OnixResearch/ucan-public` (UCAN token format/issuance/renewal helpers) and `OnixResearch/basalt` (policy integration)
  - `nickel-eval` (`https://seed.radicle.garden/z21miuQLqLwe1HkaMu2mEZy5fdG9F.git`: bounded worker invocation or formally bounded in-process parity)
- **Testing**: Compile-fail anchor tests, cross-domain/cross-cluster denial tests, durable `JoinToken` concurrent-redemption + post-restart replay + voter-promotion-separation tests, operational-grant hot-rotation + immutable-startup-production-decision + expired-grant-denial + revocation tests, read-only `status` test, `dev build` + `dev up` + `dev deploy` end-to-end test, Octet zero-finding gate, `checks.doc-links`, `nix run .#cairn-validate-strict`, and `nix flake check`.
- **Non-Claims**: `dev-ephemeral` runs and CLI convenience workflows never grant production authority, alter startup committed-policy admission, or qualify external deployments.
