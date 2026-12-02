# Negative: a declaration whose failure model does not describe a single member's disk loss.
let Declaration = import "../declaration.ncl" in
let Declared = import "../environments/onix-home-lan-3vm-v1.ncl" in
(Declared & { failure_model | force = std.record.remove "single-member-disk-loss" Declared.failure_model })
  | Declaration.Declaration
