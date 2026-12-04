# Negative: the controller's client public key is also a member's probe public key.
let Declaration = import "../declaration.ncl" in
let Declared = import "../environments/onix-home-lan-3vm-v1.ncl" in
let Probe = (std.array.first Declared.hosts).probe_public_key in
(Declared & { topology.controller_client_public_key | force = Probe }) | Declaration.Declaration
