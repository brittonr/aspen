# Pinned Tcb Source Gate Trust Specification

## Purpose

Defines the `pinned-tcb-source-gate-trust` capability.

## Requirements

### Requirement: source-gate-trust verification uses noble-admit-core with a compile-time PinnedTrustRoot newtype
r[molten.trust.noble_admit_core_and_pinned_trust_root] Aspen MUST perform `source-gate-trust` verification through `#![no_std]` `noble-admit-core` and a dedicated `PinnedTrustRoot` newtype in `molten-capability-authority-core`. `PinnedTrustRoot` MUST NOT implement `serde::Deserialize` or any untrusted Preserves payload decoder; it MUST only be constructible via audited pinned-anchor constructors bound to compiled TCB roots or hardware-attested operator trust anchors. Every `source-gate-trust` verification entrypoint across `molten-authority-shell`, `molten-runtime-policy-shell`, and `molten-cli` (`ops/node/lifecycle/mantle.rs`, `runtime/rewrite/ops.rs`, `ops/nixosvm/ops/observe.rs`) MUST accept `&PinnedTrustRoot` and verify the `kamacite-preserves-packed-canonical-v2` envelope through `noble-admit-core` fail-closed.

#### Scenario: Valid source-gate-trust envelope verifies under a compiled PinnedTrustRoot via noble-admit-core
- GIVEN a canonical `kamacite-preserves-packed-canonical-v2` `source-gate-trust` envelope signed by the operator's pinned root key and a `PinnedTrustRoot` constructed via the audited TCB root loader
- WHEN `molten-authority-shell` and `molten-cli` verify the envelope via `noble-admit-core`
- THEN verification MUST succeed and yield a typed `AdmittedSourceGateTrust` witness bound to the `PinnedTrustRoot` fingerprint and envelope BLAKE3 digest.

#### Scenario: Self-signed or untrusted-key source-gate-trust envelope denies fail-closed
- GIVEN a `source-gate-trust` envelope signed by an attacker-generated keypair whose public key is embedded inside the untrusted payload itself
- WHEN the verification pipeline evaluates the envelope against the operator's `PinnedTrustRoot` via `noble-admit-core`
- THEN verification MUST fail closed with an untrusted-signer / root-mismatch error
- AND `PinnedTrustRoot` MUST fail to compile (`trybuild` negative test) if any caller attempts to deserialize it from untrusted JSON or Preserves bytes.

### Requirement: Octet statically bans signature verification against public keys deserialized from the same untrusted payload
r[molten.trust.octet_ban_self_referential_pubkey_verify] Aspen's workspace Octet rules (`crates/molten-octet/`) MUST statically forbid any signature verification callsite that passes a public key field extracted from a deserialized untrusted payload struct into a cryptographic verifier without routing through `PinnedTrustRoot` and `noble-admit-core`. Violations MUST fail CI with an explicit rule diagnostic naming the offending file, symbol, and required `PinnedTrustRoot` remediation.

#### Scenario: Octet gate rejects a regression verifying a signature with payload-embedded pubkey
- GIVEN a fixture Rust module in `crates/molten-octet/` that deserializes an untrusted `SourceGateTrustPayload { pubkey, body, signature }` and invokes a signature verifier with `&payload.pubkey`
- WHEN the workspace Octet check runs against the fixture
- THEN Octet MUST fail with a non-zero exit code and emit the self-referential-pubkey-verification rule diagnostic referencing `PinnedTrustRoot`.

#### Scenario: Audited PinnedTrustRoot + noble-admit-core verification passes Octet cleanly
- GIVEN the production `source-gate-trust` verifier passing an out-of-band `&PinnedTrustRoot` into `noble-admit-core`
- WHEN the workspace Octet check runs on the crate
- THEN Octet MUST pass with zero self-referential verification findings and zero suppression annotations.
