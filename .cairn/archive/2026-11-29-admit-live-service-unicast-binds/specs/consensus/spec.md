# Consensus deltas

## ADDED Requirements

### Requirement: Live service binds only its admitted unicast socket
r[molten.consensus.live_service_unicast_bind] A live coordination service MUST bind a non-test non-loopback peer transport socket only when its operator-signed transport configuration carries a unicast bind admission. That admission MUST equal the configured listener socket and share the client bind IP, and recipe validation MUST deny an unsound admission before any grant is signed. A configuration without one MUST stay loopback-only. Non-claims: LAN-only, with no relay, discovery, port mapping or WAN; no production-readiness claim; no protection against unauthenticated LAN handshake load on the serial accept slot; broadcast covers only 255.255.255.255.

#### Scenario: Mismatched admission denies
- GIVEN a signed admission whose socket differs from the configured listener socket
- WHEN the service opens its transport
- THEN it denies before binding
