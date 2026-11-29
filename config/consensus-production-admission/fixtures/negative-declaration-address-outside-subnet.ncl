# Negative: a guest address outside its own VM subnet.
let Declaration = import "../declaration.ncl" in
let Declared = import "../environments/onix-home-lan-3vm-v1.ncl" in
let Moved = fun host => if host.member == "molten-vm-a1-1" then host & { address | force = "172.16.2.11" } else host in
(Declared & { hosts | force = std.array.map Moved Declared.hosts }) | Declaration.Declaration
