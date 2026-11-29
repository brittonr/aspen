# Negative: two voters' guests on one physical host.
let Declaration = import "../declaration.ncl" in
let Declared = import "../environments/onix-home-lan-3vm-v1.ncl" in
let Hosts = std.array.map (fun host => host & { physical_host | force = "britton-desktop" }) Declared.hosts in
(Declared & { hosts | force = Hosts }) | Declaration.Declaration
