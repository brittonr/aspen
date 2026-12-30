## Context

Aspen already depends on `kamacite-core` in `crates/molten-core/` (e.g., `crates/molten-core/src/world_merge/migration/identity.rs` uses `encode_typed_preserves`, `PreservesSchema`, and `PreservesLimits`) and maintains `crates/molten-preserves-core/` and `crates/molten-preserves-shell/`. However, four high-value operational surfaces still bypass Kamacite canonical Preserves and `vein`-generated schemas:

1. `molten rising-tide` (`crates/molten-cli/src/cli/evidence/rising_tide.rs`) and `molten-fabric-time` (`crates/molten-fabric-time/src/canonical/{records,events}.rs`) emit ad-hoc JSON receipts and schedule records whose BLAKE3 hashes depend on JSON serializer formatting rather than canonical Preserves binary framing.
2. `molten mantle-coord` (`crates/molten-evidence-proof-core/src/mantle_coord.rs`, `crates/molten-cli/src/cli/evidence/mantle_coord.rs`) defines hand-written `MantleGcLease`, `MantleGcPlan`, `FlakeReplayRecord`, and `FlakeReplayIndex` structs and ad-hoc JSON receipt formatting, leading to `b3:` prefix and fence-ordering edge cases across `onix-core` and `kiln`.
3. `source-gate-trust` (`source-gate-trust.json` read/written across `crates/molten-cli/src/cli/ops/node/lifecycle/mantle.rs`, `crates/molten-cli/src/cli/runtime/rewrite/ops.rs`, `crates/molten-cli/src/cli/ops/nixosvm/ops/observe.rs`, and `crates/molten-runtime-policy-shell/`) lacks a compile-time `PinnedTrustRoot` boundary and `noble-admit-core` admission path, leaving verification vulnerable to trusting a public key carried inside the same untrusted JSON document.
4. `molten-cli` exposes subcommands and JSON outputs directly invoked by OnixOS systemd services and Nushell scripts (`onixos-mantle-gc.nu`, `fleet-rising-tide.ncl`, `onixos-converged.ncl`) without exporting a locked CLI/JSON contract schema that `onix-core` can verify at build time.

## Decisions

### Decision: Standardize all world receipts, schedules, coordination records, and trust envelopes on `kamacite-preserves-packed-canonical-v2` / `vein_envelope`

**Choice:** Encode every `molten rising-tide` receipt, `molten-fabric-time` schedule/event record, `molten mantle-coord` GC lease/fence/receipt and Flake-Replay index entry, and `source-gate-trust` bundle inside a Kamacite `vein_envelope` carrying `kamacite-preserves-packed-canonical-v2` canonical binary bytes, and compute all content-addressed BLAKE3 identities strictly over the canonical Preserves payload bytes with domain-separated tags.

**Rationale:** Preserves canonical binary encoding (`kamacite-preserves-packed-canonical-v2`) defines a unique byte representation independent of map insertion order, whitespace, or language runtime. Hashing canonical Preserves bytes instead of ad-hoc JSON eliminates identity drift across Nickel (`onix-core`), Rust (`molten`/`mantle`/`onix`/`kiln`), and Steel Scheme (`aspen` actors), while still allowing human-readable JSON projections to be derived losslessly from the envelope without ever serving as the hash preimage.

### Decision: Enforce TCB trust-root pinning via `noble-admit-core` and a non-deserializable `PinnedTrustRoot` newtype backed by an Octet static ban

**Choice:** Route `source-gate-trust` cryptographic verification through `#![no_std]` `noble-admit-core` accepting `&PinnedTrustRoot`, where `PinnedTrustRoot` intentionally does NOT implement `serde::Deserialize` (or Preserves untrusted payload decoding) and can only be constructed by an audited trust-anchor loader (`PinnedTrustRoot::from_compiled_anchor` or `PinnedTrustRoot::from_attested_store`). Add a workspace Octet rule in `crates/molten-octet/` rejecting any signature verification call whose key argument originates from the same deserialized untrusted payload or bypasses `PinnedTrustRoot`.

**Rationale:** Runtime checks alone cannot prevent future regressions where a helper accidentally extracts `payload.public_key` and passes it to `verify(&payload.public_key, &payload.sig, &payload.body)`. Making `PinnedTrustRoot` non-deserializable turns self-referential key trust into a Rust compile error, while the Octet rule closes raw cryptographic-primitive bypasses in shell/CLI crates.

### Decision: Consume Kamacite `vein`-generated `#![no_std]` Rust domain types as the single source of truth

**Choice:** Replace hand-authored Rust definitions of `QuorumAuthPolicy`, `RisingTidePolicy`, `MantleGcLease`, and `FlakeReplayRecord` with Kamacite `vein`-generated `#![no_std]` Rust types imported into `molten-core`, `molten-capability-authority-core`, and `molten-evidence-proof-core`, keeping behavioral methods in thin domain extension modules (`#[repr]` / wrapper impls) rather than forked DTO structs.

**Rationale:** Generating these four cross-repo structures directly from Kamacite schemas guarantees field-level and invariant-level equivalence across Aspen, Kiln (`kiln-fleet-core`), and `onix-core` Nickel policy contracts, eliminating semantic drift and duplicate validation code while preserving Aspen's `#![no_std]` core invariant.

### Decision: Export a deterministic, locked `molten` CLI and JSON/Preserves contract manifest from `molten-cli`

**Choice:** Add a deterministic `molten contract export --format json [--check]` command backed by introspection of `molten-cli`'s Clap command tree and Kamacite envelope schemas, writing a locked `contracts/molten-cli-contract.v1.json` artifact checked in CI and pinned by BLAKE3 digest for consumption by `onixcomputer/onix-core`.

**Rationale:** `onix-core` systemd units and Nushell scripts fail late on live hosts whenever a `molten` subcommand flag, positional argument, or JSON field changes. Exporting the locked CLI/JSON contract directly from `molten-cli`'s compiled parser makes flag/schema divergence a build-time error in `onix-core` rather than a post-deploy outage.

## Risks / Trade-offs

- **Legacy `source-gate-trust.json` migration window:** Existing nodes may hold legacy JSON `source-gate-trust.json` files during rollout. Mitigation: support explicit, read-only legacy inspection only under a bounded `--legacy-audit` diagnostic mode while making production verification fail-closed on canonical `kamacite-preserves-packed-canonical-v2` envelopes signed under a `PinnedTrustRoot`.
- **Steel Scheme Preserves FFI/runtime parity:** Steel Scheme actors must decode and encode `kamacite-preserves-packed-canonical-v2` without floating-point or symbol/string coercion mismatches. Mitigation: bind Steel Scheme actors to `molten-preserves-core` via a single native Preserves value bridge and gate CI on a shared golden corpus covering Rust, Steel Scheme, and Nickel encodings.
- **Kamacite codegen toolchain coupling:** Upgrading Kamacite schema versions could regenerate `#![no_std]` Rust types and temporarily break downstream callers. Mitigation: pin Kamacite revision and schema hashes in `contracts/` and require `molten contract export --check` plus cross-repo compatibility tests before bumping pins.
