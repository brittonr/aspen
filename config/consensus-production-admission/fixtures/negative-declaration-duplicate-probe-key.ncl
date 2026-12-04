# Negative: two declared members share one probe public key.
let Declaration = import "../declaration.ncl" in
let Declared = import "../environments/onix-home-lan-3vm-v1.ncl" in
let Shared = (std.array.first Declared.hosts).probe_public_key in
let Hosts = std.array.map (fun host => host & { probe_public_key | force = Shared }) Declared.hosts in
(Declared & { hosts | force = Hosts }) | Declaration.Declaration
