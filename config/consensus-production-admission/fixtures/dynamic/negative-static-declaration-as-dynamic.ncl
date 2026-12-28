# Negative: static `onix-home-lan-3vm-v1` declaration offered directly to `DynamicDeclaration.Declaration`.
let DynamicDeclaration = import "../../dynamic-declaration.ncl" in
let StaticDeclared = import "../../environments/onix-home-lan-3vm-v1.ncl" in
StaticDeclared | DynamicDeclaration.Declaration
