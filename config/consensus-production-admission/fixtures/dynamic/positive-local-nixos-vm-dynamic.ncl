# Positive: valid hermetic NixOS-VM dynamic declaration (`live-raft-dynamic-v1`), restricted to
# `*-nixos-vm` capability families only.
let DynamicDeclaration = import "../../dynamic-declaration.ncl" in
let Declared = import "../../environments/onix-local-nixos-vm-dynamic-v1.ncl" in
Declared | DynamicDeclaration.NixosVmDeclaration
