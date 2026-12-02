# Negative: an environment policy that binds every evidence class but single-member disk loss.
let Contracts = import "../contracts.ncl" in
let Synthetic = import "synthetic-environment.ncl" in
let Partial = std.record.remove "single-member-disk-loss" Synthetic.policy.evidence in
(Synthetic.policy & { evidence | force = Partial }) | Contracts.EnvironmentPolicy
