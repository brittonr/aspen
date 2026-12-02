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

### Decision: One shared claim mechanism in test support (follow-up)

**Choice:** the claim code moves from `harness/support/ports.rs` to `crate::test_loopback` (`src/test/loopback.rs` beside the existing test-support code, mounted from `src/lib.rs` for the library's tests on Linux), with its tests in `src/test/loopbacktests.rs`; the only change in behaviour is the TCP probe below. It is not a child of `test_support`, because `src/test/support.rs` is also mounted by eight integration test crates and `src/main.rs`, which do not use it. The harness keeps only its node-socket layout (`reserve_sockets` over `claim_ports(LOCALHOST, 9)`), and `Material`/`Cluster` hold `test_loopback::PortClaims` directly. The claim names keep the harness's prefix `molten-reliability-harness-port-`, so test binaries built before the move and running beside this one on a shared host still exclude each other. Three entry points:
- `claim_ports(host, count)` and `claim_address(host)`: ports outside the ephemeral range, claimed, probed free on `host` over TCP and UDP; for a component to bind later.
- `closed_address(host)`: one claimed address whose TCP probe socket the caller keeps. It is bound without `SO_REUSEADDR` and never listens, so no socket can bind the address (Linux allows a second bind only when both sockets set `SO_REUSEADDR`) and the kernel answers every connection with a reset.

The TCP probe of every claim is that kind of socket (`rustix::net::socket_with(INET, STREAM, CLOEXEC)` and `bind`), not a `std::net::TcpListener`: a listening probe copied into a concurrently spawned child would accept a connection until the child executes. A port in `TIME_WAIT` now fails the probe (no `SO_REUSEADDR`), which only makes reservations skip it.

**Rationale:** one convention for every test that needs a loopback port nothing else may take; the harness keeps using the same code. `std` cannot bind a TCP socket without listening; `rustix` is already a direct dependency and the build already compiles it with `net`, so adding the feature adds no crate and changes no resolved feature set. Neither `socket2` nor `tokio`'s `net` feature is declared by the crate.

**Sites:** `routetests` uses `closed_address` and first asserts a direct connect is refused. `fixed_client_addr()` in the cross-process tests (p004, p005) and in the Raft egress tests returns the address and its claim; each test binds the claim for its whole body. `guest::tests::Cohort` holds the claims on its three guests' addresses for the cohort's life, across guest restarts. `explicitbind` claims on 127.0.0.2: the probe binds on that host, so it sees sockets bound there or on the wildcard address, and the claim name covers the port on every loopback address, so a 127.0.0.1 claimant is kept off it too. A socket bound to 127.0.0.1 alone does not conflict with a bind on 127.0.0.2, which is the kernel's per-address rule, so the probe on 127.0.0.2 is the right check.

**Alternatives rejected:** binding through `tokio::net::TcpSocket` (the crate's `tokio` does not declare `net`; some modules get it only through a feature-gated path) or adding `socket2` (a new direct dependency); keeping the released-port helpers and retrying binds in the components (it hides the race instead of removing it).

### Decision: Prove the follow-up under load

**Choice:** a scratch reproducer with eight threads binding and connecting ephemeral loopback ports: the old pattern (bind port 0, drop, connect; and bind UDP port 0, release, re-bind) against `closed_address` and `claim_address`, and the old route-test body against the new test, looped under the same load. Tests in `loopbacktests.rs`: `a_closed_address_refuses_every_connection_and_cannot_be_taken`, and `an_address_on_a_second_host_is_claimed_for_every_host_and_probed_on_its_own`, which runs alone in its own process like the claim-and-release check because it binds and releases sockets on a claimed port.

## Risks / Trade-offs

- **Spill into the next lane.** A lane with more than 55 ports held elsewhere spills into the next; a later reservation of the process can then be handed a port the earlier one released. The claims still keep clusters apart; only the two in-process tests depend on it, and they reserve at most 18 clusters per process.
- **Below-floor ports.** The re-claim depends on finding nine free loopback ports between 4 096 and 9 999. A host whose ephemeral range covers them all fails the test with a clear message.
- **Inherited claims elsewhere.** A dropped claim, and its UDP probe or TCP probe socket, can still stay bound for a moment in a child another thread is spawning. A reservation then skips that port, and a component that binds a claimed port right after a concurrent spawn may still meet a probe copy. Both predate this change; only the claim-and-release tests depend on an immediate release, and they run alone. A TCP probe copy never listens, so a closed address stays closed.
- **One more process.** The check costs one start of the test binary.

## Open questions

None.
