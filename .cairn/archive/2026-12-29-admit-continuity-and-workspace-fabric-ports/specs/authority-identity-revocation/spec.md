## ADDED Requirements

### Requirement: Biometric UCAN lease approval and attenuation bind directly to molten-capability-authority-core
r[molten.authority.biometric_ucan_lease_binding] Aspen MUST bind `onix.mesh.lease.v1` biometric UCAN lease approval and delegation attenuation directly to `molten-capability-authority-core`. A `LeaseRequestAssertion` MUST specify the exact target fabric ports, dataspace namespace scope, operation classes, resource bounds, and finite expiry. Minting or attenuating a lease MUST require verifiable hardware-key or biometric approval evidence bound to the canonical BLAKE3 digest of the request and parent delegation, and `molten-capability-authority-core` MUST enforce strict non-escalating attenuation in `#![no_std]` pure validation. Unknown caveats, wider scopes, extended expiries, missing revocation refs, or ambient transport-identity claims MUST deny fail-closed and emit canonical Preserves denial receipts.

#### Scenario: Biometric approval mints an attenuated lease for a Continuity port
- GIVEN a valid `LeaseRequestAssertion` requesting scoped access to `onix.mesh.drop.v1` within a parent delegation's port, namespace, byte-limit, and expiry bounds, accompanied by verified hardware-key biometric approval evidence
- WHEN `molten-capability-authority-core` evaluates lease admission over `onix.mesh.lease.v1`
- THEN it mints an attenuated UCAN lease delegation carrying explicit expiry, scope, and revocation refs
- AND records a canonical Preserves admission receipt without exposing private key or biometric material.

#### Scenario: Escalating attenuation or unattested approval denies fail-closed
- GIVEN a lease request attempting to widen port scope from `onix.mesh.lens.v1` to `onix.mesh.drop.v1`, extend expiry beyond its parent delegation, or omit valid biometric/hardware approval evidence
- WHEN `molten-capability-authority-core` validates the delegation chain
- THEN lease minting denies fail-closed before any capability or dataspace facet is granted
- AND emits canonical escalation-denial evidence.

### Requirement: Mid-stream lease revocations propagate over molten/observe/1 with immediate cleanup
r[molten.authority.midstream_observe_revocation] Aspen MUST propagate canonical revocation records for biometric UCAN leases, delegations, keys, and sessions over `molten/observe/1`. Active `IrohPeerMesh` (`molten/mesh-pool/2`) streams and `molten-dataspace-core` facets subscribed to `molten/observe/1` MUST deterministically enforce mid-stream revocation as soon as a matching revocation record is observed — halting further frame delivery, closing or fencing affected streams, retracting lease-bound Continuity assertions, and emitting canonical revocation-enforcement receipts without waiting for lease expiry.

#### Scenario: Mid-stream revocation halts an active drop stream and retracts assertions
- GIVEN an active `onix.mesh.drop.v1` transfer stream and replicated `WorkspaceContinuityAssertion` backed by a non-expired biometric UCAN lease
- WHEN the lease holder or authority revokes the lease and publishes the canonical revocation record over `molten/observe/1`
- THEN connected peers immediately fence and halt further delivery on the affected stream
- AND `molten-dataspace-core` retracts every assertion bound to the revoked lease and emits a canonical revocation-cleanup receipt.

#### Scenario: Revoked lease cannot resume or re-assert after reconnect
- GIVEN a lease whose canonical revocation ref has been recorded via `molten/observe/1`
- WHEN the former holder reconnects over `molten/mesh-pool/2` and presents the revoked UCAN lease token before its original wall-clock expiry
- THEN `molten-capability-authority-core` rejects the presentation fail-closed
- AND denies stream binding and dataspace assertion admission with canonical revocation-denial evidence.
