## Context

`admit-continuity-and-workspace-fabric-ports` registers optional Continuity and Workspace fabric ports (`onix.mesh.continuity.dataspace.v1`, `onix.mesh.drop.v1`, `onix.mesh.lease.v1`, `onix.mesh.lens.v1`) over `IrohPeerMesh` (`molten/mesh-pool/2`) and `molten/observe/1` while keeping `molten-core` and `molten-node-host` strictly workload-neutral. Hardening the entire Aspen fabric to zero-trust posture requires closing four interlocking threat classes without violating Aspen's `#![no_std]` zero-IO pure-core discipline or introducing single-point operator lockout risks:

1. Local client transport authentication (`AF_UNIX` + `SO_PEERCRED` / `SO_PEERPIDFD`) replacing unauthenticated loopback HTTP (`127.0.0.1` / `::1`).
2. Ephemeral hardware-attested capability leases (`<= 15m` TTL), hybrid post-quantum (`X25519 + ML-KEM-768`) key exchange on `IrohPeerMesh` (`molten/mesh-pool/2`), and `<100 ms` fleet-wide mid-stream revocation over `molten/observe/1`.
3. `2-of-4` FROST / Shamir threshold root authority across four hardware/physical custody domains, paired with an anti-lockout Break-Glass Offline Local Recovery invariant (zero network, zero Raft quorum) and a two-phase `Audit -> Enforce` rollout state machine.
4. Continuous read-only Linux eBPF host observation wired into explicit auto-containment quarantine, capability revocation, and `ReplayComplete` forensic capsule capture, strictly bounded by a compile-time non-overridable protected rescue allowlist.

Aspen already provides strong foundations in `molten-vault-core` (`#![no_std]` GF(256) Shamir `k`-of-`n` KEK splitting with BLAKE3 commitments in `crates/molten-vault-core/src/threshold.rs` and TPM2/UKI silicon-to-commit sealing in `silicon_to_commit.rs`), `molten-capability-authority-core`, `molten-fabric-crypto-identity`, `molten-world-replay`, and `linux-ebpf-observability`. This change composes and hardens those layers under explicit canonical contracts.

## Decisions

### 1. Replace unauthenticated loopback HTTP with `SO_PEERCRED` / `SO_PEERPIDFD` authenticated local `AF_UNIX` transport

**Choice:** Introduce a canonical local transport profile (`molten.fabric.local-unix-peercred.v1`) in `molten-transport-fabric` / `molten-fabric-transport` and `molten-node-host` using filesystem-permissioned `AF_UNIX` stream sockets instead of loopback TCP/HTTP listeners for local Aspen fabric clients:
- At `accept()` time, the Linux imperative transport shell reads kernel-verified `SO_PEERCRED` (`uid`, `gid`, `pid`) and, on kernels supporting `SO_PEERPIDFD`, acquires a race-free peer `pidfd` to resolve the peer's cgroup v2 path class and systemd unit identifier without PID-reuse races (failing closed if `pidfd` verification or cgroup/unit lookup diverges from `SO_PEERCRED` or exceeds policy bounds).
- The shell projects an immutable, redacted canonical record (`LocalPeerCredentialObservation`: verified `uid`, `gid`, canonicalized cgroup/unit class ref, listener socket generation, and kernel-auth mechanism tag — never raw `pidfd` handles or ambient file paths) into `#![no_std]` `molten-capability-authority-core`.
- `molten-capability-authority-core` evaluates `(LocalPeerCredentialObservation, requested_port, capability_proofset)` in pure code: kernel-verified UID/cgroup/unit MUST match the admitted local-client policy and capability holder binding. Consistent with the `fabric-transport` identity-separation contract (`molten.fabric_transport.identity_separation`), OS peer credentials authenticate local transport provenance and block SSRF, DNS-rebinding, and cross-UID impersonation, but NEVER substitute for explicit scoped capability authorization.
- In `Enforce` mode, unauthenticated loopback HTTP (`127.0.0.1` / `::1`) fabric control/data listeners MUST NOT bind, and any local request lacking kernel-verified `AF_UNIX` peer provenance denies fail-closed.

