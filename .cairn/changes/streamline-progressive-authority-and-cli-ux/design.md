## Context

With C2 (`defragment-monolith-deps-and-build-rail`), C1, C3, and C4 (`build-fabric-wasm-sdk-and-effect-runtime`) providing vertical crates (`crates/molten-cli`, `crates/molten-harness`, `crates/molten-runtime-shell`), live fabric services, and `aspen-sdk` + pinned Mantle bundles, this design streamlines developer and operator ergonomics while strictly preserving `origin/molten`'s 2026-12-02 committed-policy production admission amendment (`admit-live-raft-production-cohort`: committed environment policy + startup `source_binding_ref` decided once per start, with zero operator approval signatures, windows, or expiry fail-stop).

## Decisions

### Decision 1: Non-Interconvertible Verified Anchor Types (`DevTrustAnchor` vs `ProductionTrustAnchor`)

**Choice:** Rather than relying on an inspectable enum alone, define two distinct, non-interconvertible Rust newtypes in `crates/molten-capability-authority-core` with private constructors: `DevTrustAnchor` (constructed exclusively by the dev-cluster ephemeral CA using domain separator `aspen.trust.dev-ephemeral.v1`) and `ProductionTrustAnchor` (constructed exclusively by verified production source-gate/trust loaders using `aspen.trust.production.v1`). Isolate dev clusters onto separate state roots, keyrings, and an explicit dev-only loopback listener (`dev up --nodes N`). Add Rust `compile_fail` doctests proving production admission functions refuse `DevTrustAnchor` at compile time, plus wire-level cross-domain and cross-cluster denial tests.

**Rationale:** Moves dev/prod confusion from a runtime check to both a compile-time type error and a cryptographic domain-separation failure.

**Rejected Alternatives:**
- *Shared `TrustDomain` enum passed to production APIs*: Relies on runtime branching and allows accidental variant conflation.
- *Add `--allow-unsigned` to production node startup*: Creates a bypassable security flag.

### Decision 2: Operational-Grant-Only Hot Rotation via `n0-watcher` (Strict Separation from Startup Committed-Policy Admission)

**Choice:** Preserve `origin/molten`'s committed-policy production admission completely untouched: a node decides production admission **once per start** by matching the committed environment policy to its admitted startup `source_binding_ref` (and keeps serving in the bound denial if the binding differs). Never introduce production-approval windows or production-approval reload. Limit the hot-renewal FSM (`Active` → `RenewalWarning` → `ExpiredNewOpsDenied`, plus immediate `Revoked`) strictly to **operational UCAN grants** (e.g., 24h coordination/actor/service session grants), publishing latest-generation atomic grant swaps in-memory via the workspace's existing **`n0-watcher 1.0.0`** (`Watchable<ActiveGrantSet>`) so live adapters always observe the newest generation with zero unbounded channel buffering. At effect time, every protected operation verifies current operational grant scope, expiry, and revocation—so an expired operational grant admits zero new protected effects, while hot-rotating a fresh operational grant succeeds in place without restarting healthy quorums or ever altering the immutable startup production decision.

**Rationale:** Solves the 24h operational grant churn cleanly while strictly honoring `origin/molten`'s removal of production approvals and keeping source provenance, operational grants, and committed environment-policy admission separate.

### Decision 3: Single-Command Bounded `cluster init` (Retaining Bounded `nickel-eval` Worker) & Durable `cluster join`

**Choice:** Expose `aspen cluster init <topology.ncl>` as one CLI command that invokes the existing bounded `nickel-eval` worker subprocess (`https://seed.radicle.garden/z21miuQLqLwe1HkaMu2mEZy5fdG9F.git`, `../nickel-eval/README.md:29-36`) under strict memory/CPU/step ceilings (migrating in-process only if the pinned upstream producer proves equivalent hard limits), emitting canonical Preserves topology artifacts and a signed `JoinToken`. Bind `JoinToken` to `(audience, target_endpoint, role, config_epoch, expiry, nonce)` and persist nonce consumption **durably** inside a single atomic Redb/Raft reservation before issuing credentials so concurrent redemptions and post-restart replays fail closed. Explicitly **reject unsigned Iroh routing tickets** (`iroh_tickets::endpoint::EndpointTicket` and `iroh_blobs::ticket::BlobTicket`) as join credentials because unsigned routing tickets carry zero authority, audience, or nonce binding. Keep Raft voter promotion strictly separate from bootstrap (`cluster join` admits transport/learner onboarding only; voter promotion requires separate authorized Raft reconfiguration per `.cairn/specs/peer-bootstrap-negotiation/spec.md:19,286`).

**Rationale:** Eliminates manual 20-flag rituals without sacrificing Nickel evaluation safety bounds, unsigned-ticket security, or the separation between peer bootstrap and Raft voter authority.

### Decision 4: 3-Binary CLI Architecture (`aspen`, `molten-harness`, Preserved `molten` Compatibility Entrypoint) & Read-Only `status`

