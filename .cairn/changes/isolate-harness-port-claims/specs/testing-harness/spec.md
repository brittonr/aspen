# Testing harness deltas

## ADDED Requirements

### Requirement: Reliability harness clusters of one process reserve ports from distinct starts
r[molten.testing.reliability_harness_port_lanes] The reliability harness MUST start each port reservation of one process at a candidate distinct from every other reservation of that process, one lane past the previous reservation, so that concurrent clusters of one test process do not contend for the same candidates and a cluster is not handed ports another cluster of the process just released. A reservation MUST still claim only ports outside the kernel's ephemeral range that no other cluster holds, and MUST be denied when every candidate is held. The harness test that a dropped claim frees its port MUST re-claim a port no harness cluster of any process can be handed between the drop and the re-claim, MUST run that check in a process where no other thread can spawn a child holding a copy of the dropped claim, MUST fail when that process ran no check, and MUST still check that a held port cannot be claimed again.

#### Scenario: A cluster reserved after another dropped its claims is handed other ports
- GIVEN a test process that reserved a cluster and dropped its claims
- WHEN the process reserves another cluster
- THEN none of the new cluster's ports is one the first cluster released.

#### Scenario: Concurrent clusters of one process never share a released port
- GIVEN four threads of one process that each reserve and drop four clusters at once
- WHEN every reservation completes
- THEN no port was handed to two clusters.

#### Scenario: A held port is never handed out
- GIVEN a cluster that holds its claims
- WHEN another reservation scans only that cluster's ports, from any start
- THEN the reservation is denied.

#### Scenario: A dropped claim frees its port
- GIVEN the test binary re-executed to run only this check, and a cluster reserved among ports below the candidate floor, which no harness cluster is handed
- WHEN its lowest port is claimed while the cluster holds it, and again after the cluster drops its claims
- THEN the first claim is refused and the second succeeds, and the outer test passes only when that process passed exactly one test.
