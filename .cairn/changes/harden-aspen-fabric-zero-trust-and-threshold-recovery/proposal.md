## Why

Admitting the optional Continuity and Workspace fabric ports (`admit-continuity-and-workspace-fabric-ports`) makes Aspen the shared distributed fabric for local workstations, headless cluster nodes, and mobile/Apple peers. Remaining local unauthenticated loopback HTTP endpoints, standing long-lived credentials, classical-only mesh key exchange, single-device root authority custody, and passive-only host telemetry leave high-value security gaps:

- Unauthenticated loopback HTTP listeners (`127.0.0.1` / `::1`) expose local Aspen fabric APIs to local SSRF, DNS-rebinding, and cross-UID lateral movement from sandboxed browsers or unprivileged processes.
- Standing credentials and classical-only `IrohPeerMesh` handshakes widen blast radius on device compromise and expose recorded mesh traffic to Harvest-Now-Decrypt-Later (HNDL) quantum adversaries.
- Single-key root authority creates both a single point of compromise and an existential operator lockout hazard if hardware fails during a network partition or Raft quorum loss.
- Passive eBPF host telemetry detects non-`/nix/store` `execve` or tampered service units after the fact without automatically containing the compromised unit, revoking its leases, or preserving a deterministic forensic replay capsule — while naive automated containment risks severing remote or console rescue paths.

Per `docs/architecture.md` and `docs/distributed-system-fabric.md`, Aspen MUST harden local transport, mesh cryptography, ephemeral capability leases, threshold root custody, offline break-glass recovery, and continuous eBPF auto-containment while keeping `molten-core` and sibling `#![no_std]` kernels strictly workload-neutral and zero-IO.

## What Changes

- **Authenticated local `AF_UNIX` transport (`SO_PEERCRED` / `SO_PEERPIDFD`):** Replace unauthenticated loopback HTTP for local Aspen fabric clients with kernel-authenticated `AF_UNIX` endpoints in `molten-transport-fabric` / `molten-fabric-transport` / `molten-node-host`. The Linux transport shell extracts `SO_PEERCRED` UID/GID/PID and race-free `SO_PEERPIDFD` cgroup/unit provenance and projects canonical in-memory peer-credential observations into `#![no_std]` `molten-capability-authority-core` policy checks, blocking local SSRF, DNS-rebinding, and cross-UID impersonation while preserving Aspen's invariant that OS/transport identity alone never grants ambient authority.
- **Hardware-attested ephemeral Aspen Capability leases (`<= 15m` TTL), hybrid PQ mesh KEX (`X25519 + ML-KEM-768`), and `<100 ms` mid-stream revocation:** Enforce a strict `<= 15m` (`900s`) hard TTL ceiling and required hardware-attestation binding on ephemeral Aspen Capability leases in `molten-capability-authority-core` and `molten-vault-core`, replacing standing credentials; layer hybrid post-quantum `X25519 + ML-KEM-768` (FIPS 203) key exchange with domain-separated BLAKE3 key derivation and downgrade refusal onto `IrohPeerMesh` (`molten/mesh-pool/2`); and enforce `<100 ms` fleet-wide mid-stream revocation propagation over `molten/observe/1` across active streams and dataspace facets.
- **FROST / Shamir `2-of-4` Threshold Root Authority, Anti-Lockout Break-Glass Offline Recovery, and Two-Phase `Audit -> Enforce` Rollout:** Extend `molten-vault-core` threshold cryptography (`2-of-4` FROST root signing + GF(256) Shamir KEK reconstruction) across four independent hardware/physical custody domains (Pixel Fold StrongBox, Mac Pro Secure Enclave, desktop YubiKey, offline metal shard). Enforce an explicit anti-lockout Break-Glass Local Recovery invariant where offline `2-of-4` reconstruction OR physical hardware-key console recovery succeeds locally with **ZERO network** and **ZERO Raft quorum**. Gate revocation of legacy loopback HTTP and standing credentials behind a mandatory two-phase `Audit -> Enforce` rollout state machine requiring bounded zero-unmigrated-caller soak receipts and a verified offline break-glass recovery drill receipt.
- **Continuous eBPF Auto-Containment, `ReplayComplete` Forensic Capsule, and Hard-Coded Protected Rescue Allowlist:** Connect Aspen's read-only continuous Linux eBPF host-observation port (`linux-ebpf-observability`) into a pure `#![no_std]` containment policy kernel and an explicitly authorized containment shell (`molten-node-host` / `molten-service-hardening-shell`) that automatically quarantines non-store `execve` or tampered units, revokes their capabilities over `molten/observe/1`, and captures a redacted `ReplayComplete` forensic capsule pinned via `molten-world-replay` + `molten-retention-core`. Embed a compile-time, non-overridable protected rescue allowlist guaranteeing auto-containment can NEVER quarantine `onixos-rescue-iroh`, local serial/TTY console paths, or break-glass local recovery paths.

