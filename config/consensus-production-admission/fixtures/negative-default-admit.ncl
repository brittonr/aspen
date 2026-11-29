# Negative: a registration whose default decision admits.
let Contracts = import "../contracts.ncl" in
let Registration = import "../registration.ncl" in
(Registration & { default_decision | force = "admit" }) | Contracts.Registration
