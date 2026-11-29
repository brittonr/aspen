# Negative: an environment declaration scoped to the reserved `production` label.
let Declaration = import "../declaration.ncl" in
let Declared = import "../environments/onix-home-lan-3vm-v1.ncl" in
(Declared & { environment | force = "production" }) | Declaration.Declaration
