# Negative: two declared hosts share one LAN address.
let Declaration = import "../declaration.ncl" in
let Declared = import "../environments/onix-home-lan-3vm-v1.ncl" in
let Hosts = std.array.map (fun host => host & { address | force = "192.168.1.252" }) Declared.hosts in
(Declared & { hosts | force = Hosts }) | Declaration.Declaration