**Rationale:** Loopback HTTP cannot distinguish a privileged local service unit from a browser tab exploited via DNS-rebinding or local SSRF. Kernel-enforced `SO_PEERCRED` + `SO_PEERPIDFD` binds every local client connection to kernel-verified UID, cgroup, and unit identity while keeping `molten-core` and `molten-capability-authority-core` 100% `#![no_std]` and free of `std::os::unix`.

### 2. Enforce hardware-attested ephemeral capability leases (`<= 15m` TTL), hybrid `X25519 + ML-KEM-768` mesh KEX, and `<100 ms` mid-stream revocation

**Choice:** Harden both capability lifetime and mesh transport cryptography across `molten-capability-authority-core`, `molten-vault-core`, `molten-fabric-crypto-identity`, and `molten-transport-fabric`:
- **Ephemeral `<= 15m` hardware-attested leases:** Enforce a strict `#![no_std]` upper bound `MAX_EPHEMERAL_LEASE_TTL_SECS = 900` (`15m`) on all production Aspen Capability leases (replacing standing credentials and long-lived static tokens). Minting or renewing a lease requires fresh hardware-attestation evidence bound to the request digest from an admitted hardware root (`TPM2/UKI silicon-to-commit`, Pixel Fold StrongBox, Mac Pro Secure Enclave, or YubiKey PIV/FIDO2). Any lease with `ttl > 900s`, missing expiry, missing hardware-attestation cohort ref, or standing-credential token kind MUST deny fail-closed in `Enforce` mode.
- **Hybrid post-quantum key exchange (`X25519 + ML-KEM-768`) on `IrohPeerMesh` (`molten/mesh-pool/2`):** Define a canonical hybrid PQ transport profile (`molten.transport.hybrid-kex.x25519-mlkem768.v1`) layered on `IrohPeerMesh` (`molten/mesh-pool/2`) session setup. Both peers perform classical `X25519` ECDH and FIPS 203 `ML-KEM-768` encapsulation/decapsulation bound to the peer endpoint identities, protocol version, and transcript hash, deriving session keys via domain-separated BLAKE3 KDF (`aspen-mesh-hybrid-kex-v1`). Pure `#![no_std]` handshake state validation in `molten-core/src/fabric_transport/` enforces exact suite negotiation and fails closed on classical-only downgrade, truncated ciphertext, or transcript mismatch.
- **`<100 ms` fleet-wide mid-stream revocation over `molten/observe/1`:** Emit canonical signed revocation records (targeting a lease ref, hardware attestation key, principal, delegation, or unit) on a dedicated priority lane of `molten/observe/1`. Connected healthy `IrohPeerMesh` stream owners and `molten-dataspace-core` facets MUST observe, validate, fence active streams, retract lease-bound assertions, and emit canonical revocation-enforcement receipts carrying bounded monotonic propagation/enforcement latency telemetry targeting `<100 ms` fleet-wide p99 across healthy connected peers, without waiting for the `<= 15m` lease TTL to expire.

**Rationale:** Pairing `<= 15m` hardware-attested leases with `<100 ms` push revocation closes both connected-peer and partitioned-peer exposure windows, while `X25519 + ML-KEM-768` protects `molten/mesh-pool/2` traffic against HNDL without sacrificing classical cryptographic strength.

### 3. Split root authority with `2-of-4` FROST / Shamir threshold custody and guarantee zero-network / zero-Raft-quorum Break-Glass Local Recovery

**Choice:** Extend `molten-vault-core` (`crates/molten-vault-core/src/threshold.rs` and new FROST threshold-signing coordinator primitives) and `molten-capability-authority-core` so Aspen's root authority requires a `2-of-4` threshold quorum across four physically distinct custody domains:

| Shard Index | Custody Domain | Hardware / Physical Backing | Online / Offline Class |
| --- | --- | --- | --- |
| `1` | Mobile personal device | Pixel Fold StrongBox | Interactive biometric / hardware |
| `2` | Workstation enclave | Mac Pro Secure Enclave | Interactive hardware enclave |
| `3` | Removable hardware token | Desktop YubiKey (PIV / FIDO2) | Physical presence touch |
| `4` | Air-gapped backup | Offline metal shard | Air-gapped physical backup |

