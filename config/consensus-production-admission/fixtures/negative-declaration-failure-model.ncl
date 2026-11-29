# Negative: a declaration whose failure model omits a required class (VM power loss).
let Declaration = import "../declaration.ncl" in
let Declared = import "../environments/onix-home-lan-3vm-v1.ncl" in
(Declared & { failure_model | force = std.record.remove "vm-power-loss" Declared.failure_model })
  | Declaration.Declaration
