# Consensus deltas

Amended 2026-12-02 (operator decision): the signed operator approval is removed and the committed environment policy alone admits; the policy names the startup source binding it admits (amendment slices C and D in `tasks.md`).

## ADDED Requirements

### Requirement: Production admission is a typed, fail-closed, environment-scoped decision
r[molten.fabric_consistency.production_admission_decision] Molten MUST register the live replicated Raft engine (`raft` / `live-raft-static-v1`) in the consensus engine registry with a policy-gated production status. It MUST decide that engine's production admission with a pure, typed function of the exact registered descriptor, one declared environment, that environment's committed production policy, and the deciding node's startup source binding. The decision MUST admit only when the policy names the exact profile, version, implementation and environment, binds accepted evidence for every required evidence class, declares a supported rollback posture, and names the deciding node's startup source binding. No operator approval, signature or validity window takes part. A missing or mismatched input MUST deny. Model-only, experimental and disabled engines, and the generic `model` scope, MUST NOT be admitted by policy. The decision itself MUST deny the reserved `production` scope even for an exactly matching policy, and the source loader and the policy export MUST refuse an empty, `model` or `production` environment, so no path relies on the Nickel contract alone. The authored registration MUST default to deny and MUST list no environment policy until an operator commits one. The shell MUST decide for the environment its loaded source declares, never for the reserved `production` scope, and MUST bind the policy's failure model to the canonical hash of that environment's declaration.

#### Scenario: A matching policy admits only its environment
- GIVEN a policy for a declared environment that names the deciding node's startup source binding
- WHEN the decision evaluates it for that environment
- THEN it admits for that environment
- AND the same policy presented for any other environment denies.

#### Scenario: The reserved production scope never admits
- GIVEN a policy for the reserved `production` scope that matches the engine, evidence and the node's startup source binding exactly
- WHEN the decision evaluates it for `production`, or the loader or export is given that scope
- THEN the decision denies naming the reserved scope, and the loader and export refuse it.

#### Scenario: Model engines and partial evidence cannot be admitted by policy
- GIVEN a policy for the in-process model engine, or a live policy that binds evidence for only some required classes
- WHEN the decision runs
- THEN it denies because the engine is not policy-gated or the evidence is incomplete.

#### Scenario: A source whose declaration does not match is refused
- GIVEN an environment policy and its declaration
- WHEN the declaration does not hash to the policy's failure model, or policy and declaration name another environment than the selection
- THEN the shell refuses the source.

### Requirement: A production policy admits only the startup source binding it names
r[molten.fabric_consistency.production_admission_source_binding] An environment policy MUST name a startup source binding (`source_binding_ref`, the BLAKE3 of the runtime binding's `binding.json`, the same value evidence bundles carry as `binding_ref`). The Nickel contract, the policy export and the kernel parser MUST refuse a policy without one or with a value that is not a content ref. The decision MUST admit only when the deciding node's own admitted startup source binding equals the policy's, and MUST otherwise deny with a diagnostic naming both bindings. A service start whose selected policy names another binding MUST keep the bound denial and keep serving, MUST record that decision and its diagnostic in its state root, and MUST NOT fail its start for that reason. The startup source binding MUST NOT cover the file that authors policies, so a policy can name the binding of the tree it is committed in.

#### Scenario: The evidenced runtime is admitted
- GIVEN a policy that names binding A, and a node whose admitted startup source binding is A
- WHEN the node starts in the policy's environment
- THEN the decision admits and the start pins it.

#### Scenario: An upgraded node keeps serving in the bound denial
- GIVEN a policy that names binding A, and a node that now runs binding B
- WHEN the node starts
- THEN the decision denies with a diagnostic naming A and B, the start records it and holds no pin
- AND the node serves with the bound denial, as a node without a selection does.

#### Scenario: A policy without a binding is refused
- GIVEN a policy with no `source_binding_ref`, or one that is not a content ref
- WHEN it is checked by the Nickel contract, exported, or parsed by the kernel
- THEN it is refused.

### Requirement: The evidence a policy binds was gathered on the binding it admits
r[molten.fabric_consistency.production_evidence_binding] An evidence bundle MUST refuse a campaign summary that ran on another startup source binding than the bundle's `binding_ref`. Operator tooling MUST check that the bundles an operator supplies are exactly the evidence a policy binds, one per bound class, each re-verified against its artifacts and assembled for the policy's environment and startup source binding.

#### Scenario: Bundles for the policy's binding cover it
- GIVEN a policy and one re-verified bundle per class it binds, each assembled for its environment and binding
- WHEN the operator checks them
- THEN the check reports no finding.

#### Scenario: A bundle for another binding is refused
- GIVEN a bundle assembled for another binding or environment, a missing or repeated class, or a summary from another binding inside a bundle
- WHEN the bundle is assembled or the operator checks it against the policy
- THEN it is refused with a finding that names the mismatch.

### Requirement: Live Raft production status is derived from the decision receipt
r[molten.fabric_consistency.production_admission_consumers] Live Raft start and recovery plans MUST derive their production status and the ref of their production-admission decision receipt from that decision rather than hard-coding either. Every nonproduction consumer MUST accept only the exact denial receipt the shell's decision returns, and MUST deny a plan or proof that claims production or binds another decision receipt. A service whose operator selected a declared environment MUST decide once per start on its admitted startup source binding, pin an admitting receipt, and fail its start when its source does not verify, its cohort is not exactly the declared hosts, or a policy naming its binding still denies. The reliability launch, recipe validation, readiness report and readiness-evidence import MAY additionally accept exactly that pinned receipt, re-derived from the verified source; these consumers MUST accept only the denial:

- the collaboration-scope runtime configuration and child process.

While no environment policy is committed, every path MUST deny.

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
- WHEN a consumer checks a plan or proof bound to that receipt, to a receipt of another binding, or to a substituted receipt
- THEN the reliability launch, readiness report and evidence import accept only the pinned receipt after re-deriving it
- AND the collaboration-scope runtime refuses it.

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

Structurally valid or fabricated receipts, pure transition tests, and same-process replicas are insufficient. Production admission MUST be recorded only as the environment-scoped decision receipt of `molten.fabric_consistency.production_admission_decision`, which binds the committed environment policy, the exact engine descriptor and the deciding node's startup source binding. Runtime production status MUST be derived from that receipt.

#### Scenario: Complete environment-scoped evidence admits
- GIVEN a live engine profile has passing conformance and distributed failure evidence and a committed policy for a declared environment on the runtime that evidence ran on
- WHEN production admission evaluates the exact implementation identity and profile version on that runtime
- THEN the registry may mark it production-admitted only for that scope.

#### Scenario: Same-process fixture cannot prove production quorum
- GIVEN an engine fixture models several replicas inside one process and emits structurally valid quorum receipts
- WHEN production admission runs
- THEN it denies live production status
- AND retains the fixture only as model, simulation, or diagnostic evidence.

#### Scenario: No policy denies
- GIVEN no committed environment policy for a live engine
- WHEN production admission runs
- THEN it denies
- AND every consumer of the engine's start plans keeps production status false.
