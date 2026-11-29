# Consensus deltas

## ADDED Requirements

### Requirement: Production admission is a typed, fail-closed, environment-scoped decision
r[molten.fabric_consistency.production_admission_decision] Molten MUST register the live replicated Raft engine (`raft` / `live-raft-static-v1`) in the consensus engine registry with a policy-gated production status. It MUST decide that engine's production admission with a pure, typed function of the exact registered descriptor, one declared environment, that environment's production policy, an operator approval receipt, and an explicit evaluation time. The decision MUST admit only when both of the following hold:

- the policy names the exact profile, version, implementation and environment, binds accepted evidence for every required evidence class, and declares a supported rollback posture;
- the approval names that policy, the exact descriptor, the environment, the policy's failure model, and exactly the policy's evidence refs, and the evaluation time falls inside an approval window the policy bounds.

A missing, mismatched, expired, not-yet-valid or unevaluable input MUST deny. Model-only, experimental and disabled engines, and the generic `model` scope, MUST NOT be admitted by policy. The kernel MUST parse approvals and MUST NOT build them. The authored registration MUST default to deny and MUST list no environment policy until an operator approves one. The shell MUST accept an approval only inside an envelope whose ed25519 signature over the approval's canonical packed Preserves bytes verifies under the operator public key pinned in the source tree, from an approval naming that operator. It MUST decide for the environment its loaded source declares, never for the reserved `production` scope, and MUST bind the policy's failure model to the canonical hash of that environment's declaration.

#### Scenario: Matching policy and approval admit only their environment
- GIVEN a policy for a declared environment and an operator approval whose refs match it and the exact live descriptor
- WHEN the decision evaluates inside the approval window for that environment
- THEN it admits for that environment
- AND the same policy and approval presented for any other environment deny.

#### Scenario: Missing, mismatched or expired approval denies
- GIVEN an environment policy for the live descriptor
- WHEN the approval is absent, names another policy, descriptor, environment, failure model or evidence set, exceeds the policy's window bound, or the evaluation time is absent, before approval, or at or after expiry
- THEN the decision denies and names each failed binding.

#### Scenario: Model engines and partial evidence cannot be admitted by policy
- GIVEN a policy and approval for the in-process model engine, or a live policy that binds evidence for only some required classes
- WHEN the decision runs
- THEN it denies because the engine is not policy-gated or the evidence is incomplete.

#### Scenario: No approval can be minted in production code
- GIVEN the kernel and shell sources
- WHEN the policy check scans them for the operator approval record
- THEN only the kernel's parser and the kernel and shell test builders name it
- AND the authored registration lists no environment policy and defaults to deny.

#### Scenario: Only an approval signed by the pinned operator is loaded
- GIVEN an environment policy, its declaration and a signed approval envelope
- WHEN the signature is by another key, the approval bytes or signature are altered, the approval names another operator, or the declaration does not hash to the policy's failure model
- THEN the shell refuses the source
- AND an authentic approval for another policy, or evaluated outside its window, does not admit.

### Requirement: Live Raft production status is derived from the decision receipt
r[molten.fabric_consistency.production_admission_consumers] Live Raft start and recovery plans MUST derive their production status and the ref of their production-admission decision receipt from that decision rather than hard-coding either. Every nonproduction consumer MUST accept only the exact denial receipt the shell's decision returns, and MUST deny a plan or proof that claims production or binds another decision receipt. A service whose operator selected a declared environment MUST decide once per start with an admitted clock, pin that receipt, and fail its start when the decision does not admit or its cohort is not exactly the declared hosts. The reliability launch, recipe validation, readiness report and readiness-evidence import MAY additionally accept exactly that pinned receipt, re-derived from its verified source at the pinned evaluation time, for its declared environment only; the collaboration-scope runtime MUST accept only the denial. A serving host MUST fail-stop when its pinned approval expires. The consumers are:

- the reliability launch and recipe validation;
- the collaboration-scope runtime configuration and child process;
- the readiness report;
- readiness-evidence import.

While no operator has approved an environment, no signed approval exists, and every path MUST deny.

#### Scenario: Plans carry the bound denial
- GIVEN a valid live replica start input
- WHEN the shell plans the start or recovers a plan whose production fields were substituted
- THEN the plan reports production as not admitted
- AND it binds the ref of the shell's denial receipt.

#### Scenario: Substituted or promoted claims are refused
- GIVEN a plan, running service or readiness proof, and no pinned admission for its consumer
- WHEN it claims production, or binds a decision receipt other than the shell's denial
- THEN the consumer refuses it.

#### Scenario: A pinned admission is accepted only as pinned
- GIVEN a service start that pinned an admitting decision for its declared environment
- WHEN a consumer checks a plan or proof bound to that receipt, to a receipt from another evaluation time, or to a substituted receipt
- THEN the reliability launch, readiness report and evidence import accept only the pinned receipt after re-deriving it
- AND the collaboration-scope runtime refuses it, and an expired approval stops the service.

## MODIFIED Requirements

### Requirement: Production admission requires live distributed evidence
r[molten.fabric_consistency.production_admission] Molten MUST deny production admission for an engine implementation profile until accepted evidence demonstrates all of the following within the exact declared environment and failure model:

- separate process identity and separate durable namespaces;
- admitted live transport;
- quorum formation and loss, and elections or equivalent progress;
- commit and supported read currentness;
- process crash and restart, durable recovery, and snapshot catch-up where supported;
- stale-epoch fencing, and placement and membership checks;
- bounded resources and operator recovery.

Structurally valid or fabricated receipts, pure transition tests, and same-process replicas are insufficient. Production admission MUST be recorded only as the environment-scoped decision receipt of `molten.fabric_consistency.production_admission_decision`, which binds the environment policy, the operator approval and the exact engine descriptor. Runtime production status MUST be derived from that receipt.

#### Scenario: Complete environment-scoped evidence admits
- GIVEN a live engine profile has passing conformance and distributed failure evidence plus policy and operator approval for a declared environment
- WHEN production admission evaluates the exact implementation identity and profile version
- THEN the registry may mark it production-admitted only for that scope.

#### Scenario: Same-process fixture cannot prove production quorum
- GIVEN an engine fixture models several replicas inside one process and emits structurally valid quorum receipts
- WHEN production admission runs
- THEN it denies live production status
- AND retains the fixture only as model, simulation, or diagnostic evidence.

#### Scenario: Policy without operator approval denies
- GIVEN an environment policy exists for a live engine but no matching, current operator approval receipt is presented
- WHEN production admission runs
- THEN it denies
- AND every consumer of the engine's start plans keeps production status false.
