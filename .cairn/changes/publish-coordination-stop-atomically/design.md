## Context

The coordination service is stopped through files in its node-state root rather than a signal. `molten reliability service stop` (`control::stop`):

1. reads the host's `coordination-active.json` and requires `running`;
2. writes the same document as `coordination-stop.json` with `state: stop-requested`;
3. waits up to 10 s for `coordination-active.json` to say `stopped`.

The serving host polls the stop request every 100 ms in `serve_bound` (`host/runtime/listen.rs`). A request counts only if it names the host's own `instance_ref`, the grant allows `stop`, and the document matches the current signed grant. On shutdown the host publishes `stopped` or `failed`.

`DirectoryRoot::write` (`crates/molten-node-host/src/node/state/filesystem.rs`, `write_regular_file`) opens the leaf without following symlinks, with create and truncate, then writes it. A reader that opens the leaf between the truncate and the write reads zero or partial bytes. The poll passed that parse error up and ended the host, which is what happened on `molten-vm-a1-1`.

The node-host crate already has a staged publication, `publication::publish_regular_file`. It takes the leaf's publication lock and refuses a non-regular or symlink leaf. It writes and syncs a `.stage.*` file in the same directory, renames it onto the leaf, and syncs the directory. `Scope::write_restricted` and the local store's `publish` use it with `Replacement::Replace`. `DirectoryRoot::write_new` publishes without replacement, so it cannot replace an earlier request.

## Decisions

### Decision: Replace control documents through the existing staged publication

**Choice:**
- `DirectoryRoot::publish(path, bytes)` calls `publication::replace_regular_file`. That checks the `MAX_NODE_STATE_FILE_BYTES` bound and runs `publish_regular_file` with no mode and `Replacement::Replace`.
- `control::stop` publishes the stop request with it. `control::publish` (active state) and `control::started` (endpoint descriptor) use it too.

**Rationale:**
- A rename is atomic for a reader. One that opened the old leaf keeps reading that whole file, and one that opens after the rename gets the whole new file.
- `stop` reads `coordination-active.json` while the host may be replacing it with `stopped`, and other tools read the endpoint descriptor. Both had the same torn-read hazard.
- Reusing `publish_regular_file` keeps one publication convention: per-leaf lock, no-follow leaf, cleanup of interrupted stages, synchronized stage and directory, and an uncertain outcome reported after the leaf changed.

**Alternatives rejected:**
- **Remove, then `write_new`:** a reader between the two steps sees no request, which is harmless. But two concurrent `stop` commands could race the removal, and the existing primitive already covers replacement.
- **Making `DirectoryRoot::write` atomic for every caller:** this changes the durability and permission-error semantics of every node-state writer, including the typed `NodeStateWriteOpenDenied` the storage fault tests rely on. That is outside this defect.

### Decision: The stop poll tolerates a bounded number of unparseable reads

**Choice:**
- `control::StopPoll` keeps a count of consecutive unparseable polls. A request that does not parse returns "no request" while the count is below `MAX_UNREADABLE_STOP_POLLS = 10`.
- The tenth consecutive one fails the poll with the parse error. The host then publishes `failed` and exits as it did before.
- An absent or parseable request resets the count. A size-bound violation, a non-regular leaf, or a request for this instance that fails grant validation still fails at once.

**Rationale:**
- With atomic publication, no writer in this module leaves a torn request. The bound is for writers outside it: a pre-fix `stop` binary during rollout, or manual tooling. A torn read from them is transient and clears in well under one poll.
- A request that stays corrupt is a real fault and must not be silently ignored, since the operator's `stop` would otherwise time out with no cause. Ten polls (1 s) surface it well inside `stop`'s 10 s deadline. The poll interval uses `MissedTickBehavior::Delay` (as the ingress pump does), so after a stall the polls stay 100 ms apart instead of bursting ten in a row.
- Logging once and continuing would leave a corrupt control file unreported in the unit status. Failing keeps the host's fail-closed posture.
- The count lives with the serve loop as plain state (`let mut stop = StopPoll::default()`), not in `Context`, so the poll is testable over a provisioned root without a running host.

### Decision: Test the torn states directly

**Choice:**
- **Node-host tests** (`publication/tests/replacement.rs`): a handle opened on the previous document still reads it whole after `publish`; a symlink leaf and an oversized document are refused and leave the leaf unchanged.
- **Root-crate tests** (`operator/controltests.rs`), over a member provisioned with a real signed grant:
  - `stop`, run on a second thread against a published `running` state, publishes its request without rewriting the earlier request file a reader holds open; the host poll honors it and `stop` returns once `stopped` is published;
  - the stop request written in place as empty and then half-written gives no request and no error, and the complete request is then honored;
  - a request for another instance is ignored;
  - a request that stays unparseable is reported on the tenth consecutive poll, and an absent or a parseable request in between restarts the count.

**Rationale:**
- The race cannot be scheduled deterministically across processes, but its two observable states (empty and truncated) can be written directly.
- The held-handle test proves a reader never shares the file being replaced.
- All tests use no sleeps or clocks, beyond the grant's issuance time already used by the cohort fixtures.

## Risks / Trade-offs

- **State-root artifacts.** Each publication creates and removes a `.stage.*` lock and stage in the root. Node-state scans skip the reserved prefix, and an interrupted stage is removed by the next publication of the same leaf.
- **Ownership.** The lock reuse check requires that a pre-existing lock file be owner-only and owned by the root's owner or by the process. `serve` and `stop` run as the same unit user.
- **Leftover corruption.** A stop request left corrupt (for example by a pre-fix `stop` killed mid-write) fails each new host after 1 s until the operator's next `stop` replaces it or the file is removed. Clearing it at startup was left out to keep the start path unchanged.

## Open questions

None.
