## ADDED Requirements

### Requirement: Production Aspen Capability leases are hardware-attested, ephemeral (<= 15m TTL), and revocable mid-stream within <100 ms over molten/observe/1
r[molten.authority.ephemeral_hardware_attested_leases] Aspen MUST replace standing credentials with hardware-attested ephemeral Aspen Capability leases enforced in `#![no_std]` `molten-capability-authority-core` and `molten-vault-core`. Every production capability lease MUST carry a finite TTL strictly bounded by `<= 15m` (`900s`) and verifiable hardware-attestation evidence bound to the request digest from an admitted hardware root (TPM2/UKI silicon-to-commit, iPhone Apple Secure Enclave + Face ID via `onix-darwin` / `onix-mesh-ffi`, Mac Pro Apple Silicon Secure Enclave, physical FIDO2/YubiKey, or optional secondary Android/Pixel Fold StrongBox). Any standing credential, unbounded lease, lease with `ttl > 900s`, or unattested lease request MUST deny fail-closed in `Enforce` mode. Revoking an active lease, hardware key, principal, delegation, or unit MUST broadcast a canonical signed revocation event on the priority lane of `molten/observe/1`, and connected healthy peers MUST fence active `IrohPeerMesh` (`molten/mesh-pool/2`) streams and retract bound `molten-dataspace-core` assertions mid-stream targeting `<100 ms` fleet-wide p99 propagation and enforcement without waiting for lease expiry.

#### Scenario: Hardware-attested ephemeral lease <= 15m admits and revokes mid-stream within <100 ms
- GIVEN a client presenting valid hardware attestation evidence and requesting a scoped Aspen Capability lease with `ttl = 600s` (`<= 900s`)
- WHEN `molten-capability-authority-core` admits the lease and the authority subsequently publishes a signed revocation record on `molten/observe/1`
- THEN connected healthy peers fence the active `IrohPeerMesh` stream and retract dependent dataspace assertions within the `<100 ms` SLO window
- AND emit canonical revocation-enforcement receipts carrying bounded latency telemetry while refusing reconnects with that lease token.

#### Scenario: Standing credential, TTL > 15m, or missing hardware attestation denies fail-closed
- GIVEN a node operating in `Enforce` mode
- WHEN a caller presents a legacy standing credential, requests a lease with `ttl = 901s`, or omits verifiable hardware attestation evidence
- THEN `molten-capability-authority-core` denies admission fail-closed before granting any capability or stream facet
- AND emits canonical lease-denial evidence identifying the TTL ceiling, standing-credential, or attestation violation.

### Requirement: Root authority requires 2-of-4 FROST / Shamir threshold custody with zero-network, zero-Raft-quorum Break-Glass Local Recovery
r[molten.authority.threshold_root_and_break_glass_recovery] Aspen MUST split root authority custody across four independent hardware and physical domains using `2-of-4` FROST threshold signing for root authority actions and `2-of-4` GF(256) Shamir secret sharing (`molten-vault-core::threshold`) for cluster KEK reconstruction: (1) iPhone Apple Secure Enclave + Face ID via `onix-darwin` / `onix-mesh-ffi` (primary pocket approver), (2) Mac Pro Apple Silicon Secure Enclave, (3) physical FIDO2/YubiKey, and (4) offline metal/paper recovery shard, while retaining optional Android/Pixel Fold StrongBox enrollment as a secondary approver. Root policy rotation, trust-anchor updates, and KEK reconstruction MUST require at least `2` valid distinct shares verified against canonical BLAKE3 commitments, denying `<2` shares, duplicate indices, or tampered shares fail-closed while zeroizing all intermediate key material. To prevent operator lockout, Aspen MUST unconditionally preserve a Break-Glass Local Recovery path where EITHER offline `2-of-4` threshold reconstruction OR physical hardware-key console recovery succeeds locally with ZERO network connectivity and ZERO Raft consensus quorum, minting a single-node, non-delegable, `<= 15m` local recovery capability and recording a durable tamper-evident break-glass audit receipt.

#### Scenario: Any 2-of-4 threshold shards authorize root action while 1-of-4 denies
- GIVEN a root trust-anchor rotation or KEK unseal request evaluated by `molten-vault-core` and `molten-capability-authority-core`
- WHEN two distinct valid shards (for example, iPhone Apple Secure Enclave + Face ID and physical FIDO2/YubiKey, or Mac Pro Apple Silicon Secure Enclave and offline metal/paper recovery shard) verify against the canonical commitment
- THEN the threshold operation succeeds and emits a canonical threshold-quorum receipt without persisting raw shard payloads
- AND presenting only one shard, duplicate shard indices, or a corrupted shard denies fail-closed and zeroizes intermediate buffers.

#### Scenario: Break-Glass Local Recovery succeeds with zero network and zero Raft quorum
- GIVEN a host completely isolated from the network with `IrohPeerMesh` unavailable and Raft consensus quorum lost
- WHEN an operator invokes Break-Glass Local Recovery at the local console using offline `2-of-4` shard reconstruction OR an admitted physical hardware recovery key
- THEN local verification succeeds without issuing any network dial or Raft consensus RPC
- AND mints a strictly local, non-delegable, `<= 15m` recovery capability while persisting a tamper-evident local break-glass audit receipt queued for post-recovery observation on `molten/observe/1`.

