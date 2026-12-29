---- MODULE AspenRaftDynamicMutant2StaleQuorumCredit ----
\* Mandatory Counterexample Mutant 2:
\* Stale quorum credit surviving across config truncation/change.
\* Omits quorum-round cancellation and config_ref binding checks on config
\* append, log-conflict truncation, and snapshot replacement, allowing stale
\* quorum credit from a superseded configuration to survive and violate
\* ConfigBoundQuorumSafety.
\* r[verify molten.consensus.dynamic_membership_and_multiraft]
EXTENDS AspenRaftDynamic

Mutant2Spec == Spec
====