- Root authority operations (root policy rotation, trust-anchor admission, emergency root-key re-issuance, and cluster KEK reconstruction) MUST require at least `k = 2` distinct valid shares/partial signatures bound to a single canonical commitment digest. Fewer than `2` shares, duplicate share indices, mismatched commitments, or unattested shares deny fail-closed and zeroize all intermediate key buffers.
- **Anti-Lockout Break-Glass Local Recovery Invariant:** Aspen MUST guarantee that local host/vault recovery NEVER depends on fleet reachability or consensus liveness. Specifically, an operator with physical console access can execute Break-Glass Local Recovery using EITHER:
  1. Offline `2-of-4` threshold reconstruction (for example, offline metal shard + desktop YubiKey, or any two of the four shards presented locally), OR
  2. Physical hardware-key console recovery (admitted YubiKey / local hardware recovery key verified directly against the locally sealed root commitment on disk/TPM).
- Both recovery paths execute inside a local-only state machine (`molten-vault-core` + `molten-node-host` local recovery runner) with **ZERO network I/O (`IrohPeerMesh` disabled/not required)** and **ZERO Raft consensus quorum (`molten-raft-runtime` not required)**. Successful break-glass verification mints a strictly local, single-node, non-delegable, `<= 15m` recovery capability scoped to unseal/repair/re-enrol and appends an immutable local break-glass audit receipt (tagged for delayed reconciliation to `molten/observe/1` once connectivity returns).

**Rationale:** Threshold custody prevents any single lost or compromised device from taking over the fleet, while the zero-network / zero-Raft-quorum break-glass invariant guarantees that catastrophic partition, total Raft quorum loss, or buggy policy rollout can NEVER permanently lock the operator out of their own machines.

### 4. Enforce a mandatory Two-Phase `Audit -> Enforce` rollout before revoking legacy auth

**Choice:** Model hardening cutover in `#![no_std]` `molten-capability-authority-core` as an explicit monotonic host/cohort rollout state machine with two non-skippable phases:
1. **`Audit` phase (initial rollout posture):** `AF_UNIX` `SO_PEERCRED`/`SO_PEERPIDFD`, ephemeral `<= 15m` hardware-attested leases, hybrid `X25519 + ML-KEM-768`, and `2-of-4` threshold root validation execute in parallel with legacy loopback HTTP and standing credentials. Every request that would fail under `Enforce` emits a canonical `ZeroTrustAuditShadowReceipt` naming the caller unit/peer, legacy auth mechanism, and remediation class without interrupting live service.
2. **Promotion Gate (`Audit -> Enforce`):** Transitioning a host or fleet cohort to `Enforce` MUST fail closed unless two canonical prerequisites are verified in pure policy:
   - A bounded `Audit` soak receipt confirming zero unmigrated critical local/mesh callers within the configured soak window (unless explicitly waived by a `2-of-4` threshold root approval receipt), AND
   - A fresh, verified **Break-Glass Local Recovery Drill Receipt** proving that offline zero-network / zero-Raft-quorum recovery succeeded on the target generation/cohort.
3. **`Enforce` phase:** Unauthenticated loopback HTTP listeners, standing credentials, classical-only mesh handshakes, and single-key root mutations are revoked fail-closed, while the Break-Glass Local Recovery path remains unconditionally active. Explicit rollback from `Enforce` back to `Audit` remains permitted via `2-of-4` threshold approval or authenticated Break-Glass Local Recovery.

**Rationale:** Revoking legacy auth in a single step risks cascading self-lockout across unmigrated units or untested recovery hardware. Requiring both a clean `Audit` soak and a verified offline break-glass drill receipt makes cutover provably safe.

### 5. Wire continuous eBPF host observation into pure auto-containment + `ReplayComplete` forensic capsule with a hard-coded protected rescue allowlist

