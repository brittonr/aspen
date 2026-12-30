## Why

Recent fleet integration waves (`271124367`, `8779fd603`, `076dea2d4`) exposed three recurring failure classes across Aspen/Molten's world-receipt, GC-coordination, and source-gate trust boundaries:

1. **Ad-hoc JSON identity drift across Nickel, Rust, and Steel Scheme:** `molten rising-tide` receipts, `molten-fabric-time` schedules, `molten mantle-coord` GC leases/fences/receipts and Flake-Replay indexes, and `source-gate-trust.json` currently serialize and hash over ad-hoc JSON strings. Subtle differences in `b3:` prefixing, key ordering, integer/float formatting, or whitespace cause digest mismatches between Nickel (`onix-core`), Rust (`molten`/`mantle`/`onix`/`kiln`), and Steel Scheme (`aspen` actors), forcing reactive hotfixes like `8779fd603` (`accept single b3: prefix`).
2. **Self-referential signature verification hazard in `source-gate-trust`:** Loading a trust document whose verifying public key is deserialized alongside the signed claims permits signature theater unless the trust root is pinned outside the untrusted payload at the Rust type level and enforced statically.
3. **Hand-maintained shadow structs and unverified CLI/JSON contracts:** Domain types (`QuorumAuthPolicy`, `RisingTidePolicy`, `MantleGcLease`, `FlakeReplayRecord`) are hand-written in multiple repositories, and downstream OnixOS systemd units and Nushell scripts invoke `molten` CLI subcommands/flags without a machine-verified contract, allowing nonexistent flags or schema drift to survive until live host activation.

Moving Aspen's world receipts, schedules, coordination records, and trust documents onto Kamacite canonical Preserves (`kamacite-preserves-packed-canonical-v2` / `vein_envelope`), pinning `source-gate-trust` verification through `noble-admit-core` + `PinnedTrustRoot`, consuming Kamacite `vein`-generated `#![no_std]` domain types, and exporting locked `molten` CLI/JSON contracts shifts all three defect classes left to compile time.

## What Changes

- **Kamacite canonical Preserves envelopes (`kamacite-preserves-packed-canonical-v2` / `vein_envelope`) across Aspen world receipts and coordination state:**
  - Wrap `molten rising-tide` receipts, `molten-fabric-time` canonical schedules/events, `molten mantle-coord` GC leases/fences/receipts and Flake-Replay indexes, and `source-gate-trust` envelopes in `kamacite-preserves-packed-canonical-v2` / `vein_envelope` canonical Preserves framing via `crates/molten-preserves-core/` and `crates/molten-preserves-shell/`.
  - Guarantee bit-identical BLAKE3 identity across Nickel (`onix-core`), Rust (`molten`/`mantle`/`onix`/`kiln`), and Steel Scheme (`aspen` actors in `crates/molten-engine-shell/` and `crates/molten-dataspace-core/`) using canonical lowercase 64-hex BLAKE3 digests (no ad-hoc JSON canonicalization or duplicate `b3:` prefix drift).
- **`noble-admit-core` + compile-time `PinnedTrustRoot` newtype in `source-gate-trust`:**
  - Adopt `noble-admit-core` for `#![no_std]` cryptographic trust-root admission in `source-gate-trust` verification paths (`crates/molten-capability-authority-core/`, `crates/molten-authority-shell/`, `crates/molten-cli/src/cli/ops/node/lifecycle/mantle.rs`, `crates/molten-cli/src/cli/runtime/rewrite/ops.rs`, `crates/molten-cli/src/cli/ops/nixosvm/ops/observe.rs`, `crates/molten-runtime-policy-shell/`).
  - Introduce an unforgeable `PinnedTrustRoot` newtype that MUST NOT implement `serde::Deserialize` from untrusted payload bytes and can only be constructed from an operator-pinned or hardware-attested trust anchor.
  - Enforce a workspace Octet static ban (`crates/molten-octet/`) prohibiting signature verification against a public key deserialized from the same untrusted struct or bypassing `PinnedTrustRoot`.
