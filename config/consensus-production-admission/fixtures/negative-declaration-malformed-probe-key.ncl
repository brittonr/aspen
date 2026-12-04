# Negative: a member's probe public key that is not 64 lowercase hex digits.
let Declaration = import "../declaration.ncl" in
let Declared = import "../environments/onix-home-lan-3vm-v1.ncl" in
let Hosts = std.array.map (fun host => host & { probe_public_key | force = std.string.uppercase host.probe_public_key }) Declared.hosts in
(Declared & { hosts | force = Hosts }) | Declaration.Declaration
