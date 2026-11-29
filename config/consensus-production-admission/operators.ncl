# The operator identity whose signature a production approval must carry. The shell compiles this
# file in (`fabric_consistency::raft::source::signer`) and accepts an approval only inside a
# `molten.consensus.signed-operator-approval.v1` envelope whose raw ed25519 signature over the
# approval's canonical packed Preserves bytes verifies against `public_key_hex` below.
#
# PLACEHOLDER: the key below was generated for this commit and its secret was discarded, so no
# approval can verify against it. Before code freeze R the parent replaces `public_key_hex` with
# the public key of onix-core's `aspen-production-approval-operator` clan var. That one line is the
# pin; keep it on a single line, which the policy check and the shell both read.
let Prelude = import "../../docs/nickel-contract-prelude.ncl" in
let Exact = fun expected => Prelude.contract (Prelude.is_exact_string expected) in
let PublicKeyHex = Prelude.contract (fun value => std.is_string value && std.string.is_match "^[0-9a-f]{64}$" value) in
{
  schema = "molten.consensus.production-approval-operators.v1",
  production_approval_operator = {
    operator_id = "aspen-production-approval-operator",
    algorithm = "ed25519",
    public_key_hex = "f5192f9b9571c62b35d23c80940b44dc750737165068d62b7c3aedad6490a6c5",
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
