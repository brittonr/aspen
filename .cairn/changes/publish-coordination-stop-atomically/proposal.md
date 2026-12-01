## Why

On 2026-12-01 at 04:53Z, `systemctl stop molten-coordination` on the production Molten cohort guest `molten-vm-a1-1` (Aspen R3, `9b6747e17`) left the unit `failed` instead of `inactive`, and the operator reset script aborted on it.

- **The writer is not atomic.** The unit's `ExecStop` runs `molten reliability service stop`, which is `control::stop` (`src/reliability/service/operator/control.rs`). It wrote `coordination-stop.json` with `DirectoryRoot::write`, which opens the leaf with create and truncate and then writes it in place.
- **The reader fails on a torn read.** The serving host polls `control::should_stop` every 100 ms, which reads the file and parses it. On a1-1 it read the file between the truncate and the write. Its main process exited with status 1 and `error: invalid harness artifact: EOF while parsing a value at line 1 column 0`.
- **The stop command then times out.** The host never published `stopped`, so `stop` waited its 10 s deadline and failed with `coordination host stop deadline exceeded`.

The host's own state (`coordination-active.json`, read by `stop`) and its endpoint descriptor were written the same way, so `stop` could also fail on a torn read of the host's `stopped` state.

## What Changes

- **Atomic publication:**
  - `DirectoryRoot::publish` (`crates/molten-node-host`) replaces a regular file through the existing staged publication: a synchronized stage in the same directory, renamed onto the leaf, then a directory sync.
  - It keeps the capability-relative, no-follow semantics and the node-state size bound.
  - `stop` publishes the stop request with it, and the host publishes its active state and its endpoint descriptor with it.
- **Tolerant stop poll:**
  - `control::StopPoll` replaces `should_stop`. A request that does not parse is no request for that poll.
  - After ten consecutive unparseable polls (1 s at the loop's 100 ms interval), the host fails with the parse error.
  - An absent or complete request resets the count.
- **Tests:**
  - node-host tests: a reader that opened the previous document still reads it whole after `publish`; a symlink leaf and an oversized document are refused and change nothing.
  - root-crate tests over a provisioned member: `stop` on a second thread publishes its request without rewriting the earlier request file a reader holds, and returns once the host has seen it and published `stopped`; an empty and then a half-written request are no request, then the complete one is honored; another instance's request is ignored; a request that stays unparseable is reported after the bound, and an absent or parseable request in between restarts the count.
- **Docs:** the lifecycle paragraph in `docs/fabric-port-ownership.md`.

## Impact

- **Files**:
  - `crates/molten-node-host/src/node/state/{authority,publication}.rs` and `publication/tests{.rs,/replacement.rs}`;
  - `src/reliability/service/operator/{control,controltests}.rs`, `src/reliability/service/host/runtime/listen.rs`;
  - `src/reliability/service/recipe{.rs,/cohorttests.rs}` (test fixture visibility);
  - `docs/fabric-port-ownership.md`.
- **Testing**: the new tests before and after the fix, `cargo test -p molten-node-host`, Clippy, Octet, `checks.inherited-tracey-debt`, strict Cairn validation and the three gates.
- **Behaviour**:
  - The three control documents change by rename instead of in place. Readers see the previous or the new document.
  - Each publication briefly holds a `.stage.*` lock and stage file in the state root. Root scans already skip these.
  - A torn or corrupt stop request no longer ends the host on the first poll. The poll interval delays missed ticks, so the bound keeps its 1 s duration after a stall.
- **Rollout**: no schema or format change. A pre-fix `stop` binary still writes in place. A fixed host tolerates the torn reads that causes, and the pre-fix host already exits on them.
- **Non-claims**:
  - Other files written with `DirectoryRoot::write` keep their in-place writes.
  - A stop request left corrupt from before a restart still fails the next host after the bound. Each fresh instance ignores only complete requests for other instances.
  - Nothing here is production admission or campaign evidence.
