# Fabric transport deltas

## ADDED Requirements

### Requirement: Live-service unicast binds are explicitly admitted
r[molten.fabric_transport.live_service_unicast_bind] The default cross-process Iroh capability MUST bind only explicit loopback addresses. A production non-loopback bind MUST be admitted only through a typed unicast bind admission naming the exact IP, a nonzero listener port and a content admission reference. The listener MUST bind only that socket, and clients only that IP. Unspecified, multicast, broadcast, link-local, scoped, loopback and IPv4-mapped IPs, a second unicast admission and a malformed reference MUST deny before any socket binds. Listener and client bind evidence MUST record the bind class and admission reference. EndpointId peer admission and `ip_hint_domain` export MUST NOT change.

#### Scenario: Admitted unicast bind serves
- GIVEN a capability admitted for one unicast socket
- WHEN a listener binds that socket and an admitted client dials it
- THEN one frame is exchanged and both record `admitted-unicast` with the admission reference

#### Scenario: Unadmitted bind denies before binding
- GIVEN the default capability, or one admitted for another IP or port
- WHEN a listener binds a non-loopback socket outside its admission
- THEN binding is denied before any socket opens