### Requirement: Zero-trust enforcement transitions through a mandatory two-phase Audit -> Enforce rollout gate
r[molten.authority.two_phase_audit_to_enforce_rollout] Aspen MUST gate revocation of legacy unauthenticated loopback HTTP, standing credentials, classical-only or unproved-`.unpkg` mesh handshakes, and single-key root authority behind an explicit two-phase `Audit -> Enforce` rollout state machine in `#![no_std]` `molten-capability-authority-core`. During the `Audit` phase, Aspen MUST evaluate all zero-trust checks in shadow mode and emit canonical migration-audit receipts for legacy callers without breaking live traffic. Promoting a host or cohort from `Audit` to `Enforce` MUST fail closed unless pure policy verifies BOTH (1) a bounded `Audit` soak receipt confirming zero unmigrated critical callers (or an explicit `2-of-4` threshold waiver receipt) AND (2) a fresh verified offline Break-Glass Local Recovery drill receipt bound to the target generation. Controlled rollback from `Enforce` to `Audit` MUST remain permitted via `2-of-4` threshold approval or authenticated Break-Glass Local Recovery.

#### Scenario: Promotion from Audit to Enforce succeeds only after clean soak and verified offline recovery drill
- GIVEN a host cohort running in `Audit` phase with a passing bounded soak receipt (zero unmigrated critical callers) and a verified zero-network/zero-Raft Break-Glass Local Recovery drill receipt for the active generation
- WHEN an authorized promotion command evaluates the `Audit -> Enforce` transition
- THEN `molten-capability-authority-core` transitions the cohort to `Enforce`, revoking legacy loopback HTTP and standing credentials
- AND emits a canonical rollout-enforcement receipt binding both prerequisite evidence digests.

#### Scenario: Skipping Audit phase or omitting break-glass recovery drill receipt denies Enforce promotion
- GIVEN a host cohort attempting to enter `Enforce` mode directly without a clean `Audit` soak receipt OR without a verified offline Break-Glass Local Recovery drill receipt
- WHEN rollout policy evaluates the transition
- THEN promotion denies fail-closed and the host remains in `Audit` mode
- AND diagnostics identify the missing soak or break-glass recovery drill prerequisite.

### Requirement: molten-capability-authority-core decision gates support mechanical #![no_std] lowering into proof-carrying .npkg v3 bundles with Lean 4.35 Anti-Lockout and non-escalation proofs
r[molten.authority.npkg_v3_decision_gate_lowering] Aspen MUST keep `molten-capability-authority-core`'s pure `#![no_std]` security decision gates (ephemeral lease TTL/attestation admission, `2-of-4` threshold quorum and zero-network Break-Glass Local Recovery Anti-Lockout gating, `Audit -> Enforce` rollout promotion, and `PROTECTED_RESCUE_ALLOWLIST` exemption) mechanically lowerable via `OnixResearch/noble-lang` `tools/noble-nostd-to-nssa` (per `admit-npkg-v3-fleet-security-tcb`) into fat `x86_64`+`aarch64` **`.npkg v3`** policy bundles carrying **Lean 4.35 Anti-Lockout and non-escalation proofs**. When admitting a lowered `.npkg v3` authority decision-gate bundle, `molten-authority-shell` and `molten-node-host` MUST verify the bundle in-process via `#![no_std]` `NoStdLeanKernel` (`NLD1` replay, ~1.5 ms target budget) before activation, and MUST deny unproved `.unpkg` artifacts, corrupted `NLD1` proof transcripts, or bundles lacking the required Lean 4.35 Anti-Lockout or non-escalation theorems fail-closed.

#### Scenario: Mechanically lowered molten-capability-authority-core .npkg v3 bundle passes NoStdLeanKernel NLD1 replay with Anti-Lockout and non-escalation proofs
- GIVEN a fat `x86_64`+`aarch64` `.npkg v3` decision-gate bundle mechanically lowered from `#![no_std]` `molten-capability-authority-core` via `tools/noble-nostd-to-nssa` carrying Lean 4.35 Anti-Lockout and non-escalation proofs
- WHEN `molten-authority-shell` admits the bundle through in-process `#![no_std]` `NoStdLeanKernel` (`NLD1` replay within the ~1.5 ms budget)
- THEN bundle admission succeeds and activates the verified decision-gate kernel with deterministic input/output parity against the Rust `#![no_std]` core
- AND emits a canonical proof-admission receipt binding the `.npkg v3` digest and verified Lean 4.35 theorem identifiers.

#### Scenario: Unproved .unpkg policy bundle or missing Lean 4.35 Anti-Lockout / non-escalation proof denies fail-closed
- GIVEN an unproved `.unpkg` authority bundle, a `.npkg v3` bundle with corrupted `NLD1` proof bytes, or a bundle missing either the Lean 4.35 Anti-Lockout or non-escalation theorem
- WHEN `molten-authority-shell` evaluates bundle admission via `#![no_std]` `NoStdLeanKernel`
- THEN admission denies fail-closed without activating or replacing the currently verified decision-gate kernel
- AND emits canonical proof-rejection diagnostics identifying the `.unpkg` or Lean 4.35 proof failure while keeping static Break-Glass Local Recovery unaffected.
