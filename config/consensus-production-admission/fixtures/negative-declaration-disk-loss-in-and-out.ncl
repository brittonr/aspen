# Negative: a declaration that still places the unqualified `disk-loss` out of model, so a single
# member's disk loss would be both in and out of it.
let Declaration = import "../declaration.ncl" in
let Declared = import "../environments/onix-home-lan-3vm-v1.ncl" in
(Declared & { out_of_model | force = Declared.out_of_model @ ["disk-loss"] }) | Declaration.Declaration
