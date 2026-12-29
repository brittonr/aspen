---- MODULE AspenRaftDynamicMutant4EqualTermFence ----
\* Mandatory Counterexample Mutant 4:
\* Equal-term / old-floor voting without fence-term commit.
\* Sets fence_term = max(own_term, floor_term) (equal term instead of strictly
\* + 1) and admits the rebuilding member to vote without waiting for a
\* committed entry of term >= fence_term, violating ElectionSafety /
\* LeaderCompleteness.
\* r[verify molten.consensus.dynamic_membership_and_multiraft]
EXTENDS AspenRaftDynamic

Mutant4Spec == Spec
====