**Choice:** Per `AGENTS.md` ("Use Aspen in project descriptions and public-facing prose. Preserve literal identifiers, commands, paths, and historical records unless a separate compatibility change explicitly renames them"), separate three clear CLI roles without dropping or breaking any accepted literal `molten` requirement:
1. **`aspen` (`crates/molten-cli` primary public binary)**: Clean <=10 top-level nouns (`dev`, `node`, `cluster`, `actor`, `dataspace`, `world`, `blob`, `trace`, `verify`, `policy`), exposing **`aspen dev build`** (calling C4's pinned Mantle producer bridge with verified bundle readback and CLI help), `aspen dev up`/`deploy`/`down`, strictly read-only `status` typed against `NodeStateView` (zero filesystem/ledger writes), and **zero `*Fixture*` commands**.
2. **`molten-harness` (`crates/molten-harness`)**: Dedicated conformance, soak, `*Fixture*`, and atomic Lattice runner binary (including dynamic evidence bundlers/verifiers in C7).
3. **`molten` compatibility entrypoint**: Preserves ALL accepted literal command contracts verbatim—including `molten reliability {evidence-bundle, verify-evidence-bundle, verify-policy-evidence, verify-production-policy, ...}` (ensuring C7's static-vs-dynamic negative control reaches the real static verifier rather than failing CLI parsing), `molten dogfood local-node`, and `molten test {catalog list/view, remote, envelope build, nixos-vm shard-run, artifact install/list/view}`—leaving every accepted spec in `local-artifact-catalog`, `runtime-spine`, and `operator-workflow` untouched until a separate compatibility-removal change.

## Cross-Repo Rising-Tide Boundaries

- **`OnixResearch/ucan-public`** & **`OnixResearch/basalt`**: Route UCAN token-format, domain-separated issuance, and non-interactive renewal helper changes to `OnixResearch/ucan-public` and policy-admission integration to `OnixResearch/basalt` (narrow Kiln claims + regression tests on `main`).
- **`nickel-eval`** (`https://seed.radicle.garden/z21miuQLqLwe1HkaMu2mEZy5fdG9F.git`): Coordinate any bounded-worker CLI invocation or proven bounded in-process evaluation API upstream rather than shelling out to ambient `nickel`.

## Risks and Mitigations

- **Operational grant reload accidentally mutating startup production state**: *Mitigation*: Store `StartupProductionDecision` in an immutable `OnceLock`/read-only field populated solely at startup; add explicit negative test proving a valid operational grant reload leaves `StartupProductionDecision` and changed-binding denial untouched.
- **Double redemption of a single-use `JoinToken` under concurrent requests or crash-restart**: *Mitigation*: Persist durable nonce reservation inside Raft/Redb before credential issuance; test both concurrent race and restart-after-reservation replay refusal.

## Testing and Verification Strategy

- **Compile-Fail & Pure-Core**: Rust `compile_fail` doctests proving `DevTrustAnchor` cannot pass into `ProductionTrustAnchor` APIs; Hegel properties for operational-grant renewal FSM, expired-grant zero-new-effect enforcement, immediate revocation, and `JoinToken` binding/nonce rules.
- **Live Integration & Negative Controls**:
  - `aspen dev build` (verifying Mantle bundle readback & CLI help) → `aspen dev up --nodes 3` (<2s cold dev startup) → `aspen dev deploy` → invoke actor → `aspen dev down`;
  - Cross-domain (dev token against prod gate) and cross-cluster (dev cluster A token against dev cluster B) denials;
  - Read-only `aspen node status` against a read-only state root verifying zero file writes, plus `aspen` CLI zero-fixture contract test;
  - Preserved `molten` compatibility CLI checks proving `molten reliability verify-policy-evidence` parses and reaches the real static verifier (rejecting a dynamic bundle rather than failing CLI parsing), and proving `molten dogfood local-node` and `molten test {catalog, remote, nixos-vm, artifact}` contracts stay green;
  - `aspen cluster init <topology.ncl>` (bounded worker positive + over-bound/invalid Nickel negative) and `aspen cluster join <join-token>` (positive learner join + concurrent double-redemption denial + post-restart replay denial + unsigned `iroh-tickets` rejection + verification that join does NOT promote to Raft voter);
  - Live operational UCAN grant hot rotation (`n0-watcher` propagation) under active Raft writes + tests proving grant reload cannot alter startup production decision, changed `source_binding_ref` remains in bound denial, expired grant permits zero new protected effects, and explicit revocation denies immediately.
- **Static & Policy Gates**: `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, Octet zero-finding gates, `checks.doc-links`, `checks.readme-quickstart`, `nix run .#cairn-validate-strict`, and `nix flake check`.

## Claim and Non-Claim Boundaries

- **Claims**: Type- and wire-isolated sub-2s local dev loop with `dev build`, bounded single-command `cluster init`, durable single-use `cluster join` separated from voter promotion, operational-grant-only hot rotation decoupled from committed-policy production admission, strictly read-only `status`, and a 10-noun CLI with fixtures in `molten-harness`.
- **Non-Claims**: Local dev-mode success never certifies production security, cross-host latency, or hardware fault tolerance.
