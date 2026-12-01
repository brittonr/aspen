## Phase 1: Reproduce

- [x] [serial] Reproduce the cohort wedge on the unfixed code: `src/node/daemon/tests/shutdown/tearing.rs` serves three ticks, empties the ledger member and import receipt of the second heartbeat, and serves again; with the old write and verify restored the second run fails with `packed input ends inside a value`. r[molten.artifacts.local_evidence_ledger.torn_member_repair]

## Phase 2: Member publication

- [x] [serial] `StorageRoot::publish_content_member` and `ContentMember` in `crates/molten-node-host/src/local_store/parts/mod/p004/body.rs`: `publish_new` for absent members, concurrent creation verified like an existing member, proper-prefix members replaced with `publish`, other bytes through the caller's verification. r[molten.artifacts.local_evidence_ledger.torn_member_repair] r[molten.chunk_store.torn_member_repair]
- [x] [serial] Ledger import through it (`src/ledger/parts/mod/p004/body.rs`): `Import::torn_repair`, receipt check and `torn-member-repair` record on repair, unchanged five-field receipt otherwise, unchanged denial and read paths. r[molten.artifacts.local_evidence_ledger.torn_member_repair]
- [x] [serial] Chunk store through it (`src/chunk/store/{layout.rs,integrity.rs,local/{writer,ingest}.rs,exchange/{announce,intake,landing,mirror}.rs}`): `ImmutableWrite`, `store_member`, `torn-member-repair` receipts in the operation's store root, repaired put chunks not counted as dedup hits. r[molten.chunk_store.torn_member_repair]

## Phase 3: Tests and docs

- [x] [parallel] Helper tests (`local_store::repair_tests`): creation, intact, empty and truncated repairs with no stage or lock left, other bytes return the verification error unchanged, a member created meanwhile is settled as existing and a non-file leaf fails. r[molten.artifacts.local_evidence_ledger.torn_member_repair] r[molten.chunk_store.torn_member_repair]
- [x] [parallel] Ledger tests (`src/ledger/parts/mod/tests/m000/p003/body.rs`): empty and truncated members repaired and receipted with no stage left, non-prefix bytes denied and unchanged, intact member untouched (same inode, no repair), reads do not repair. r[molten.artifacts.local_evidence_ledger.torn_member_repair]
- [x] [parallel] Chunk store tests (`src/chunk/store/layout/tests/repair.rs`, under `tests/` because they tear members with ambient `std::fs` calls, which the store authority scan allows only there): torn manifest, chunk and Iroh blob repaired with receipts, non-prefix bytes denied, intact members record no repair, reads do not repair. r[molten.chunk_store.torn_member_repair]
- [x] [parallel] Daemon regression passes on the fixed code, and a member holding another value still denies the serve run. r[molten.artifacts.local_evidence_ledger.torn_member_repair]
- [x] [parallel] Docs: `docs/node-state-filesystem-authority.md`, `docs/technical/operations/node-lifecycle-and-recovery.md`. r[molten.artifacts.local_evidence_ledger.torn_member_repair] r[molten.chunk_store.torn_member_repair]

## Phase 3b: Review fixes

- [x] [serial] Content-member publications never sweep: `StaleStages::{Sweep, Keep}` and `PublishOptions` in `crates/molten-node-host/src/node/state/publication.rs` (`publish_regular_file` keeps sweeping for every other caller); `publish_content_member` passes `Keep`. Test `content_member_publication_never_sweeps_the_directory` keeps a well-formed stale stage across a create, a repair and a neighbour create, and a sweeping `publish` of the same leaf removes it as the control. r[molten.artifacts.local_evidence_ledger.torn_member_repair] r[molten.chunk_store.torn_member_repair]
- [x] [parallel] A non-file at a put chunk path again indexes a `dedup-hit` denial (`local/writer.rs`); test `put_denies_a_non_file_chunk_with_a_dedup_receipt`. r[molten.chunk_store.torn_member_repair]
- [x] [parallel] Functional fix for torn destination chunks: `layout::needs_chunk_copy` makes sync's `scan_refs` and fetch's `available_ref` treat a regular file shorter than its chunk as missing, so the copy repairs a prefix and denies other short bytes; tests `sync_repairs_a_torn_destination_manifest_and_chunk` (manifest emptied: exactly one repair receipt; then chunk torn: second receipt) and `iroh_fetch_repairs_torn_destination_members_and_denies_other_short_bytes`. r[molten.chunk_store.torn_member_repair]
- [x] [parallel] Race through `publish_content_member` with `publication_seam::set_before_lock`: a concurrently written whole member settles `Existing`, a prefix `RepairedTorn` (`a_member_created_meanwhile_is_verified_or_repaired`); unchanged chunk and manifest inodes across a second put (`put_leaves_intact_members_untouched_and_records_no_repair`, cfg(unix)). r[molten.artifacts.local_evidence_ledger.torn_member_repair] r[molten.chunk_store.torn_member_repair]