**Choice:** Extend Aspen's read-only continuous Linux eBPF host-observation port (`linux-ebpf-observability`) with an opt-in, explicitly capability-gated Auto-Containment Pipeline while preserving OnixOS's sole ownership of BPF program loading and lifecycle:
- **Pure containment policy (`#![no_std]` in `molten-service-fsm-core` / `molten-capability-authority-core`):** Consumes bounded canonical eBPF observation windows (`execve` executable path class / store-closure provenance, binary digest drift, unit/cgroup identity) and evaluates deterministic containment predicates:
  - Non-`/nix/store` `execve` originating from an Aspen-managed service cgroup/unit, OR
  - Tampered unit/binary digest mismatch against the admitted Onix/Aspen generation manifest.
- **Hard-Coded Protected Rescue Allowlist (compile-time invariant):** Before emitting any quarantine or revocation plan, the pure evaluator checks a compile-time `const` non-overridable allowlist (`PROTECTED_RESCUE_ALLOWLIST`) compiled directly into the `#![no_std]` core:
  - `onixos-rescue-iroh` (out-of-band Iroh rescue service/cgroup)
  - Local serial and TTY console units/paths (`serial-getty@*`, `getty@tty*`, local emergency/rescue console cgroups)
  - Break-glass local recovery binaries and cgroups (`aspen-break-glass-recovery`, physical hardware-key console recovery paths)
  No runtime config, policy manifest, remote peer message, or Raft command may remove or override an entry in `PROTECTED_RESCUE_ALLOWLIST`. If a trigger matches a protected rescue entry, the pure evaluator MUST return `ContainmentDecision::ProtectedRescueExempt` — emitting a critical audit alert and optional read-only forensic capture, and NEVER quarantining, freezing, killing, or revoking break-glass rescue access.
- **Imperative containment & forensic shell (`molten-node-host` / `molten-service-hardening-shell` / `molten-world-replay`):** For non-protected offending units, and only when the host holds explicit `ContainmentAuthority` (never ambient from telemetry alone), the shell atomically executes:
  1. **Quarantine** the offending unit/cgroup via the host containment port (freeze/network-isolate without mutating BPF loader state);
  2. **Revoke** all active ephemeral Aspen Capability leases, `AF_UNIX` sessions, `IrohPeerMesh` streams, and `molten-dataspace-core` assertions bound to that unit over `molten/observe/1` (`<100 ms` SLO);
  3. **Capture a `ReplayComplete` forensic capsule** via `molten-world-replay` + `molten-world-snapshot` + `molten-retention-core`, bundling the triggering bounded eBPF window, active authority/revocation receipts, redacted unit/cgroup/digest metadata, and deterministic replay boundary refs under a pinned forensic retention hold — strictly excluding raw secrets, private keys, and unredacted command-line/payload bytes per `linux_ebpf_observability.confidentiality`.

**Rationale:** Automated containment stops lateral movement from compromised units in milliseconds and preserves deterministic replay forensics before evidence disappears, while the compile-time `PROTECTED_RESCUE_ALLOWLIST` makes it structurally impossible for a false positive or adversarial eBPF trigger to sever operator rescue channels.

## Functional core / imperative shell split

- **Pure core (`#![no_std]` + `alloc`, zero-IO, `#![forbid(unsafe_code)]`):**
  - `molten-core/src/fabric_transport/`: `molten.fabric.local-unix-peercred.v1` descriptor validation, `molten.transport.hybrid-kex.x25519-mlkem768.v1` suite negotiation, transcript binding, and downgrade-refusal laws.
  - `molten-capability-authority-core`: pure `LocalPeerCredentialObservation` policy verification, `<= 15m` (`900s`) ephemeral lease TTL ceiling and hardware-attestation binding, `<100 ms` revocation record matching/cleanup planning, `Audit -> Enforce` rollout state machine, and compile-time `PROTECTED_RESCUE_ALLOWLIST` + eBPF containment decision laws.
  - `molten-vault-core`: `2-of-4` FROST threshold signing verification/aggregation inputs, GF(256) Shamir KEK splitting/reconstruction (`threshold.rs`), BLAKE3 commitment verification, zeroization invariants, and zero-network / zero-Raft-quorum Break-Glass Local Recovery verification state machine.
  - `molten-retention-core` + `molten-service-fsm-core`: forensic `ReplayComplete` capsule retention hold eligibility and deterministic service-quarantine FSM transitions.
