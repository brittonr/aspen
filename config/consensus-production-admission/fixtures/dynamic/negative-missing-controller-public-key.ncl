# Negative: dynamic declaration missing `topology.controller_client_public_key`.
let DynamicDeclaration = import "../../dynamic-declaration.ncl" in
let Declared = import "../../environments/onix-home-lan-4vm-dynamic-v1.ncl" in
let Topology = std.record.remove "controller_client_public_key" Declared.topology in
(std.record.remove "topology" Declared & { topology = Topology }) | DynamicDeclaration.Declaration
