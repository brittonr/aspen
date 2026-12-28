# Positive: valid 4-host dynamic multi-host LAN declaration (`live-raft-dynamic-v1`).
let DynamicDeclaration = import "../../dynamic-declaration.ncl" in
let Declared = import "../../environments/onix-home-lan-4vm-dynamic-v1.ncl" in
Declared | DynamicDeclaration.MultiHostDeclaration
