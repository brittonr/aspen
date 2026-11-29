# The operator identity whose signature a production approval must carry. The shell compiles this
# file in (`fabric_consistency::raft::source::signer`) and accepts an approval only inside a
# `molten.consensus.signed-operator-approval.v1` envelope whose raw ed25519 signature over the
# approval's canonical packed Preserves bytes verifies against `public_key_hex` below.
#
# The key is onix-core's `aspen-production-approval-operator-key` clan secret, encrypted to the
# operator (brittonr) only and never deployed; its public half is onix-core
# `modules/molten-cohort/keys/aspen-production-approval-operator.public-key-hex`, written by
# `generate-operator-keys.sh` on 2026-11-29. This one line is the pin; keep it on a single
# line, which the policy check and the shell both read. Rotating the key means a new pin here.
let Prelude = import "../../docs/nickel-contract-prelude.ncl" in
let Exact = fun expected => Prelude.contract (Prelude.is_exact_string expected) in
let PublicKeyHex = Prelude.contract (fun value => std.is_string value && std.string.is_match "^[0-9a-f]{64}$" value) in
{
  schema = "molten.consensus.production-approval-operators.v1",
  production_approval_operator = {
    operator_id = "aspen-production-approval-operator",
    algorithm = "ed25519",
    public_key_hex = "13c157a173cc82a92b6d21f66ea51485d198768a0fdd8a02cf4faba55b2a938f",
  },
}
  | {
    schema | Exact "molten.consensus.production-approval-operators.v1",
    production_approval_operator
      | {
        operator_id | Prelude.contracts.StableId,
        algorithm | Exact "ed25519",
        public_key_hex | PublicKeyHex,
      },
  }
