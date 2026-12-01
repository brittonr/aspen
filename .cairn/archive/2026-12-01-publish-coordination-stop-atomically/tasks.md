## Phase 1: Atomic publication

- [x] [serial] Add `DirectoryRoot::publish` over `publication::replace_regular_file` (size bound, then `publish_regular_file` with `Replacement::Replace`, no mode) in `crates/molten-node-host/src/node/state/{authority,publication}.rs`. r[molten.consensus.coordination_stop_publication]
- [x] [serial] Publish the stop request (`control::stop`), the active state (`control::publish`) and the endpoint descriptor (`control::started`) with `DirectoryRoot::publish` (`src/reliability/service/operator/control.rs`). r[molten.consensus.coordination_stop_publication]
- [x] [parallel] Node-host tests `publication/tests/replacement.rs`: a reader holding the previous document reads it whole after a replacement; a symlink leaf and an oversized document are refused and change nothing. r[molten.consensus.coordination_stop_publication]

## Phase 2: Tolerant stop poll

- [x] [serial] Replace `control::should_stop` with `control::StopPoll::requested`, which treats an unparseable request as no request for up to `MAX_UNREADABLE_STOP_POLLS` (10) consecutive polls and then fails with the parse error; the serve loop owns one `StopPoll` and its poll interval uses `MissedTickBehavior::Delay` (`host/runtime/listen.rs`). r[molten.consensus.coordination_stop_publication]
- [x] [parallel] Root-crate tests `operator/controltests.rs` over a provisioned member (`recipe/cohorttests.rs::provisioned_member`): `stop_publishes_its_request_without_rewriting_a_file_a_reader_holds`, `a_torn_stop_request_is_no_request_until_the_complete_one_is_honored`, `a_published_request_for_another_instance_is_ignored`, `a_request_that_stays_unparseable_is_reported_after_the_bound` (an absent and a parseable request each restart the count). r[molten.consensus.coordination_stop_publication]
- [x] [parallel] Describe control-document publication and the stop poll in the lifecycle paragraph of `docs/fabric-port-ownership.md`. r[molten.consensus.coordination_stop_publication]

## Phase 3: Validation

- [x] [serial] Run the new tests before and after the fix, `cargo test -p molten-node-host`, Clippy, Octet, `checks.inherited-tracey-debt` and strict Cairn validation with the three gates; then sync and archive. r[molten.consensus.coordination_stop_publication]

## Verification (2026-12-01, R4 worktree on `9b6747e17`)

- Before the fix (`DirectoryRoot::publish` temporarily writing in place, and the poll failing on the first parse error): `held_reader_keeps_whole_previous_document_after_publish` fails (the held reader sees the new bytes), `a_torn_stop_request_is_no_request_until_the_complete_one_is_honored` fails with `InvalidHarness("EOF while parsing a value at line 1 column 0")`, the a1-1 symptom, and `a_request_that_stays_unparseable_is_reported_after_the_bound` fails on its first poll. With the fix restored, all pass.
- `aremote 'cargo test -p molten-node-host'`: 23 + 5 passed. `aremote 'cargo test -p molten --lib live_reliability::service'`: 59 passed (the three new tests and the multi-process harness scenarios).
- `aremote 'cargo clippy --workspace --all-targets -- -D warnings'`: clean. `aremote 'cargo octet check --artifact-dir target/octet'`: `Status: clean`, 0 findings.
- `anix build -L .#checks.x86_64-linux.inherited-tracey-debt`: `verdict=pass`.
- `cairn validate --strict` and `cairn gate proposal|design|tasks publish-coordination-stop-atomically`: pass.
- After review (ReviewStopPublication), with the serve loop's missed control ticks delayed and the two tests added: when `control::stop` temporarily writes its request in place, `stop_publishes_its_request_without_rewriting_a_file_a_reader_holds` fails (the held reader sees `stop`'s new request). With the fix restored, `aremote 'cargo test -p molten --lib control::tests'` passes 4 of 4, including the parseable-request reset. Clippy is clean, Octet reports `Status: clean` with 0 findings, and strict Cairn with the three gates passes.

## Verification (2026-12-01, Aspen R4 integration)

On the integrated R4 tree (the five R4 changes merged on `9b6747e17`):

- `cargo fmt --all --check`: clean. Strict `cairn validate` and the proposal, design and tasks gates of every current change: pass.
- `aremote 'cargo octet check --artifact-dir target/octet'`: `Status: clean`, 0 findings. `aremote 'cargo nextest run --profile ci'`: 2955 passed, 43 skipped.
- `anix build --keep-going` of all 138 `checks.x86_64-linux.*`: 137 built, including `inherited-tracey-debt`, `nixos-vm-molten-coordination` and `nixos-vm-multinode`. `cap-std-store-authority` rejected the ambient `std::fs` calls of the new chunk-store repair tests in `src/chunk/store/layout/tests.rs`. After they moved to `layout/tests/repair.rs` (`650bef04a`), `cap-std-store-authority`, `cap-std-test-workspaces` and `clippy` build, the 8 `blocks::layout` tests pass and Octet stays clean.
- `anix run .#nixos-vm-molten-module`: passed.
