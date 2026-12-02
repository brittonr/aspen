# Negative: an environment policy that names no startup source binding.
let Contracts = import "../contracts.ncl" in
let Synthetic = import "synthetic-environment.ncl" in
(std.record.remove "source_binding_ref" Synthetic.policy) | Contracts.EnvironmentPolicy
