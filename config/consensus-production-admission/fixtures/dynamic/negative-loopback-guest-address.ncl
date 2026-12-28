# Negative: dynamic declaration offering a loopback guest address (`127.0.0.1`).
let DynamicDeclaration = import "../../dynamic-declaration.ncl" in
let Declared = import "../../environments/onix-local-nixos-vm-dynamic-v1.ncl" in
let Hosts =
  std.array.map
    (fun host => if host.member == "vm-node-1" then host & { address | force = "127.0.0.1" } else host)
    Declared.hosts
in
(Declared & { hosts | force = Hosts }) | DynamicDeclaration.Declaration