- **Kamacite `vein`-generated `#![no_std]` Rust domain types and locked `molten` CLI/JSON contract exports:**
  - Replace hand-maintained Rust duplicates of `QuorumAuthPolicy`, `RisingTidePolicy`, `MantleGcLease`, and `FlakeReplayRecord` with Kamacite `vein`-generated `#![no_std]` Rust domain types while keeping `#![no_std]` purity and deterministic serialization parity.
  - Export a versioned, BLAKE3-pinned `molten` CLI & JSON/Preserves contract artifact (`contracts/molten-cli-contract.v1.json` generated/checked via `molten contract export --check`) enumerating subcommands, flags, argument types, exit codes, and output envelope schemas for compile-time verification by `onixcomputer/onix-core`.

## Impact

- **Cross-Repo Dependencies & Consumers:**
  - **Upstream producers:** `OnixResearch/kamacite` (`kamacite-core`, `kamacite-preserves-packed-canonical-v2`, `vein_envelope`, generated `#![no_std]` Rust domain types) and `OnixResearch/noble-lang` (`noble-admit-core`).
  - **Downstream consumers:** `onixcomputer/onix-core` (`compiled-cli-contracts-kamacite-policies-and-kvm-shadow-boot` validates OnixOS units/scripts against Aspen's exported `molten` CLI/JSON contract and shares bit-identical Preserves digests) and `OnixResearch/kiln` (`shared-capability-primitives-and-octet-theater-bans` shares canonical `Blake3Hex64` and Octet anti-theater rules).
- **Files:**
  - `crates/molten-core/` (Kamacite Preserves identity bindings, `#![no_std]` domain type re-exports)
  - `crates/molten-preserves-core/`, `crates/molten-preserves-shell/` (`kamacite-preserves-packed-canonical-v2` / `vein_envelope` codec & Steel Scheme bridge)
  - `crates/molten-evidence-proof-core/src/mantle_coord.rs`, `crates/molten-cli/src/cli/evidence/mantle_coord.rs`, `crates/molten-cli/src/cli/evidence/rising_tide.rs`
  - `crates/molten-fabric-time/src/canonical/` (`records.rs`, `events.rs`)
  - `crates/molten-capability-authority-core/`, `crates/molten-authority-shell/`, `crates/molten-runtime-policy-shell/` (`noble-admit-core` + `PinnedTrustRoot`)
  - `crates/molten-cli/src/cli/ops/node/lifecycle/mantle.rs`, `crates/molten-cli/src/cli/runtime/rewrite/ops.rs`, `crates/molten-cli/src/cli/ops/nixosvm/ops/observe.rs`
  - `crates/molten-engine-shell/src/execution/mod.rs`, `crates/molten-dataspace-core/` (Steel Scheme Preserves parity)
  - `crates/molten-octet/` (Octet lint banning untrusted-payload pubkey verification)
  - `contracts/molten-cli-contract.v1.json`, `crates/molten-cli/src/main/root/` (`molten contract export --check`)
  - `tests/mantlecoordcli.rs`, `tests/risingtidecli.rs`, cross-language Preserves golden corpus tests
- **Testing:**
  - Cross-language golden vector tests verifying bit-identical `kamacite-preserves-packed-canonical-v2` bytes and BLAKE3 digests across Rust (`molten`), Steel Scheme actor evaluator, and Nickel fixtures
  - Negative compile-fail (`trybuild`) and Octet lint tests proving `PinnedTrustRoot` cannot be deserialized from untrusted payloads and self-referential pubkey verification is rejected
  - `#![no_std]` target build check (`cargo check --no-default-features`) for `molten-core`, `molten-evidence-proof-core`, `molten-capability-authority-core`, and `molten-preserves-core`
  - `molten contract export --check` drift test against `contracts/molten-cli-contract.v1.json`
  - `cargo test --test mantlecoordcli --test risingtidecli` plus negative DENY tests on tampered envelopes, double `b3:` prefixes, and unpinned trust roots
