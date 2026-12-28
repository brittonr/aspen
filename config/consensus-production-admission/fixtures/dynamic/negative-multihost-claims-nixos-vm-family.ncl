# Negative: multi-host LAN declaration attempting to claim a `*-nixos-vm` capability family.
let DynamicDeclaration = import "../../dynamic-declaration.ncl" in
let Declared = import "../../environments/onix-home-lan-4vm-dynamic-v1.ncl" in
let Scope =
  Declared.capability_scope
  & {
    allowed_families | force = Declared.capability_scope.allowed_families @ ["durable-restart-nixos-vm"],
  }
in
(Declared & { capability_scope | force = Scope }) | DynamicDeclaration.Declaration
