## ADDED Requirements

### Requirement: Live reliability cohorts use immutable contracts
r[molten.testing.live_reliability_cohort] Molten MUST bind immutable ChaosControl semantic-history, checker, model, OnixOS live-reliability, OnixOS native-service, Molten build, service profile, generator, deployment, and adapter identities. Mutable sibling paths MUST NOT become evidence-bearing runtime inputs.

#### Scenario: Exact live cohort is admitted
- GIVEN every producer, consumer, schema, model, build, deployment, adapter, and bound identity is complete
- WHEN cohort preflight runs
- THEN it MUST produce one exact cohort ref and bounded execution plan.

#### Scenario: Mutable checkout is the only identity
- GIVEN configuration names only a workspace-relative producer checkout
- WHEN evidence-bearing preflight runs
- THEN it MUST reject the cohort before build, deployment, or network effects.

### Requirement: Live reliability evidence imports fail closed
r[molten.testing.live_reliability_evidence] Molten MUST validate external producer identity, cluster and artifact refs, profile, generator plan and choices, history completeness, operation outcomes, fault stages, recovery observations, checker cohort, verdict, witness, teardown, and non-claims. The importer MUST emit a canonical external-evidence receipt or a typed rejection.

#### Scenario: Complete invalid run imports
- GIVEN a complete live bundle contains a model violation and matching bounded witness
- WHEN offline import runs
- THEN Molten MUST retain the invalid result as external failure evidence without granting authority.

#### Scenario: Selected fault is presented as observed
- GIVEN a bundle records fault selection without matching effect observation
- WHEN import validation runs
- THEN it MUST reject the observed-fault claim or classify the run as incomplete.

### Requirement: Reliability profiles remain separate
r[molten.testing.live_reliability_claim_boundary] Molten MAY share operation corpora and invariant names across simulation, NixOS VM, ChaosControl KVM, and OnixOS live runs. Every profile MUST retain distinct environment, adapter, fault, time, checker, and non-claim facts. No profile MAY substitute for another.

#### Scenario: All profiles return valid
- GIVEN all admitted profiles evaluate matching operation corpora without a reported violation
- WHEN evidence is assembled
- THEN each result MUST retain its own bounded claim and MUST NOT become universal consensus evidence.

#### Scenario: Live result is promoted to release proof
- GIVEN a consumer labels one bounded live result as production readiness or release eligibility
- WHEN claim admission runs
- THEN it MUST reject the promoted role.

### Requirement: Live reliability preserves a functional core
r[molten.testing.live_reliability_boundary] Generator planning, workload projection, outcome mapping, profile and cohort admission, evidence import, cross-profile comparison, and claim classification MUST be pure deterministic logic. Service calls, OnixOS control, files, network, checkers, persistence, and rendering MUST remain shells.

#### Scenario: Import decision runs in memory
- GIVEN parsed live evidence and expected cohort facts
- WHEN evidence admission runs
- THEN it MUST return the same result without files, environment, processes, network, wall clocks, OnixOS, or external tools.

### Requirement: Live reliability covers positive and negative paths
r[molten.testing.live_reliability_validation] The change MUST include positive and negative tests for profiles, cohorts, public clients, histories, outcomes, faults, recovery, checker results, evidence import, profile separation, and claim boundaries.

#### Scenario: Selected live validation rail runs
- GIVEN valid no-fault and recovery fixtures plus stale-read, lost-write, malformed-history, incomplete-recovery, checker-disagreement, teardown-gap, and overclaim fixtures
- WHEN validation runs
- THEN valid fixtures MUST pass and each negative fixture MUST fail with its expected stable class.

### Requirement: Live campaign authority derives only from published public keys
r[molten.testing.live_reliability_authority] `molten reliability live-authority` MUST lower a live cohort only from an admitted `onixos.live-public-keys.v1` manifest, with exact schema, algorithm and matching key spellings. It MUST admit each secret the host holds only when that secret's public half is the key published for its slot. It MUST write unsigned policy and grants, never sign, never open a state root, and never replace an existing file.

#### Scenario: A host holds another member's secret
- GIVEN a node whose held probe secret does not match its published probe key
- WHEN live-authority runs
- THEN it denies before writing any authority file

### Requirement: Node transport keys are installed once and purpose-separated
r[molten.testing.live_reliability_transport_key] `molten reliability transport-key` MUST install the node-owned transport key at the file the signed configuration names, owner-only. It MUST NOT replace an installed key or accept a key whose public half is the operator, probe or client key.

#### Scenario: A signing key is offered as the transport key
- GIVEN a provisioned root and the probe secret offered as its transport key
- WHEN transport-key runs
- THEN it denies and installs nothing

### Requirement: Client roots verify probes without probe secrets
r[molten.testing.live_reliability_client_root] `molten reliability provision` MUST accept, for a client root, a `molten.live-probe-public-key.v1` document naming only the probe public key the grant names. It MUST persist no probe secret, so that root can verify readiness probes but never sign one. A wrong schema, a malformed key, or a key other than the grant's MUST deny.

#### Scenario: A foreign probe public key is supplied
- GIVEN a grant naming node-a's probe key and node-b's probe public key
- WHEN a client root is provisioned
- THEN provisioning denies

### Requirement: Live campaign intake refuses blocked rails
r[molten.testing.live_reliability_intake] `molten reliability intake` MUST convert one retained OnixOS campaign into import inputs only when the rail's receipt states empty `protocol_violations` and `history_issues` facts. A missing fact MUST deny. It MUST record teardown as complete only when the terminal history event, the runner's VM teardown and the rail's teardown fact all agree. The campaign script MUST exit non-zero unless the rail classification is `bounded-live-valid` and verification, intake, check and import all succeed.

#### Scenario: The rail recorded a protocol violation
- GIVEN a retained campaign whose rail receipt lists a protocol violation
- WHEN intake runs
- THEN it denies with no import input written

### Requirement: Live campaign evidence states its non-claims
r[molten.testing.live_reliability_campaign_non_claims] Every imported live receipt MUST state these non-claims, and the campaign inputs MUST repeat them: one host, disposable VMs, disposable keys and source trust, no WAN or multi-host proof, and no production admission. The receipt tokens are `multi-host`, `wide-area-network`, `persistent-cluster`, `key-and-source-trust-custody` and `production-admission`, alongside the importer's existing non-claims.

#### Scenario: A single-host run is presented as multi-host
- GIVEN an imported live receipt
- WHEN a consumer reads its claims
- THEN the receipt lists `multi-host`, `wide-area-network`, `persistent-cluster`, `key-and-source-trust-custody` and `production-admission` among its non-claims
