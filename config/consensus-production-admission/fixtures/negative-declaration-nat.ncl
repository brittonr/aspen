# Negative: a declaration whose VM subnets are joined through NAT.
let Declaration = import "../declaration.ncl" in
let Declared = import "../environments/onix-home-lan-3vm-v1.ncl" in
(Declared & { topology.nat | force = "masquerade" }) | Declaration.Declaration
