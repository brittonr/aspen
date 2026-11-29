# Negative: two policies for one declared environment.
let Contracts = import "../contracts.ncl" in
let Synthetic = import "synthetic-environment.ncl" in
(Synthetic.registration & { environment_policies | force = [Synthetic.policy, Synthetic.policy] }) | Contracts.Registration
