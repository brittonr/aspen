# Negative: an operator approval smuggled into an environment policy; approvals are never authored
# in Nickel.
let Contracts = import "../contracts.ncl" in
let Synthetic = import "synthetic-environment.ncl" in
(Synthetic.policy & { operator_approval = "blake3:2222222222222222222222222222222222222222222222222222222222222222" })
  | Contracts.EnvironmentPolicy
