## ADDED Requirements

### Requirement: Continuous read-only eBPF host observation drives capability-gated auto-containment and ReplayComplete forensic capsules
r[linux_ebpf_observability.continuous_auto_containment_capsule] Aspen MUST support wiring its continuous read-only Linux eBPF host-observation port into a pure `#![no_std]` containment-policy evaluator (`molten-capability-authority-core` / `molten-service-fsm-core`) and an explicitly capability-gated containment shell (`molten-node-host` / `molten-service-hardening-shell`) without weakening the read-only eBPF observation boundary (`linux_ebpf_observability.boundary`: OnixOS remains sole owner of BPF program loading and lifecycle, and raw telemetry alone grants no ambient mutation authority). When an admitted auto-containment policy detects a non-`/nix/store` `execve` from an Aspen-managed unit or a tampered unit/binary digest mismatch on a non-protected unit, the containment shell holding explicit `ContainmentAuthority` MUST (1) quarantine the offending unit/cgroup, (2) immediately revoke all active Aspen Capability leases, local sessions, `IrohPeerMesh` streams, and dataspace assertions held by that unit over `molten/observe/1`, and (3) capture a redacted `ReplayComplete` forensic capsule via `molten-world-replay` + `molten-world-snapshot` pinned under a `molten-retention-core` forensic hold.

#### Scenario: Non-store execve or tampered unit triggers quarantine, revocation, and ReplayComplete forensic capsule
- GIVEN an Aspen node with an admitted continuous Linux eBPF observation profile and an explicit `ContainmentAuthority` auto-containment policy active
- WHEN the read-only eBPF observation port delivers a complete bounded window reporting a non-`/nix/store` `execve` or tampered binary digest inside a non-protected managed service unit
- THEN the pure evaluator emits a canonical quarantine-and-revoke plan, the shell quarantines the unit and broadcasts capability revocation on `molten/observe/1`
- AND captures a canonical `ReplayComplete` forensic capsule pinned by `molten-retention-core` with all secrets, private keys, and unapproved raw payloads redacted per the `linux_ebpf_observability.confidentiality` contract.

#### Scenario: Missing ContainmentAuthority or partial/corrupt eBPF window denies automatic quarantine
- GIVEN a continuous eBPF observation feed emitting a partial/lossy window or running on a node without explicit `ContainmentAuthority`
- WHEN the auto-containment policy evaluates the observation
- THEN Aspen emits a canonical containment-audit finding and MUST NOT execute ambient unit quarantine or BPF mutation
- AND preserves read-only observation semantics.

### Requirement: A hard-coded compile-time protected rescue allowlist unconditionally exempts rescue and break-glass paths from eBPF auto-containment
r[linux_ebpf_observability.protected_rescue_allowlist] Aspen MUST embed a hard-coded, compile-time, non-overridable protected rescue allowlist (`PROTECTED_RESCUE_ALLOWLIST`) inside its `#![no_std]` containment-policy core unconditionally exempting: (1) `onixos-rescue-iroh`, (2) local serial and TTY console recovery units/paths (`serial-getty@*`, `getty@tty*`, local emergency/rescue console cgroups), and (3) break-glass local recovery paths (`aspen-break-glass-recovery` and physical hardware-key console recovery paths). Runtime configuration, host policy reloads, remote control-plane commands, or Raft updates MUST NOT remove, weaken, or bypass any entry in `PROTECTED_RESCUE_ALLOWLIST`. When an eBPF containment trigger matches any protected rescue entry, the pure evaluator MUST return `ContainmentDecision::ProtectedRescueExempt`, emitting a high-priority audit alert and optional read-only forensic capture while NEVER quarantining, freezing, killing, or revoking break-glass rescue access for that unit.

#### Scenario: eBPF anomaly targeting onixos-rescue-iroh or local serial/TTY console cannot quarantine rescue access
- GIVEN an active auto-containment policy observing a non-`/nix/store` `execve` or anomaly attributed to `onixos-rescue-iroh`, a local serial/TTY console unit, or a break-glass local recovery process
- WHEN the pure containment evaluator checks `PROTECTED_RESCUE_ALLOWLIST`
- THEN it returns `ContainmentDecision::ProtectedRescueExempt` and emits a critical audit alert plus optional read-only forensic evidence
- AND executes zero quarantine, freeze, kill, or rescue-access revocation actions against the protected unit.

#### Scenario: Runtime policy reload attempting to strip protected rescue allowlist entries denies fail-closed
- GIVEN a host policy manifest or remote configuration update attempting to override, empty, or remove `onixos-rescue-iroh`, local serial/TTY consoles, or break-glass recovery paths from the protected rescue allowlist
- WHEN policy admission validates the update
- THEN admission denies fail-closed with a specific protected-rescue-invariant violation
- AND the compile-time `PROTECTED_RESCUE_ALLOWLIST` remains intact and enforced.
