# Negative: an operator pin whose public key is not 32 raw bytes of lowercase hex.
let Operators = import "../operators.ncl" in
(Operators & { production_approval_operator.public_key_hex | force = "f5192f9b" })
