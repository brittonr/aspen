# Negative: a declaration without the campaign controller's client public key.
let Declaration = import "../declaration.ncl" in
let Declared = import "../environments/onix-home-lan-3vm-v1.ncl" in
let Topology = std.record.remove "controller_client_public_key" Declared.topology in
(std.record.remove "topology" Declared & { topology = Topology }) | Declaration.Declaration