## Capabilities

### New Capabilities

- `fabric-transport.local-unix-peercred-transport`: kernel-authenticated `AF_UNIX` local client transport using `SO_PEERCRED` / `SO_PEERPIDFD` UID/cgroup/unit checks against `molten-capability-authority-core`, blocking local SSRF and DNS-rebinding.
- `fabric-transport.hybrid-pq-mesh-kex`: hybrid post-quantum `X25519 + ML-KEM-768` session key exchange and downgrade refusal on `IrohPeerMesh` (`molten/mesh-pool/2`).
- `authority.ephemeral-hardware-attested-leases`: hardware-attested ephemeral Aspen Capability leases capped at `<= 15m` (`900s`) TTL replacing standing credentials, paired with `<100 ms` fleet-wide mid-stream revocation over `molten/observe/1`.
- `authority.threshold-root-and-break-glass-recovery`: `2-of-4` FROST / Shamir threshold root authority across Pixel Fold StrongBox, Mac Pro Secure Enclave, desktop YubiKey, and offline metal shard, with zero-network / zero-Raft-quorum Break-Glass Local Recovery and two-phase `Audit -> Enforce` rollout gating.
- `linux-ebpf-observability.continuous-auto-containment-capsule`: pure-core evaluation of continuous read-only eBPF host observations to quarantine non-store `execve` / tampered units, revoke capabilities, and capture redacted `ReplayComplete` forensic capsules.
- `linux-ebpf-observability.protected-rescue-allowlist`: compile-time, non-overridable protected rescue allowlist exempting `onixos-rescue-iroh`, local serial/TTY consoles, and break-glass recovery paths from auto-containment.

### Modified Capabilities

- None. Existing `molten-core` `#![no_std]` zero-IO guarantees, read-only eBPF endpoint boundaries, and default-off `onix.mesh.*` Continuity port posture remain preserved; legacy auth paths transition only through the explicit `Audit -> Enforce` state machine.

## Out of Scope

- Adding `std::os::unix`, socket syscalls, clock reads, or OS/hardware I/O into `molten-core`, `molten-capability-authority-core`, `molten-vault-core`, or other `#![no_std]` kernel crates.
- Loading, attaching, detaching, or mutating eBPF programs or bpffs state inside Aspen (OnixOS remains sole owner of eBPF program lifecycle; Aspen remains strictly a bounded read-only observation consumer and explicit containment-port caller).
- Mobile/macOS UI flows for StrongBox or Secure Enclave shard enrollment (owned by `OnixResearch/rex-android` and `OnixResearch/onix-darwin`).
- Removing or disabling the Break-Glass Local Recovery path or allowing runtime configuration to drop entries from the hard-coded protected rescue allowlist.

## Impact

- **Crates**: `crates/molten-core/src/fabric_transport/`, `crates/molten-core/src/fabric/`, `crates/molten-capability-authority-core/`, `crates/molten-authority-shell/`, `crates/molten-vault-core/`, `crates/molten-vault-shell/`, `crates/molten-fabric-crypto-identity/`, `crates/molten-transport-fabric/`, `crates/molten-fabric-transport/`, `crates/molten-node-host/`, `crates/molten-service-fsm-core/`, `crates/molten-service-hardening-shell/`, `crates/molten-world-replay/`, `crates/molten-world-snapshot/`, and `crates/molten-retention-core/`.
- **Specs**: `.cairn/specs/fabric-transport/spec.md`, `.cairn/specs/authority-identity-revocation/spec.md`, and `.cairn/specs/linux-ebpf-observability/spec.md`.
- **Verification**: pure `#![no_std]` policy, attenuation, `<= 15m` TTL, FROST/Shamir `2-of-4`, `Audit -> Enforce`, and protected-rescue-allowlist unit + Hegel property tests; live Linux `AF_UNIX` `SO_PEERCRED`/`SO_PEERPIDFD` positive/negative tests; hybrid `X25519 + ML-KEM-768` downgrade/parity tests; `<100 ms` `molten/observe/1` revocation latency fixtures; zero-network / zero-Raft-quorum break-glass offline recovery drill tests; and continuous eBPF quarantine + `ReplayComplete` forensic capsule conformance tests.
