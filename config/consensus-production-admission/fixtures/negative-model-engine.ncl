# Negative: an environment policy naming the in-process model engine rather than live Raft.
let Contracts = import "../contracts.ncl" in
let Synthetic = import "synthetic-environment.ncl" in
(Synthetic.policy & { implementation_id | force = "in-process-raft-control-registry-v1" }) | Contracts.EnvironmentPolicy
