# Negative: an environment policy missing one required evidence class.
let Contracts = import "../contracts.ncl" in
let Synthetic = import "synthetic-environment.ncl" in
let Partial = std.record.remove "operator-recovery" Synthetic.policy.evidence in
(Synthetic.policy & { evidence | force = Partial }) | Contracts.EnvironmentPolicy
