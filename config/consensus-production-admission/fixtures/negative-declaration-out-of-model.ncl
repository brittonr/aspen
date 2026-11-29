# Negative: a declaration that drops a required out-of-model item (Wi-Fi).
let Declaration = import "../declaration.ncl" in
let Declared = import "../environments/onix-home-lan-3vm-v1.ncl" in
(Declared & { out_of_model | force = std.array.filter (fun item => item != "wifi") Declared.out_of_model })
  | Declaration.Declaration
