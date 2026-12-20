## ADDED Requirements

### Requirement: Local Aspen fabric clients authenticate via kernel-verified AF_UNIX SO_PEERCRED and SO_PEERPIDFD instead of unauthenticated loopback HTTP
r[molten.fabric_transport.local_unix_peercred_transport] Aspen MUST provide a canonical kernel-authenticated local `AF_UNIX` transport profile (`molten.fabric.local-unix-peercred.v1`) replacing unauthenticated loopback HTTP (`127.0.0.1` / `::1`) for local Aspen fabric clients. On Linux, the imperative transport shell MUST extract kernel-verified `SO_PEERCRED` (`uid`, `gid`, `pid`) and race-free `SO_PEERPIDFD` cgroup/unit provenance at `accept()` time and project a canonical in-memory `LocalPeerCredentialObservation` into `#![no_std]` `molten-capability-authority-core` with zero `std::os::unix` or syscall I/O in `molten-core`. Policy admission MUST verify that the kernel-verified UID, cgroup class, and service unit match admitted local-client bindings and the presented capability proofset; OS peer credentials alone MUST NOT grant ambient authority. Once promoted to `Enforce` mode, unauthenticated loopback HTTP listeners MUST NOT bind, blocking local SSRF, DNS-rebinding, and cross-UID impersonation fail-closed.

#### Scenario: Kernel-verified local service unit connects over AF_UNIX with scoped capability
- GIVEN an Aspen node running with `molten.fabric.local-unix-peercred.v1` enabled and an authorized local service unit connecting over the local `AF_UNIX` socket
- WHEN the transport shell extracts matching `SO_PEERCRED` and `SO_PEERPIDFD` UID, cgroup, and unit provenance and submits `LocalPeerCredentialObservation` plus a valid scoped capability proofset to `molten-capability-authority-core`
- THEN local transport admission succeeds and binds the session to the verified UID/cgroup/unit and active socket generation
- AND emits a canonical redacted local-admission receipt without exposing raw file descriptors or ambient host paths.

#### Scenario: Local SSRF, DNS-rebinding loopback HTTP, or mismatched UID/cgroup denies fail-closed
- GIVEN an Aspen node operating in `Enforce` mode
- WHEN a sandboxed or unauthorized local process attempts an unauthenticated loopback HTTP request (`127.0.0.1` / `::1`) or connects to the `AF_UNIX` socket from an unadmitted UID, cgroup, unit, or raced `pidfd`
- THEN loopback HTTP is unavailable and `molten-capability-authority-core` denies the mismatched `AF_UNIX` connection fail-closed before command dispatch
- AND emits canonical local-transport denial evidence identifying the UID/cgroup/unit or mechanism mismatch.

### Requirement: IrohPeerMesh enforces hybrid post-quantum X25519 + ML-KEM-768 key exchange with downgrade refusal
r[molten.fabric_transport.hybrid_pq_mesh_key_exchange] Aspen MUST layer hybrid post-quantum key exchange (`X25519 + ML-KEM-768`, FIPS 203) under canonical profile `molten.transport.hybrid-kex.x25519-mlkem768.v1` onto `IrohPeerMesh` (`molten/mesh-pool/2`) session establishment and rekeying. Session keys MUST derive from both the classical `X25519` shared secret and the `ML-KEM-768` shared secret bound to peer endpoint identities, protocol version, and canonical handshake transcript via domain-separated BLAKE3 KDF. Pure `#![no_std]` handshake-profile negotiation in `molten-core/src/fabric_transport/` MUST reject classical-only downgrade attempts, unknown suites, malformed or truncated KEM ciphertexts, and transcript mismatches fail-closed in `Enforce` mode, while running identically across live and deterministic-simulation transport adapters.

#### Scenario: Hybrid X25519 + ML-KEM-768 handshake establishes a protected IrohPeerMesh session
- GIVEN two authorized peers negotiating `molten.transport.hybrid-kex.x25519-mlkem768.v1` over `IrohPeerMesh` (`molten/mesh-pool/2`)
- WHEN both peers complete `X25519` ECDH and `ML-KEM-768` encapsulation/decapsulation with matching canonical transcript hashes
- THEN the session derives hybrid post-quantum keys via domain-separated BLAKE3 KDF and activates multiplexed stream framing
- AND records a canonical handshake receipt binding the exact hybrid suite identifier without exposing secret material.

#### Scenario: Classical-only downgrade or malformed ML-KEM-768 ciphertext denies fail-closed
- GIVEN a peer operating in `Enforce` mode requiring `molten.transport.hybrid-kex.x25519-mlkem768.v1`
- WHEN a remote peer offers a classical-only suite, omits `ML-KEM-768` key share bytes, or supplies a corrupted ciphertext or mismatched transcript
- THEN `molten-core/src/fabric_transport/` and the `IrohPeerMesh` shell deny session establishment before admitting any application stream
- AND emit canonical downgrade-denial evidence without falling back to classical-only key exchange.
