# Negative: dynamic declaration reusing controller client public key as a member probe public key.
let DynamicDeclaration = import "../../dynamic-declaration.ncl" in
let Declared = import "../../environments/onix-home-lan-4vm-dynamic-v1.ncl" in
let Hosts =
  std.array.map
    (fun host =>
      if host.member == "molten-vm-bd1" then
        host & { probe_public_key | force = Declared.topology.controller_client_public_key }
      else
        host
    )
    Declared.hosts
in
(Declared & { hosts | force = Hosts }) | DynamicDeclaration.Declaration
