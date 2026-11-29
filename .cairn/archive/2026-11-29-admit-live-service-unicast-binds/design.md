## Context

`EndpointCapability` gates every cross-process Iroh bind. `permits_listener_bind` and `permits_client_bind` admit explicit loopback, plus one unicast IP that only the `#[cfg(test)]` `with_unicast_bind` sets (the ChaosControl guest). The live coordination service builds its capability from the signed grant configuration's transport key, so it can bind only loopback.

## Decisions

### Decision: Typed operator admission, not a public constructor

**Choice:** `UnicastBindAdmission { bind_addr, admission_ref }` names the exact socket. `with_admitted_unicast_bind` is crate-internal, and `Transport::admitted`, which reads the operator-signed grant configuration, is its only non-test caller. It validates the content reference, applies `admit_ip_hint` to the full socket (so any scope id or flow label denies) and checks the nonzero port. It then shares `extend_unicast` with the guest path, which applies `unicast_bind_issue` and allows at most one unicast IP. The capability stores the admitted port, so the listener may bind only that socket. Clients may bind any port on the admitted IP, and both permits reject scoped sockets. Recipe validation denies an unsound admission before any grant is signed.

**Rationale:** The deployment input, not ambient host state, chooses the address. The guest path keeps its existing semantics (any nonzero listener port, no admission reference) through the same internal type. The admission type stays deserializable because the signed configuration carries it; sealing it fully would need a custom verified-grant decoder, and the crate-internal constructor is the cheap part of that.

### Decision: Bind evidence on listener and client

**Choice:** `EndpointCapability::bind_evidence(address)` derives the class from the address: loopback, admitted unicast, guest unicast, or unadmitted unicast (for example a direct-profile acceptor). `Listener::bind_evidence` and `ClientEndpoint::bind_evidence` expose it.

**Rationale:** The evidence is in-memory only and is not serialized into run evidence, so frame evidence, descriptors, loopback configurations and frozen fixtures keep their canonical bytes. Descriptor locators already export the bound IP through `ip_hint_domain`.

### Decision: Signed service configuration carries the admission

**Choice:** `NodeInput.unicast_bind_ref` (optional) becomes `Transport.unicast_bind` with `bind_addr`. Both are serde-defaulted, so loopback configurations are byte-identical. `Transport::capability` denies an admission whose socket differs from `bind_addr`, or whose IP differs from `client_bind_addr`. The live cohort lowering admits a member's non-loopback `peer_addr` under the run-scoped reference `unicast-bind:<member>`.

**Rationale:** The admission is part of the operator-signed grant configuration, so a node cannot widen its own bind.

## Risks / Trade-offs

- The positive bound-and-serve test needs a routed non-loopback IPv4 address. A host without one returns early, and the live campaign remains the multi-VM qualification.