- **Imperative shell (`std` adapters and `molten-node-host`):**
  - `molten-transport-fabric` / `molten-fabric-transport`: Linux `AF_UNIX` listener/client adapter extracting `SO_PEERCRED` and `SO_PEERPIDFD` + cgroup/unit metadata; `IrohPeerMesh` (`molten/mesh-pool/2`) hybrid `X25519 + ML-KEM-768` handshake execution and `molten/observe/1` priority revocation fan-out.
  - `molten-vault-shell` / `molten-fabric-crypto-identity`: hardware attestation adapters (TPM2/UKI, StrongBox/Secure Enclave verification codecs, YubiKey PIV/FIDO2 local console reader) and offline zero-network / zero-Raft-quorum Break-Glass Local Recovery CLI/console runner.
  - `molten-node-host` / `molten-service-hardening-shell` / `molten-world-replay`: host `Audit -> Enforce` policy loading, continuous read-only eBPF observation polling, capability-gated cgroup/unit quarantine adapter, and `ReplayComplete` forensic capsule persistence with Mantle CAS / retention-hold pinning.

## Dependencies

- **Recorded Cairn graph dependency (`metadata.json` `depends_on`):**
  - `admit-continuity-and-workspace-fabric-ports` (active): registers the optional Continuity/Workspace fabric ports over `IrohPeerMesh` (`molten/mesh-pool/2`), `molten-capability-authority-core` biometric UCAN leases, `molten/observe/1` mid-stream revocation, and `WorldCommit` / `molten-retention-core` GC-root holds; transitively anchors `distributed-system-fabric-boundary`, `fabric-transport-session-runtime`, `fabric-observability-integrity-runtime`, `authority-identity-revocation`, `add-world-commit-replication-and-retention`, and `extract-no-std-dataspace-authority-and-protocol-kernels`.
- **Archived foundations relied upon:**
  - `add-linux-ebpf-observability-adapter` (archived): defines the bounded read-only Linux eBPF host-observation adapter and confidentiality/non-claim contract.
  - Existing `molten-vault-core` threshold KEK and silicon-to-commit primitives (`crates/molten-vault-core/src/threshold.rs`, `silicon_to_commit.rs`).

## Risks / Trade-offs

- **Operator lockout during zero-trust cutover:** Premature revocation of loopback HTTP or standing credentials or a buggy threshold config could strand a host. Mitigated by (1) mandatory two-phase `Audit -> Enforce` promotion requiring both clean soak receipts and a verified offline Break-Glass Local Recovery drill receipt, and (2) the zero-network / zero-Raft-quorum local recovery invariant.
- **False-positive eBPF auto-containment cutting rescue access:** An unexpected rescue binary or emergency shell could trigger non-store `execve` rules. Mitigated by the compile-time, non-overridable `PROTECTED_RESCUE_ALLOWLIST` inside `#![no_std]` core unconditionally exempting `onixos-rescue-iroh`, local serial/TTY consoles, and break-glass recovery paths.
- **PID-reuse races on local `AF_UNIX` peer inspection:** Reading `/proc/<pid>/cgroup` from `SO_PEERCRED` PID alone is vulnerable to PID recycling if the client exits rapidly. Mitigated by preferring kernel `SO_PEERPIDFD` to pin the process descriptor before reading cgroup/unit metadata and failing closed on any handle mismatch or vanished peer.
- **Partitioned peers exceeding the `<100 ms` revocation SLO:** Disconnected peers cannot observe `molten/observe/1` broadcasts while partitioned. Mitigated by explicitly scoping the `<100 ms` SLO to connected healthy peers while capping maximum offline exposure via the strict `<= 15m` (`900s`) ephemeral hardware-attested lease TTL ceiling.
- **PQ handshake CPU/bandwidth overhead:** `ML-KEM-768` adds ~1.2 KiB per key exchange round-trip; mitigated by running hybrid KEX at `IrohPeerMesh` session establishment and rekey boundaries rather than per frame, preserving high-throughput multiplexed streaming over `molten/mesh-pool/2`.
