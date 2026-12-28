# Negative: dynamic declaration omitting mandatory `single-member-disk-loss` from `failure_model`.
let DynamicDeclaration = import "../../dynamic-declaration.ncl" in
let Declared = import "../../environments/onix-home-lan-4vm-dynamic-v1.ncl" in
(Declared & { failure_model | force = std.record.remove "single-member-disk-loss" Declared.failure_model })
  | DynamicDeclaration.Declaration
