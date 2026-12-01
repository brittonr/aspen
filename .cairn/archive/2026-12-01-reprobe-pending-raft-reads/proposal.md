## Why

On 2026-11-30 the three-VM check `nixos-vm-molten-coordination` hung on the integrated R3 tree (`d85a43296`) at its quorum-loss step. Nodes B and C stopped their coordination units, node A's `reliability service status` failed as expected, and B and C restarted. Node A then failed `status` for over 21 minutes (637 attempts, each in about 2 s), until the build timed out.

A rerun of the same scenario that first made node A the leader reproduced the hang every time. Once B and C came back, all three members reported term 3 with node A as leader, and `status` failed on every member. It never recovered without a new term. When a follower survived instead, quorum came back within seconds.

Neither R3 change caused the hang; the code predates both:

- **The Raft core sends a linearizable read's probes only once.** `begin_linearizable_read` (`crates/molten-raft-core/src/transition/client.rs`) records the pending read and sends one `ReadProbe` per peer. If those probes or their acknowledgements are lost, the read stays pending until the term ends. While it is pending, a read under the same request ref is refused as retryable, and at 128 pending reads every read is refused.
- **Every recovery reuses the same refs.** `Host::recover` (`src/reliability/service/host/recovery.rs`) names each quorum-read sample `recovery-sample-{n}`, so all recoveries share the same sample refs. Node A started such a read while it led without a quorum. When B and C rejoined its term, every later readiness probe met that pending read and was refused, on node A and through B's and C's forwards.

The production cohort's `majority-stop` campaign stops two of three members, so it can strand the survivor this way.

## What Changes

- **Raft core:**
  - each leader heartbeat sends every pending current-term read's `ReadProbe` again, to the voters that have not acknowledged it;
  - the probes use only the effects left in the step's admitted bound after the appends and the heartbeat timer.
- **Reliability host:** each recovery uses its own round number in its sample ids (`recovery-{round}-sample-{n}`). A later recovery's read therefore can't be refused by an earlier recovery's read that is still pending, and a late acknowledgement for that earlier read can't count toward it.
- **Tests:**
  - Raft core tests:
    - a lost-probe read is probed again, completes, and frees its ref;
    - re-probes stay within the effect bound;
    - a five-voter read is probed again only to the voters that have not acknowledged it.
  - A multi-process harness scenario: the surviving leader answers recovery after both followers restart and rejoin its term.
  - The VM check now loses quorum twice, once with the leader as the survivor and once with a follower.

## Impact

- **Files**:
  - `crates/molten-raft-core/src/transition/{client,election}.rs`, with tests in `crates/molten-raft-core/src/tests/steps/{pending,quintet}.rs`;
  - `src/reliability/service/host/{recovery,runtime}.rs` and `src/reliability/service/host/runtime/{operation,readreftests}.rs`;
  - `src/reliability/service/harness/{mod.rs,support/client.rs,scenarios/majority.rs}`;
  - `nix/vm-molten-coordination.nix`;
  - `docs/raft-tla.md` and `docs/distributed-system-fabric.md`.
- **Testing**:
  - the `molten-raft-core` suite;
  - the new harness scenario, run before and after the fix;
  - the full `nextest` CI profile, Clippy, Octet and the Tracey check;
  - `checks.nixos-vm-molten-coordination`;
  - strict Cairn validation and the three gates.
- **Behaviour**:
  - A leader's heartbeat with a read pending also sends that read's `ReadProbe`s.
  - Recovery reads use different refs. Neither change alters the wire format.
  - A follower answers a repeated probe exactly as it answers the first.
- **Rollout**: no protocol or schema change. Mixed R3 members interoperate, since a follower already acknowledges any current-term `ReadProbe`.
- **Non-claims**:
  - A leader still keeps its role without a quorum: there is no CheckQuorum or step-down, and reads stay pending while it has no quorum.
  - A leader that gathers 128 pending reads before a quorum returns still refuses new reads until the heartbeat re-probes complete some of them.
  - Lease reads are not admitted.
  - Nothing here is production admission or campaign evidence.
