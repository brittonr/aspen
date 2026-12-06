# Patch-transport rerun preregistration

The first nine runs all returned patches that the strict Git transport rejected. All nine are retained as invalid, scored 0 with no quality judge, and yield no prune decision: the artifact transport failed uniformly. No first-run candidate is repaired or substituted.

Run three fresh isolated replicates per condition with the original task, model, inputs, three-response budget, scoring rule, and blinding. Change only the response protocol for all conditions: workers submit exact anchored text edits in JSON, the broker requires each old text to occur exactly once and emits a canonical unified diff for artifact testing. Reject no-op edits or out-of-scope paths. The fresh experiment is the decision sample; keep first-run results separate. Do not tune probes, choose new tasks, or replace invalid replicas after collection begins.
