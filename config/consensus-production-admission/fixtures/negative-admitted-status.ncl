# Negative: a registration that claims production admission instead of the policy-gated status.
let Contracts = import "../contracts.ncl" in
let Registration = import "../registration.ncl" in
(Registration & { production_status | force = "admitted-production" }) | Contracts.Registration
