# Negative: an environment policy whose startup source binding is a path, not a `blake3:` ref.
let Contracts = import "../contracts.ncl" in
let Synthetic = import "synthetic-environment.ncl" in
(Synthetic.policy & { source_binding_ref | force = "result/binding.json" }) | Contracts.EnvironmentPolicy
