# Negative: dynamic declaration attempting a non-single-server reconfiguration jump (`[3, 5, 3]`).
let DynamicDeclaration = import "../../dynamic-declaration.ncl" in
let Declared = import "../../environments/onix-home-lan-4vm-dynamic-v1.ncl" in
let Membership =
  Declared.membership
  & {
    reconfiguration_sequence | force = [3, 5, 3],
  }
in
(Declared & { membership | force = Membership }) | DynamicDeclaration.Declaration
