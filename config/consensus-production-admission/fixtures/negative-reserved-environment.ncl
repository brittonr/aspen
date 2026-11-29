# Negative: a policy scoped to the generic `production` label instead of a declared environment.
let Contracts = import "../contracts.ncl" in
let Synthetic = import "synthetic-environment.ncl" in
(Synthetic.policy & { environment | force = "production" }) | Contracts.EnvironmentPolicy
