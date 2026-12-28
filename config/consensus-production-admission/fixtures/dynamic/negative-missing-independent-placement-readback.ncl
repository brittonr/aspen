# Negative: multi-host declaration attempting to rely on guest endpoint signature alone without
# independent host-layer physical placement readback.
let DynamicDeclaration = import "../../dynamic-declaration.ncl" in
let Declared = import "../../environments/onix-home-lan-4vm-dynamic-v1.ncl" in
let Readback =
  Declared.placement_readback
  & {
    independent_of_guest_endpoint_signature | force = false,
  }
in
(Declared & { placement_readback | force = Readback }) | DynamicDeclaration.Declaration
