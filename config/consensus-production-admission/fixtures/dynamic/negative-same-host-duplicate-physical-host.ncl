# Negative: two dynamic multi-host voters placed on the same physical host (`britton-desktop`).
let DynamicDeclaration = import "../../dynamic-declaration.ncl" in
let Declared = import "../../environments/onix-home-lan-4vm-dynamic-v1.ncl" in
let Hosts =
  std.array.map
    (fun host => if host.member == "molten-vm-a2-1" then host & { physical_host | force = "britton-desktop" } else host)
    Declared.hosts
in
(Declared & { hosts | force = Hosts }) | DynamicDeclaration.Declaration
