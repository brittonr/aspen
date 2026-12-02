# Negative: a declaration that does not place the loss of two or more members' state out of model.
let Declaration = import "../declaration.ncl" in
let Declared = import "../environments/onix-home-lan-3vm-v1.ncl" in
(
  Declared
  & {
    out_of_model | force = std.array.filter (fun item => item != "multi-member-disk-loss") Declared.out_of_model,
  }
)
  | Declaration.Declaration
