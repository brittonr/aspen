## ADDED Requirements

### Requirement: Dev-ephemeral and production trust domains are isolated by non-interconvertible anchor types and wire domains
r[molten.authority.trust_domain_isolation] `molten-capability-authority-core` MUST enforce non-interconvertible verified anchor types with private constructors (`DevTrustAnchor` vs `ProductionTrustAnchor`), authenticated wire domain separation (`aspen.trust.dev-ephemeral.v1` vs `aspen.trust.production.v1`), isolated state roots/keyrings, and an explicit dev-only listener so dev-cluster tokens, receipts, and anchors cannot compile into or verify against production admission paths or unrelated dev clusters.

#### Scenario: Production admission rejects dev-ephemeral artifacts at compile time and wire decode
- GIVEN a `DevTrustAnchor` passed to a production admission function in a `compile_fail` test, and a signed `dev-ephemeral` UCAN token presented to a production listener or a different dev cluster
- WHEN compiled or verified on the wire
- THEN the compile-fail test refuses compilation and both cross-domain and cross-cluster wire attempts deny fail-closed.

#### Scenario: Dev-ephemeral tokens authorize operations inside their own dev cluster
- GIVEN a `dev up` cluster with its own isolated root, keyring, and `DevTrustAnchor`
- WHEN an actor is deployed and invoked using auto-issued `dev-ephemeral` grants
- THEN admission succeeds within that dev cluster while every emitted receipt records `trust=dev-ephemeral`.

### Requirement: Operational UCAN grants hot-rotate in place without altering committed-policy production admission
r[molten.authority.zero_downtime_hot_renewal] Aspen MUST model **operational UCAN grant** renewal as a pure state machine (`Active` → `RenewalWarning` → `ExpiredNewOpsDenied`, plus immediate `Revoked`) supporting zero-downtime in-place rotation while checking current grant scope, expiry, and revocation at effect time. Production admission MUST remain strictly governed once per start by the committed environment policy matched to startup `source_binding_ref` (zero production-approval windows, reload, or expiry fail-stop). An expired operational grant MUST permit zero new protected effects, and explicit revocation MUST deny immediately fail-closed.

#### Scenario: Hot operational grant rotation succeeds with zero dropped requests and leaves startup production decision immutable
- GIVEN a live 3-node cluster serving continuous writes approaching its operational UCAN grant lead window (including a node running an unpinned binding in bound denial)
- WHEN fresh signed operational grants are rotated in place
- THEN healthy nodes adopt the new operational grants with zero restarts or dropped writes
- AND the startup committed-policy production decision (and any changed-binding denial) remains completely unchanged.

#### Scenario: Expired or revoked operational grant permits zero new protected effects
- GIVEN an operational UCAN grant whose expiry has passed without renewal, or a grant explicitly revoked before expiry
- WHEN a protected effect request arrives carrying that grant
- THEN effect-time admission denies it fail-closed with zero protected mutations executed.
