# Negative: dynamic `onix-home-lan-4vm-dynamic-v1` declaration offered directly to static H1 `Declaration`.
let StaticDeclaration = import "../../declaration.ncl" in
let DynamicDeclared = import "../../environments/onix-home-lan-4vm-dynamic-v1.ncl" in
DynamicDeclared | StaticDeclaration.Declaration
