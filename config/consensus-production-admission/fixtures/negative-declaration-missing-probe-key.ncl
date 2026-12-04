# Negative: a declared member without its readiness probe public key.
let Declaration = import "../declaration.ncl" in
let Declared = import "../environments/onix-home-lan-3vm-v1.ncl" in
let Hosts = std.array.map (fun host => std.record.remove "probe_public_key" host) Declared.hosts in
(Declared & { hosts | force = Hosts }) | Declaration.Declaration
