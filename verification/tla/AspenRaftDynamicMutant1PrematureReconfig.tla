---- MODULE AspenRaftDynamicMutant1PrematureReconfig ----
\* Mandatory Counterexample Mutant 1:
\* Premature reconfiguration before current-term commit.
\* Removes the Raft §4.1 current-term commit barrier from ProposeConfigChange,
\* allowing competing leaders across terms to append divergent single-server
\* removals that form disjoint quorums and violate ElectionSafety.
\* r[verify molten.consensus.dynamic_membership_and_multiraft]
EXTENDS AspenRaftDynamic

Mutant1Spec == Spec
====
