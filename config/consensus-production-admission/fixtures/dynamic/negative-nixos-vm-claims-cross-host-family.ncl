# Negative: hermetic NixOS-VM rail attempting to claim a `*-cross-host` capability family.
let DynamicDeclaration = import "../../dynamic-declaration.ncl" in
let Declared = import "../../environments/onix-local-nixos-vm-dynamic-v1.ncl" in
let Scope =
  Declared.capability_scope
  & {
    allowed_families | force = Declared.capability_scope.allowed_families @ ["quorum-loss-and-recovery-cross-host"],
  }
in
(Declared & { capability_scope | force = Scope }) | DynamicDeclaration.Declaration
