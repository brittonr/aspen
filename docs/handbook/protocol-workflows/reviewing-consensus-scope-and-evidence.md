# Reviewing consensus scope and evidence

Mode: Review checklist

Apply this checklist to a change, operational report, or proposed demonstration that combines protocol sessions, coordination, and Raft membership. Record an answer and an artifact/source pointer for each relevant question; mark an inapplicable item with its reason. This is a source-checked review procedure, not a report that the checks ran. Return to the [Handbook](../README.md) for related workflows.

The governing [architecture](../../architecture.md#consensus-layer-in-tree-raft-and-the-in-process-control-registry) distinguishes replicated in-tree Raft from the single-process control registry and restricts their scope to explicit control-plane state. Neither path calls Trellis. Ordinary actor messages, ordinary choreography traffic, blob transfer, gossip fanout, and local-only assertions are outside that scope. OpenRaft is not selected or adapted. The [consistency companion](../../technical/membership/consistency-and-fastpath-nonclaims.md) explains why a consistency-shaped artifact is not proof of a live service.

## Scope and ownership acceptance

- [ ] **What state needs agreement?** Name the exact registry pointer, configuration, receipt index, replay ledger, membership configuration, or explicit lock/lease. Evidence: the request/command and its owning implementation, not the word “distributed” in a design description.
- [ ] **Are ordinary messages still outside consensus?** Trace one representative actor or choreography message. Evidence: separate message and control-plane command paths. Reject a justification that every workflow step must enter Raft merely because one step changes control-plane state.
- [ ] **Does choreography stop at orchestration?** Identify the endpoint transition and the consensus operation it invokes, if any. Evidence: the protocol manifest and adapter boundary. Do not accept choreography as a replacement implementation of Raft internals.
- [ ] **Is the execution class explicit?** Label each item pure law, local fixture/model, filesystem CLI effect, or live adapter observation. Evidence: constructors and actual recorded execution. A pure helper returning a commit-shaped record is not automatically a live commit.

## Protocol evidence acceptance

- [ ] **Does the install match the manifest?** Retain the canonical manifest, install receipt, decision, and projected endpoint values. Evidence: the [install/replay path](../../../crates/molten-protocol-session-core/src/conversation/admit.rs), including denial diagnostics when applicable.
- [ ] **Are operations tied to their real prior states?** Check protocol, session, role, prior-state reference, message reference, and next-state reference together. Evidence: canonical values sufficient for the [operation gate](../../../crates/molten-protocol-session-core/src/conversation/audit/checks.rs), not only their displayed names.
- [ ] **Is completion a complete supplied trace?** Require initial states and unique passing successors to terminal states. Evidence: no missing-state or ambiguous-successor diagnostics from the relevant gate. Do not infer live acknowledgement or effect completion from a terminal local state alone.
- [ ] **Are facade descriptors kept non-effectful?** Evidence: a caller that still admits actual effects through its normal gates. The [typed facade document](../../choreography-typed-facade.md) explicitly excludes authority, policy, resource, provenance, and transport trust grants.

## Coordination evidence acceptance

- [ ] **Was the actual runtime constructor reviewed?** The inspected [coordination constructor](../../../crates/molten-coordination-core/src/machine.rs) uses a fixture manifest and `new_control_registry_model_runtime`. Evidence: the selected call path, not a manifest field that merely names a control group. Do not approve a live-cluster claim using this CLI model alone.
- [ ] **Is replay scope stated accurately?** Exact duplicates emit a new `duplicate-replay` receipt linking prior output, preserve state, and create no new commit/assertions. Evidence: `prior_receipt_ref`, transition kind, preserved-state reference, and [duplicate handler](../../../crates/molten-coordination-core/src/pipeline/refusal.rs). Changed requests under the same operation identity must be reviewed as conflicts.
- [ ] **Are report aggregation rules understood?** Evidence: the [CLI apply loop](../../../crates/molten-cli/src/cli/workflow/coordination/ops.rs) versus the [fixture report constructor](../../../crates/molten-coordination-core/src/tally.rs). Apply records a nonpassing aggregate when an operation denies; the mixed-case fixture constructs a passing fixture report despite intentional negative cases. Neither is a claim of atomic rollback of the entire batch.
- [ ] **Is read consistency explicit?** Retain the requested mode and corresponding evidence. An observation-only status assertion must not silently become permission to act or a stronger freshness claim.

## Membership evidence acceptance

- [ ] **Is connectivity separated from membership admission?** Evidence: `peer_session_scope` is `raft-membership`, and the requested role is one of `voter`, `non-voter`, or `learner`. A connected peer alone is insufficient; the [connectivity companion](../../technical/membership/connectivity-versus-membership.md) explains the broader distinction.
- [ ] **Who resolves the ten evidence categories?** Preflight checks nonempty authority, policy, resource, source-gate, provenance, compatibility, snapshot, replay, quorum-safety, and operator-evidence collections. Evidence: their legitimate producers and the caller's validation path. The helper's presence checks are not independent verification of their content or currentness.
- [ ] **Is preflight bound to the intended commit?** In [membership source](../../../crates/molten-protocol-cluster-core/src/raft_membership_core/mod.rs), membership receipts carry `request-ref`, a canonical digest of every request field including all ten evidence categories. `commit` requires a passing preflight whose receipt digest matches its value and whose schema, group, target peer and session, role, configuration, quorum evidence, and `request-ref` equal a fresh preflight of the same request; a passing receipt for any other request, including one differing only in an evidence collection, denies with field-level diagnostics. Group, peer, session, and configuration references must be canonical BLAKE3 refs. Evidence content and currentness still come from the caller.

## Worked review outcome

Suppose a proposal presents a passing local coordination fixture report and a passing membership commit receipt as proof that a connected node became a live voter. The checklist rejects that conclusion without discarding the artifacts. The fixture demonstrates a model path; the membership helper evaluates supplied evidence categories and emits records. Neither artifact alone establishes a live configuration change, durability, current authority, or quorum participation.

The review should request the actual admitted membership operation, its subject/configuration binding, effect owner, and observed live outcome. Preserve the narrow source observations: receipt serialization includes subject fields, quorum-safety refs, and a digest of the whole request rather than every evidence collection in clear, and commit binds its preflight to that exact request digest. These are source-review limits, not reproduced vulnerabilities or executed failure results.

Final acceptance should state exactly what was executed, what was only inspected, and which claim remains unsupported. Canonical Preserves+BLAKE3 identifies evidence; receipt existence, signatures, and fixture success do not create authority or establish exactly-once effects or production readiness.

## Sources

- [Handbook](../README.md)
- [Architecture and consensus scope](../../architecture.md#consensus-layer-in-tree-raft-and-the-in-process-control-registry)
- [Typed choreography facade](../../choreography-typed-facade.md)
- [Consistency and fast-path non-claims](../../technical/membership/consistency-and-fastpath-nonclaims.md)
- [Connectivity versus membership](../../technical/membership/connectivity-versus-membership.md)
- [Coordination model constructor](../../../crates/molten-coordination-core/src/machine.rs)
- [Duplicate evidence implementation](../../../crates/molten-coordination-core/src/pipeline/refusal.rs)
- [Membership preflight, commit, and tests](../../../crates/molten-protocol-cluster-core/src/raft_membership_core/mod.rs)
