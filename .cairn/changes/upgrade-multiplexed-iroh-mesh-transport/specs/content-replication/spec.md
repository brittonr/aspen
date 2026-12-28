## ADDED Requirements

### Requirement: Live content replication transfers verified chunks across distinct nodes with strict post-submission uncertainty
r[molten.content_replication.live_pooled_mesh_transfer] Aspen MUST provide a live `content_replication` transfer adapter (`LiveMeshTransferAdapter` in `crates/molten-transport-shell/src/replication/`) backed by handle-rooted durable `iroh-blobs` (ALPN `/iroh-bytes/4`, `Downloader`, pre-chunk Basalt/UCAN authorization, and pre-write provider `SendStream::set_affinity`) and `IrohPeerMesh` so replication deficit plans execute across distinct authenticated nodes without preloaded in-memory `BTreeMap` payloads or 4 KiB loopback fixtures. A post-transfer Bao-verified durable commit receipt establishes successful repair (a transport ACK alone is NOT durable repair, and a subsequent stream interruption after the caller already holds that verified durable commit receipt MUST NOT downgrade it). `NotDelivered` is permitted ONLY on proven pre-effect failure before any submission or consumption; a **missing or unverified terminal outcome** after possible submission or consumption (including a lost final ACK after receiver commit) MUST classify strictly as `Uncertain`, MUST retain the deficit without blind automatic retry, and MUST reconcile the receiver's independently verified durable state before scheduling any further transfer attempt.

#### Scenario: Replication plan repairs missing replica across distinct nodes
- GIVEN node A holding a verified content manifest and chunks and node B reporting a replication deficit for that content
- WHEN the live `content_replication` shell executes the admitted repair plan
- THEN node B streams and Bao-verifies the chunks from node A into its durable store and emits a verified repair receipt.

#### Scenario: Lost final ACK after receiver commit classifies strictly as Uncertain and requires durable state reconciliation
- GIVEN a live replication transfer where node B commits the Bao-verified blob durably and a planted fault drops the final ACK before node A receives it (plus a separate pre-dial admission denial before submission)
- WHEN the transfer shell normalizes each outcome
- THEN only the proven pre-effect denial classifies as `NotDelivered`, while the lost-ACK transfer classifies strictly as `Uncertain`, retains the deficit without automatic retry, and clears only after reconciling node B's verified durable inventory.
