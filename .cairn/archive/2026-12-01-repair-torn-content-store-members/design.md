## Context

The ledger and the chunk store are content-addressed: a member's file name is its content ref, so the expected bytes of an existing member are known whenever the same content is imported or written again. Both stores wrote a new member with `LocalStoreRoot::write` (create, truncate, write, no synchronization) and checked an existing member strictly, failing on bytes that do not decode to the member's ref. A power loss before writeback leaves the member empty or truncated, and every later import of the same content fails. `LocalStoreRoot::publish_new` and `publish` already provide synchronized-stage publication without and with replacement (`node_state::publication::publish_regular_file`).

## Decisions

### Decision: One member-publication helper in the local store
**Choice:** `StorageRoot::publish_content_member(path, bytes, verify) -> ContentMember` in `molten-node-host`, next to `publish` and `publish_new`. Absent: `publish_new`. Existing (or created concurrently, detected as a non-uncertain `publish_new` failure after which the leaf is a regular file): read it; a proper prefix of `bytes` is replaced with `publish` and reported as `RepairedTorn { torn_len }`; anything else goes to the store's `verify` closure, whose error is returned unchanged, and is reported as `Existing`. An `UncertainExternalOutcome` from `publish_new` always propagates.
**Rationale:** both stores need the same create/race/repair/verify order; the store-specific part is only the verification of foreign bytes and how the repair is receipted. A helper keeps the publication primitives in the crate that owns them.

### Decision: Repair only a proper prefix of the expected bytes
**Choice:** a member is torn exactly when its bytes are shorter than the expected bytes and equal their prefix (the empty file included). Equal-length or longer bytes, and bytes of another value, are verified as before and denied when they do not match.
**Rationale:** the previous writer wrote the expected bytes from offset zero, so a lost or partial writeback leaves a prefix. A prefix cannot hash to the member's ref, so the repair never replaces a member that verification could accept, and the content ref still decides every other case. A zero-filled member of the full length (possible when metadata reached the disk but data did not) is not provably a torn write of these bytes, so it stays denied; this is listed as a non-claim.

### Decision: Repair at import and write time, never on reads
**Choice:** the repair runs only where the caller holds the expected bytes: ledger import, chunk put, manifest and metadata writes, Iroh publish, sync and fetch chunk copies. Reads keep their denial.
**Rationale:** a read does not hold the expected bytes and must not manufacture content; the materialized-readback requirement keeps denying tampered or incomplete content.

### Decision: Receipt the repair where each store records outcomes
**Choice:** the ledger import returns `Import::torn_repair` and its receipt adds a `torn-member-repair` check plus a trailing `torn-member-repair` record (torn and expected lengths), keeping the five-field form for every other import so existing receipt refs do not change. The chunk store indexes a separate `chunk-store-receipt-v1` with operation `torn-member-repair` in the operation's store root (the source store for Iroh publish, whose member root is the Iroh blob root), naming the member ref, its store-relative path and both lengths. A repaired put chunk is reported as written, not as a dedup hit.
**Rationale:** the ledger receipt is the import's own evidence; the chunk store already indexes one receipt per operation in its Redb receipt table, and threading a repair list through every chunk operation outcome would change unrelated receipts.

### Decision: Content-member publications never sweep their directory
**Choice:** `publish_regular_file` becomes a sweeping wrapper over `publish_staged_file(dir, path, bytes, PublishOptions { unix_mode, replacement, stale_stages })`; `publish_content_member` passes `StaleStages::Keep`, every other caller keeps `Sweep`.
**Rationale:** the sweep reads the whole parent directory. `ledger/content`, `chunks/` and `blobs/` are flat and unbounded, so sweeping on every member made an N-chunk put O(N × directory size) and every heartbeat import rescanned the ledger. Store scans already skip stage names, so a stage an interrupted publication leaves costs only its bytes.

### Decision: Sync and fetch treat a short destination chunk as missing
**Choice:** `layout::needs_chunk_copy` reports a destination chunk as missing when it is absent or a regular file shorter than its recorded length; sync's `scan_refs` and fetch's `available_ref` copy it through `store_member`, which repairs a true prefix and denies other bytes. Full-length chunks are still verified in place by the scans.
**Rationale:** the old in-place sync and fetch writes could leave a torn destination chunk, which the scans' strict verification turned into a permanent failure of every later sync or fetch of the manifest, the same wedge as the ledger. Only the copy holds the expected bytes, so the scan decides by length alone and leaves the prefix check to the copy.

## Risks / Trade-offs

- A repair replaces a member through rename; a reader holding the old file descriptor sees the torn bytes and fails as it would have before.
- The repair trusts the expected bytes the caller computed. For the ledger and the chunk store's Preserves members these are the canonical bytes of the value being stored; for chunks and blobs they are the bytes whose hash names the member.
- A content-member publication takes a per-leaf lock file and a stage in the member's directory; both are removed when the publication settles. An interrupted publication can leave a `.stage.` file, which store scans skip by name and which is never swept.
