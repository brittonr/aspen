# Negative: a declaration whose host list does not hold exactly its static voter count.
let Declaration = import "../declaration.ncl" in
let Declared = import "../environments/onix-home-lan-3vm-v1.ncl" in
(Declared & { hosts | force = std.array.slice 0 2 Declared.hosts }) | Declaration.Declaration