## Phase 4: Validation

- [x] [serial] Repository-wide validation, review, sync and archive (parent). r[molten.artifacts.local_evidence_ledger.torn_member_repair] r[molten.chunk_store.torn_member_repair]

## Verification (2026-12-01, repair-torn-content-store-members)

- Unfixed behaviour (old create-truncate-write and strict verify restored in `publish_content_member`, then reverted): `aremote 'cargo test -p molten --lib -- daemon_core::tests::torn journal::tests::import journal::tests::reads blocks::tests::tearing'`: 5 failed, 8 passed. The serve regression, both ledger repair tests and both chunk repair tests failed; the ledger and serve failures are `malformed packed Preserves input: packed input ends inside a value`, the cohort error. The deny, intact and read tests passed on the old code, as intended. (Module paths before the final rename to `tests::tearing` and `layout::tests`.)
- `aremote 'cargo test -p molten-node-host --lib'`: 24 passed, 0 failed (3 `local_store::repair_tests`).
- `aremote 'cargo test -p molten --lib -- journal::tests blocks:: daemon_core::tests'`: 121 passed, 0 failed (5 ledger, 5 `blocks::layout::tests`, 2 `daemon_core::tests::tearing` new).
- `aremote 'cargo clippy --workspace --all-targets -- -D warnings'`: clean.
- `aremote 'cargo octet check --artifact-dir target/octet'`: `Status: clean`, 0 findings.
- `anix build -L .#checks.x86_64-linux.inherited-tracey-debt`: `dangling=0`, `verdict=pass`.
- `cargo fmt --all --check`: clean. `cairn validate --strict` and `cairn gate proposal|design|tasks repair-torn-content-store-members`: pass.

## Verification (2026-12-01, review fixes)

- `aremote 'cargo test -p molten-node-host --lib'`: 25 passed, 0 failed (4 `local_store::repair_tests`).
- `aremote 'cargo test -p molten --lib -- journal::tests blocks:: daemon_core::tests'`: 124 passed, 0 failed (8 `blocks::layout::tests`, 2 `daemon_core::tests::tearing`).
- `aremote 'cargo clippy --workspace --all-targets -- -D warnings'`: clean.
- `aremote 'cargo octet check --artifact-dir target/octet'`: `Status: clean`, 0 findings.
- `cargo fmt --all --check`: clean. `cairn validate --strict` and `cairn gate proposal|design|tasks repair-torn-content-store-members`: pass.

## Verification (2026-12-01, Aspen R4 integration)

On the integrated R4 tree (the five R4 changes merged on `9b6747e17`):

- `cargo fmt --all --check`: clean. Strict `cairn validate` and the proposal, design and tasks gates of every current change: pass.
- `aremote 'cargo octet check --artifact-dir target/octet'`: `Status: clean`, 0 findings. `aremote 'cargo nextest run --profile ci'`: 2955 passed, 43 skipped.
- `anix build --keep-going` of all 138 `checks.x86_64-linux.*`: 137 built. `cap-std-store-authority` failed on this change's chunk-store tests: they tear members with ambient `std::fs` calls, and the store authority scan allows those only under `**/tests/**`. They moved from `src/chunk/store/layout/tests.rs` to `layout/tests/repair.rs` (`650bef04a`). After the move, `cap-std-store-authority`, `cap-std-test-workspaces` and `clippy` build, `aremote 'cargo test -p molten --lib -- blocks::layout'` passes 8 of 8, and Octet stays clean.
- `anix run .#nixos-vm-molten-module`: passed.
