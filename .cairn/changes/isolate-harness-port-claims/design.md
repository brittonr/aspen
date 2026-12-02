## Context

- **Claims:** `reserve_sockets` (`src/reliability/service/harness/support/ports.rs`) hands each harness cluster nine loopback ports, three per node. A port is a candidate when it lies at or above 10 000 and outside the kernel's ephemeral range. `claim(port)` binds the abstract Unix socket `molten-reliability-harness-port-<port>` and then probes the port free on TCP and UDP. The cluster holds its claims for its whole life and the kernel drops them when the cluster drops them or its process exits.
- **Scan start:** the scan started at `process * 7 919 mod n`, the same candidate for every reservation of one process. `cargo test` runs the harness tests as threads of one process; nextest runs each test in its own process.
- **The flaky test:** `a_claimed_port_cannot_be_claimed_again_until_its_claim_drops` reserves a cluster, checks that a held port cannot be claimed again, drops the cluster's claims and claims the lowest port again. Any reservation of the process between the drop and the re-claim scans from the same start, finds that port free and takes it.
- **Inherited descriptors:** `Command::spawn` copies the spawning process's descriptor table into the child, which closes the close-on-exec descriptors only when it executes. Every harness host is started this way, and so are other tests' children. A claim dropped while another thread is between spawn and exec stays bound in the child until then. A scratch test measured it: with four threads spawning `true` in a loop, 1 403 of 3 000 re-claims of a just-dropped claim found the abstract name still bound (3 more failed the TCP probe and 6 the UDP probe, the probes' own sockets inherited the same way); with no spawner, 0 of 3 000.

## Decisions

### Decision: One lane per reservation of a process

**Choice:** a process-wide `AtomicUsize` counts reservations. `next_start(count)` returns `(process * START_STRIDE mod count + reservation * LANE mod count) mod count` with `LANE = 64`. `reserve_sockets` passes it to `reserve_among(candidates, start)`, which holds the scan unchanged: once around the candidates from `start`, claiming the first nine it can.

**Rationale:**
- Concurrent reservations of one process start at distinct candidates, 64 apart, so they no longer contend for the same ports, and a reservation that follows a dropped cluster starts past that cluster's ports instead of on them.
- 64 candidates leave room for the nine ports a cluster needs plus the ports other processes hold, so a scan rarely runs into the next lane. Lanes repeat only after `count / 64` reservations of one process (426 with the default range), far more than one test binary makes.
- The claim protocol is unchanged, so correctness still rests on the claims; the lanes only stop reservations of one process from handing each other the ports they just released.

**Alternatives rejected:**
- A process-wide lock held by reservations and by the test across its drop and re-claim: it couples every cluster to one test, does not stop children other tests spawn, and still leaves other processes free to take the port.
- Retrying the re-claim in the test: it would no longer show that the drop alone frees the port.

### Decision: Re-claim among ports no cluster is ever handed

**Choice:** the test keeps its checks on a real `reserve_sockets` cluster (nine distinct ports, all candidates, a held port cannot be claimed again). For the drop and re-claim it reserves a second cluster through the same `reserve_among` among the ports from 4 096 to 9 999 that lie outside the ephemeral range, checks that its lowest port cannot be claimed while held, drops its claims and claims that port again.

**Rationale:** every harness cluster reserves among `candidates`, at or above 10 000, so no cluster of any process can be handed a below-floor port between the drop and the re-claim; the kernel never auto-assigns one either, because they lie outside the ephemeral range. The test exercises the same scan, claim and drop code as before and asserts the same two facts, so nothing it checks is weakened.

### Decision: Run the check alone in its own process

**Choice:** `a_claimed_port_cannot_be_claimed_again_until_its_claim_drops` re-executes the test binary with `--exact` for itself, `--test-threads 1` and `MOLTEN_RELIABILITY_HARNESS_PORT_CHECK` set; with the variable set it runs the check (`claim_and_release`). The outer test requires a successful exit and `test result: ok. 1 passed`, so a renamed test cannot pass by running nothing. The harness host entry (`process::host_child_entry`) already starts hosts the same way.

**Rationale:** the child runs one test and starts no process, so no descriptor table copy can hold the dropped claim. Other processes copy only their own descriptors. The check itself is unchanged.

**Alternatives rejected:** unsharing the descriptor table of the checking thread (`unshare(CLONE_FILES)`) would need `unsafe` code and would hold copies of every other thread's descriptors for the check's life; a lock around host spawns would not cover children other tests start.

### Decision: Prove it in one process

**Choice:**
- `a_cluster_reserved_after_another_dropped_its_claims_is_handed_none_it_released`: reserve, drop, reserve again in one thread; the second cluster's ports are disjoint from the released ones. With every reservation starting at the same candidate the second cluster gets exactly the released ports.
- `concurrent_clusters_of_one_process_are_never_handed_a_port_another_released`: four threads released by one barrier each reserve and drop four clusters; no port is handed out twice.
- `a_reservation_is_never_handed_a_port_another_cluster_holds`: a scan among a held cluster's ports is denied from every start.

**Rationale:** the first two are the race in deterministic and concurrent form and fail with the lane disabled; the third guards the claim the fix relies on.

## Risks / Trade-offs

- **Spill into the next lane.** A lane with more than 55 ports held elsewhere spills into the next; a later reservation of the process can then be handed a port the earlier one released. The claims still keep clusters apart; only the two in-process tests depend on it, and they reserve at most 18 clusters per process.
- **Below-floor ports.** The re-claim depends on finding nine free loopback ports between 4 096 and 9 999. A host whose ephemeral range covers them all fails the test with a clear message.
- **Inherited claims elsewhere.** A cluster's dropped claims, and its probe sockets, can still stay bound for a moment in a child another thread is spawning. A reservation then skips that port, and a host that binds a port right after a concurrent spawn may still meet a probe socket copy. Both predate this change; only the test depended on an immediate release.
- **One more process.** The check costs one start of the test binary.

## Open questions

None.
