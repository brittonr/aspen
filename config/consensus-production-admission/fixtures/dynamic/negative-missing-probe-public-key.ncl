# Negative: dynamic declaration member missing `probe_public_key`.
let DynamicDeclaration = import "../../dynamic-declaration.ncl" in
let Declared = import "../../environments/onix-home-lan-4vm-dynamic-v1.ncl" in
let Hosts = std.array.map (fun host => std.record.remove "probe_public_key" host) Declared.hosts in
(Declared & { hosts | force = Hosts }) | DynamicDeclaration.Declaration
