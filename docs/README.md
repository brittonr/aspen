# Aspen documentation map

<a id="molten-documentation-map"></a>

Start with the [project README](../README.md) for what Aspen does, its current
status, and the first local workflow. Use this map to find a task guide, understand
a subsystem, or inspect the evidence behind a claim.

**Aspen** is the project and release name. **Molten** is its implementation
codename; existing commands, crates, the default branch, and protocol identifiers
still use `molten`. Copy those identifiers as written.

The workflow handbook explains how to work with Aspen. The technical companion
explains how it works. Both link to source and supplement the governing
architecture and subsystem documents.

## Start with your task

| Question | Entry point |
| --- | --- |
| Where do I find commands, build checks, and release limits? | [Runtime and CLI reference](runtime-reference.md), [development reference](development.md), and [release status](release-status.md). |
| How do I contribute, inspect a workflow, or diagnose a failure? | [Workflow handbook](handbook/README.md): 100 walkthroughs, how-to guides, references, troubleshooting articles, and review checklists. |
| Why does a subsystem work this way, and where do its guarantees stop? | [Technical companion](technical/README.md): 100 implementation-focused articles on invariants, failure cases, and evidence boundaries. |
| What is the architecture and ownership model? | [Architecture](architecture.md), [distributed-system fabric](distributed-system-fabric.md), [modularity boundaries](modularity-boundaries.md), and the [system atlas](atlas.md). |
| What evidence supports a change or operational claim? | [Proof workflow](proof-workflow.md), [distributed testing](distributed-testing.md), [capability qualification report](capability-qualification-report.md), [dependency advisory audit](dependency-advisory-audit.md), [release dependency explanations](release-dependency-explanations.md), and [production runbooks](production-operator-runbooks.md). |

## Governing subsystem entry points

These links are a starting map, not a replacement inventory of requirements.

- **Authority and effects:** [nominal references](nominal-authority-references.md), [fabric port ownership](fabric-port-ownership.md), [node-state filesystem authority](node-state-filesystem-authority.md), and [effect profiles](effect-manifest-profiles.md).
- **Deployment:** [NixOS service module](nixos-service-module.md) and [live Raft production admission across an upgrade](live-raft-production-admission.md).
- **Execution:** [system extensions](system-extension-runtime.md), [native extension host](native-system-extension-host.md), [Wasm components](wasm-component-runtime.md), and [bounded execution](fabric-execution.md).
- **Composed jobs and qualification:** [checked JobDag composition](job-dag-composition.md), [bounded ChaosControl client](chaoscontrol-bounded-client.md) and its [ChaosControl guest node contract](chaoscontrol-guest-node.md), and [exact capability qualification](capability-qualification-report.md).
- **Distributed mechanisms:** [transport sessions](fabric-transport-session-runtime.md), [bounded direct streams](direct-lan-streaming.md), [inbound admission rate-limit review](inbound-admission-rate-limit-review.md), [membership and placement](fabric-membership-placement.md), [optional compute capacity](compute-capacity.md), [cryptographic identity](fabric-cryptographic-identity.md), [time and scheduling](fabric-time-scheduler-runtime.md), the [production Raft model check](raft-tla.md), and the [fast-path TLA+ model](consensus-fastpath-tla.md).
- **Data movement:** [content stores](content-store-adapter.md), [DAG sync](dag-sync.md), [content replication](content-replication.md), and [coordination delivery](coordination-delivery.md).
- **World lifecycle:** [commits](world-commit.md), [branch heads](world-branch-heads.md), [merge](world-state-diff-and-merge.md), [promotion](world-promotion-and-effect-release.md), and [operator workflows](world-operator-workflows.md).
- **Development and review:** [reproducible dependencies](reproducible-dependencies.md), [test workspaces](test-workspace-authority.md), [Nickel toolchain](nickel-toolchain.md), and [authority audits](ast-grep-runtime-authority-audits.md).

## How to interpret a document

Explanatory prose, source inspection, fixture observations, live observations, and canonical evidence establish different things. A command example is not a recorded execution. A fixture pass is not production readiness. A receipt's identity is not permission to act. The handbook and technical companion preserve these distinctions and link to the implementation behind specific claims.

Some articles identify unresolved differences between governing prose and inspected code. Read them as scoped review findings, not reproduced bug reports or newly approved exceptions. Consult the exact implementation and accepted requirements before relying on a disputed guarantee. The [technical companion's discrepancy pointers](technical/README.md#reading-source-discrepancies) collect several examples.

Accepted requirements live under [`.cairn/specs/`](../.cairn/specs/); active lifecycle work lives under [`.cairn/changes/`](../.cairn/changes/). Neither companion collection changes those requirements or supplies lifecycle approval.

For pages whose behavioral claims depend on named source, use the
[source-sensitive page map](source-sensitive-pages.md) during review. It is a
bounded pointer list, not a second specification registry.

The [open issue triage](open-issue-triage.md) separates implemented issues from
those blocked on hardware, live qualification, or missing service contracts. It
is a review record, not a completion claim. The
[deferred decision record](deferred-decisions.md) records explicit no-go
decisions and their reopening triggers. The
[external pilot tracker](external-pilot-tracker.md) is the integration checklist
for one bounded external workflow; it does not qualify the workflow by itself.
