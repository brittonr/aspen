# Fabric transport deltas

## ADDED Requirements

### Requirement: Live-service unicast binds are explicitly admitted
r[molten.fabric_transport.live_service_unicast_bind] The default cross-process Iroh capability MUST bind only explicit loopback addresses. A non-test non-loopback bind MUST be admitted only through a typed unicast bind admission naming the exact socket (IP and nonzero listener port) and a content admission reference. The listener MUST bind only that socket, and clients only that IP. These MUST deny before any socket binds: unspecified, multicast, broadcast (255.255.255.255 only), link-local, loopback and IPv4-mapped IPs; any IPv6 scope id or flow label; port 0; a second unicast admission; a malformed reference. Listener and client bind evidence MUST record the bind class, derived from the bound address, and the admission reference in memory; it is not serialized into run evidence. EndpointId peer admission and `ip_hint_domain` export MUST NOT change. Non-claims: the bind is LAN-only, and relay, discovery, port mapping and WAN reachability MUST remain unsupported; admission makes no production-readiness claim; and it gives no protection against unauthenticated LAN handshake load on the listener's serial accept slot.

#### Scenario: Admitted unicast bind serves
- GIVEN a capability admitted for one unicast socket
- WHEN a listener binds that socket and an admitted client dials it
- THEN one frame is exchanged and both record `admitted-unicast` with the admission reference

#### Scenario: Unadmitted or scoped bind denies before binding
- GIVEN the default capability, one admitted for another IP or port, or a scoped socket
- WHEN a listener binds a non-loopback socket outside its admission
- THEN binding is denied before any socket opens
