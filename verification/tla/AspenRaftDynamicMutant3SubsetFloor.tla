---- MODULE AspenRaftDynamicMutant3SubsetFloor ----
\* Mandatory Counterexample Mutant 3:
\* Premature subset-floor rebuild admission without proven committed removal.
\* Allows a rebuilding member in Floor phase to complete its floor using a
\* strict subset of C_auth voters without proven committed removal of the
\* silent voter(s), causing premature admission and violating ElectionSafety.
\* r[verify molten.consensus.dynamic_membership_and_multiraft]
EXTENDS AspenRaftDynamic

Mutant3Spec == Spec
====
