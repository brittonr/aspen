# Kamacite Preserves World Receipts Specification

## Purpose

Defines the `kamacite-preserves-world-receipts` capability.

## Requirements

### Requirement: World receipts, schedules, coordination records, and trust bundles use canonical Kamacite Preserves v2 envelopes
r[molten.preserves.kamacite_envelope_canonical_v2] Aspen MUST encode all `molten rising-tide` receipts, `molten-fabric-time` schedules and event logs, `molten mantle-coord` GC leases/fences/receipts and Flake-Replay indexes, and `source-gate-trust` artifacts as Kamacite `vein_envelope` values serialized with `kamacite-preserves-packed-canonical-v2`. Content-addressed BLAKE3 identities MUST be computed strictly over the canonical Preserves binary bytes (never over ad-hoc JSON text), formatted as canonical lowercase 64-character hexadecimal digests with at most one optional `b3:` prefix only where explicitly declared by the wire schema. Non-canonical encodings, duplicate `b3:b3:` prefixes, uppercase hex digests, or trailing unconsumed bytes MUST be rejected fail-closed in `#![no_std]` `molten-preserves-core`.

#### Scenario: Canonical Preserves v2 envelope round-trips with identical BLAKE3 identity
- GIVEN a `molten rising-tide` receipt, a `molten-fabric-time` schedule, a `molten mantle-coord` GC lease/receipt, and a `source-gate-trust` bundle constructed via `molten-preserves-core`
- WHEN each artifact is encoded into a `vein_envelope` using `kamacite-preserves-packed-canonical-v2` and decoded back into its typed domain representation
- THEN re-encoding MUST produce byte-for-byte identical Preserves output and an identical lowercase 64-hex BLAKE3 digest
- AND JSON projection outputs derived for operator inspection MUST carry the exact Preserves envelope digest without recomputing a JSON hash.

#### Scenario: Non-canonical Preserves bytes, ad-hoc JSON hash drift, or malformed digest prefixes deny fail-closed
- GIVEN a tampered `vein_envelope` containing non-canonical Preserves map ordering, trailing garbage bytes, an uppercase BLAKE3 digest, or a double-prefixed `b3:b3:` digest
- WHEN `molten-preserves-core` validates and decodes the envelope
- THEN decoding MUST return a typed fail-closed validation error
- AND MUST NOT fall back to ad-hoc JSON parsing or digest recomputation.

### Requirement: Nickel, Rust, and Steel Scheme actors share bit-identical Preserves BLAKE3 identity
r[molten.preserves.steel_rust_nickel_blake3_parity] Aspen MUST expose the `molten-preserves-core` `kamacite-preserves-packed-canonical-v2` encoder/decoder directly to Steel Scheme actors (`crates/molten-engine-shell/src/execution/mod.rs`, `crates/molten-dataspace-core/`, and `src/harness/steel/executor.rs`) so that Nickel (`onix-core`), Rust (`molten`/`mantle`/`onix`/`kiln`), and Steel Scheme (`aspen` actors) produce bit-identical canonical Preserves bytes and identical BLAKE3 digests for every shared receipt, schedule, GC lease, Flake-Replay record, and trust bundle. A shared cross-language golden corpus MUST verify zero byte divergence across all three runtimes in CI.

#### Scenario: Rust, Steel Scheme, and Nickel fixtures produce bit-identical Preserves bytes and BLAKE3 digests
- GIVEN a canonical golden corpus containing `RisingTidePolicy` receipts, `fabric_time` schedules, `MantleGcLease` records, `FlakeReplayRecord` entries, and `source-gate-trust` envelopes exported from Kamacite Nickel schemas
- WHEN the same corpus is encoded by Rust (`molten-preserves-core`), evaluated and re-encoded by a Steel Scheme actor (`molten-engine-shell`), and compared against the Nickel-exported `kamacite-preserves-packed-canonical-v2` reference bytes
- THEN all three runtimes MUST emit bit-identical binary payloads and identical lowercase 64-hex BLAKE3 identities.

#### Scenario: Steel Scheme actor rejects untyped ad-hoc JSON receipt injection
- GIVEN a Steel Scheme actor receiving a raw JSON map or unframed string purporting to be a `rising-tide` receipt or `mantle-coord` lease without a valid `kamacite-preserves-packed-canonical-v2` `vein_envelope`
- WHEN the actor invokes the Preserves verification bridge in `molten-engine-shell`
- THEN verification MUST deny fail-closed with a schema-envelope mismatch diagnostic
- AND MUST NOT coerce or re-hash the JSON map as a valid world receipt.

### Requirement: Mantle GC coordination and Rising-Tide CLI/core pipelines emit and verify Preserves envelopes fail-closed
r[molten.preserves.mantle_coord_and_rising_tide_envelopes] `molten mantle-coord` (`crates/molten-evidence-proof-core/src/mantle_coord.rs`, `crates/molten-cli/src/cli/evidence/mantle_coord.rs`) and `molten rising-tide` (`crates/molten-cli/src/cli/evidence/rising_tide.rs`) MUST persist and exchange GC leases, fence tokens, GC receipts, Flake-Replay index entries, and Rising-Tide verification receipts as signed/digest-bound `vein_envelope` records. Fence ordering, lease expiration, and digest binding MUST be verified over the canonical Preserves envelope before granting GC clearance or emitting a PASS verdict.

#### Scenario: Mantle GC coordination verifies canonical Preserves lease and fence before approving sweep
- GIVEN an active `MantleGcLease` and monotonically increasing fence token encoded as `kamacite-preserves-packed-canonical-v2` `vein_envelope` records in `molten mantle-coord`
- WHEN `molten mantle-coord` evaluates a GC plan and emits a GC receipt
- THEN `molten-evidence-proof-core` MUST validate canonical envelope integrity, single-prefix lowercase BLAKE3 digests, and fence monotonicity before returning `GcSafetyDecision::Allow`
- AND the emitted GC receipt MUST reference the exact canonical Preserves digest of the lease and Flake-Replay index.

#### Scenario: Stale fence or mutated Flake-Replay envelope denies GC sweep fail-closed
- GIVEN a `molten mantle-coord` request whose GC lease envelope has a stale fence token or a single-byte mutation inside its `FlakeReplayRecord` Preserves payload
- WHEN `molten mantle-coord` evaluates GC safety
- THEN the evaluator MUST deny fail-closed without mutating store state
- AND diagnostics MUST identify the exact envelope digest mismatch or fence violation.
