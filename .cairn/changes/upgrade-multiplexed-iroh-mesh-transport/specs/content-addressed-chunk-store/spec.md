## ADDED Requirements

### Requirement: Durable iroh-blobs storage streams verified payloads exceeding control-frame bounds
r[molten.content_store.durable_iroh_blobs_streaming] Aspen MUST back its live `iroh-blobs` content store adapter in `crates/molten-transport-shell` with handle-rooted durable storage anchored strictly through `NodeStateRoot`'s open-directory capability handle (surviving root-path replacement without display-path reconstruction, rather than in-memory `MemStore`, raw path-reconstructed `FsStore::load`, or local file-copy stubs `publish_iroh_blobs`). Payloads and Raft snapshots exceeding `max_frame_bytes` (64 KiB) MUST travel as BLAKE3 content references over control streams with Bao-verified chunk streaming over ALPN `/iroh-bytes/4`, gated by pre-chunk Basalt/UCAN authorization (`AbortReason::Permission` on denial) and provider-side `SendStream::set_affinity` applied before the first bulk write so direct-only transfers fail closed or pause rather than silently spilling onto relay egress on direct-path loss, persisting across node restarts and failing closed on digest corruption.

#### Scenario: Multi-megabyte snapshot streams, survives root-path replacement, and persists across restart
- GIVEN two admitted nodes with handle-rooted durable `/iroh-bytes/4` stores anchored through their respective `NodeStateRoot` directory handles
- WHEN node A publishes a >1 MiB canonical snapshot blob, its outer filesystem root path is replaced/moved while the handle remains bound, node A sends the BLAKE3 ref to node B, and node B fetches it and restarts
- THEN node A serves from its bound handle without path-reconstruction drift, node B verifies the Bao integrity tree against the exact BLAKE3 ref, and node B reads back byte-identical content after restart.

#### Scenario: Tampered chunk stream, unauthorized fetch, or direct-path loss on direct-only bulk affinity fails closed
- GIVEN a remote peer streaming corrupted chunk bytes for a requested BLAKE3 content reference, an unauthorized peer requesting a blob, or a direct-only bulk >64 KiB transfer whose direct path is severed mid-transfer
- WHEN the receiver validates the Bao stream or the provider enforces pre-chunk authorization and pre-write stream affinity
- THEN corrupted chunks fail with a typed integrity error without durable commit, unauthorized fetches abort with `AbortReason::Permission` before streaming any chunk, and direct-only bulk transfers emit zero bytes onto relay egress.
