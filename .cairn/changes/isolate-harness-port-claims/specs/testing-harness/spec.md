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

### Requirement: Tests take loopback ports another socket must not take only through claims
r[molten.testing.claimed_loopback_addresses] A molten test that needs a loopback address for a component to bind later, or an address every connection to is refused, MUST obtain it through the shared test-support claim mechanism the reliability harness uses, never by binding port 0 and releasing the socket. Such an address MUST lie outside the kernel's ephemeral range, MUST carry a claim that keeps every other claimant off the port on every loopback address, MUST have been free on its own loopback host over both TCP and UDP when claimed, and the test MUST hold the claim until the component has bound it or the test ends. A closed address MUST also keep a TCP socket bound to it that never listens, so no other socket can bind it and every connection to it is refused while it is held.

#### Scenario: A forward to a closed address is denied before any effect
- GIVEN a closed address held for the whole test while other threads bind and connect ephemeral loopback ports
- WHEN a follower forwards a read to it
- THEN a direct connection to it is refused, and the forward is denied as leader-unreachable.

#### Scenario: A closed address cannot be taken
- GIVEN a held closed address
- WHEN another socket binds it, or a reservation scans only its port
- THEN the bind fails and the reservation is denied, and every connection to it is still refused.

#### Scenario: A fixed address stays the test's until its component binds it
- GIVEN a client endpoint, transport, guest cohort or explicit-bind node test that needs fixed loopback addresses
- WHEN the test claims them and holds the claims until the test ends
- THEN no other claimant is handed those ports and the kernel never auto-assigns them, so the component binds the address the test chose.

#### Scenario: A claim on a second loopback host covers every host
- GIVEN an address claimed on 127.0.0.2
- WHEN a 127.0.0.1 reservation scans its port, or a socket holds a port on 127.0.0.2 or on the wildcard address over UDP or TCP
- THEN the reservation is denied and the probe refuses the held port, and the port is claimable on 127.0.0.2 once released.
