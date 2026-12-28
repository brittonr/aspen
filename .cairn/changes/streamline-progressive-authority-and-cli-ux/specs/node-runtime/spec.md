## MODIFIED Requirements

### Requirement: Independent producer authentication of the runtime binding
r[molten.startup_binding.authentication] Fresh startup MUST authenticate the selected runtime output against an independently selected full public key authorized for the reviewed producer profile, verify actual content and the actual executing candidate, and MUST reject unsigned, synthetic, stale, tampered, wrong-candidate and evidence-self-trusted output. Nix local-build or content-addressed trust alone MUST NOT suffice. Startup MUST NOT need, read or measure the build closure. Fresh production startup MUST also reject `dev-ephemeral-startup-receipt-v1` fail-closed. The separate `aspen dev up` local development entry point MAY start an unsigned development build ONLY on its isolated dev state root, keyring, `DevTrustAnchor`, and dev-only loopback listener, emitting a distinct non-production `dev-ephemeral-startup-receipt-v1` that fresh production startup rejects fail-closed.

#### Scenario: Experimental real positive control
- GIVEN an actual successfully executed producer runtime output and a separately provisioned explicitly experimental signer selected independently of evidence
- WHEN normal startup authenticates and measures that exact executable and its declared runtime closure
- THEN source admission can pass without claiming production operator approval or compiler correctness.

#### Scenario: Self-trust is not authority
- GIVEN a binding carrying its own key or only local-build/content-addressed trust
- WHEN fresh startup evaluates authentication
- THEN startup rejects before destructive restart preparation, lifecycle writes or activation and preserves lock and prior evidence.

#### Scenario: A signature named like the selected key is not enough
- GIVEN a runtime output whose only signature carries the selected key's name but was made by a different secret key, and a gate running as an unprivileged, non-trusted Nix user
- WHEN fresh startup authenticates the output
- THEN the signature is verified against the selected public key in the verifier client, not by the daemon's configuration, and startup rejects.

#### Scenario: Separate dev up entry point stays isolated while production signed and unsigned rails remain unchanged
- GIVEN the positive signed-production startup rail, the negative unsigned-production startup rail (`nixos-vm-unsigned-startup-denial`), and an unsigned local `aspen dev up --nodes 3` launch
- WHEN each runs
- THEN signed production startup passes without reading or measuring the build closure, unsigned production startup fails closed identically, and `aspen dev up` emits `dev-ephemeral-startup-receipt-v1` which fresh production startup rejects fail-closed.

## ADDED Requirements

### Requirement: Node daemon hot-reloads operational UCAN grants without mutating startup production admission
r[molten.node_runtime.in_place_credential_reload] The long-running node daemon (`aspen node serve` / `molten node serve`) MUST accept verified updated operational UCAN grant sets over its authenticated reload boundary, atomically publishing the updated grants durably and propagating the newest grant generation in memory (via zero-buffering `n0-watcher` notification) without stopping Raft, dataspace, or actor traffic. The reload boundary MUST reject production-policy mutation attempts and MUST keep the startup committed-policy `source_binding_ref` decision immutable for the lifetime of the process; malformed or untrusted reload bundles MUST be rejected without disturbing active operational grants.

#### Scenario: Valid operational grant reload updates active grants atomically without changing startup production decision
- GIVEN a serving node daemon receiving a verified next-window operational UCAN grant bundle
- WHEN the reload boundary validates signatures, scope, and window bounds
- THEN the daemon publishes the updated operational grants durably and swaps them in place with zero downtime while leaving its startup committed-policy production decision identical.

#### Scenario: Invalid reload bundle or attempt to alter startup production admission denies cleanly
- GIVEN a serving node daemon receiving a corrupted/untrusted grant bundle or a payload attempting to override its startup production admission decision
- WHEN reload validation runs
- THEN the daemon emits a canonical denial diagnostic, preserves its existing valid operational grants, and keeps its startup production decision unchanged.
