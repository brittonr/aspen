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

### Requirement: IrohPeerMesh enforces hybrid post-quantum X25519 + ML-KEM-1024 + ML-DSA-87 + LMS/HSS transport loaded from proof-carrying .npkg v3 bundles
r[molten.fabric_transport.hybrid_pq_mesh_key_exchange] Aspen MUST layer hybrid post-quantum key exchange (`X25519` ECDH + FIPS 203 `ML-KEM-1024`) paired with FIPS 204 `ML-DSA-87` peer/session signature verification and NIST SP 800-208 `LMS/HSS` stateful hash-based root/epoch anchor verification under canonical profile `molten.transport.hybrid-pq.x25519-mlkem1024-mldsa87-lmshss.v1` onto `IrohPeerMesh` (`molten/mesh-pool/2`) session establishment and rekeying. Session keys MUST derive from both the classical `X25519` shared secret and the `ML-KEM-1024` shared secret bound to peer endpoint identities, verified `ML-DSA-87` and `LMS/HSS` signatures, protocol version, and canonical handshake transcript via domain-separated BLAKE3 KDF (`aspen-mesh-hybrid-pq-v1`). The `ML-KEM-1024`, `ML-DSA-87`, and `LMS/HSS` kernels MUST be loaded from fat `x86_64`+`aarch64` **`.npkg v3`** crypto bundles (per `OnixResearch/noble-lang` `admit-npkg-v3-fleet-security-tcb`) admitted in-process via `#![no_std]` `NoStdLeanKernel` (`NLD1` proof replay, ~1.5 ms target budget). Pure `#![no_std]` handshake-profile and bundle-admission validation in `molten-core/src/fabric_transport/` MUST reject unproved `.unpkg` bundles, corrupted `NLD1` proof streams, classical-only or lower-parameter (`ML-KEM-768`-only) downgrade attempts, unknown suites, invalid `ML-DSA-87`/`LMS/HSS` signatures, malformed or truncated KEM ciphertexts, and transcript mismatches fail-closed in `Enforce` mode, while running identically across live and deterministic-simulation transport adapters.

#### Scenario: Proof-carrying .npkg v3 hybrid X25519 + ML-KEM-1024 + ML-DSA-87 + LMS/HSS handshake establishes a protected IrohPeerMesh session
- GIVEN two authorized peers loading fat `x86_64`+`aarch64` `.npkg v3` crypto bundles admitted in-process via `#![no_std]` `NoStdLeanKernel` (`NLD1` replay, ~1.5 ms) and negotiating `molten.transport.hybrid-pq.x25519-mlkem1024-mldsa87-lmshss.v1` over `IrohPeerMesh` (`molten/mesh-pool/2`)
- WHEN both peers complete `X25519` ECDH and `ML-KEM-1024` encapsulation/decapsulation and verify `ML-DSA-87` peer signatures plus `LMS/HSS` (NIST SP 800-208) root/epoch anchor signatures over matching canonical transcript hashes
- THEN the session derives hybrid post-quantum keys via domain-separated BLAKE3 KDF and activates multiplexed stream framing
- AND records a canonical handshake receipt binding the exact hybrid suite identifier and `.npkg v3` bundle proof digest without exposing secret material.

#### Scenario: Unproved .unpkg bundle, PQ downgrade, or malformed ML-KEM-1024 / ML-DSA-87 / LMS/HSS material denies fail-closed
- GIVEN a peer operating in `Enforce` mode requiring `molten.transport.hybrid-pq.x25519-mlkem1024-mldsa87-lmshss.v1` backed by `NoStdLeanKernel`-verified `.npkg v3` bundles
- WHEN the host encounters an unproved `.unpkg` crypto bundle or corrupted `NLD1` proof, or a remote peer offers a classical-only or `ML-KEM-768`-only suite, omits `ML-KEM-1024` key share bytes, or supplies a corrupted ciphertext, invalid `ML-DSA-87`/`LMS/HSS` signature, or mismatched transcript
- THEN `NoStdLeanKernel`, `molten-core/src/fabric_transport/`, and the `IrohPeerMesh` shell deny bundle admission or session establishment before admitting any application stream
- AND emit canonical downgrade- or proof-denial evidence without falling back to `.unpkg` or classical-only key exchange.
