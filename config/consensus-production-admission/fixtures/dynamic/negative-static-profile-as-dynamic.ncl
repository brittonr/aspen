# Negative: static `live-raft-static-v1` profile offered to the versioned dynamic contract.
let DynamicDeclaration = import "../../dynamic-declaration.ncl" in
let Declared = import "../../environments/onix-home-lan-4vm-dynamic-v1.ncl" in
(
  Declared
  & {
    profile_version | force = "live-raft-static-v1",
    implementation_id | force = "live-raft-static-v1",
  }
) | DynamicDeclaration.Declaration
