{
  schema = "molten-nix-source-binding-v2",
  gate_profile = "strict-ci",
  required_runs = ["workspace", "molten-library", "object-corpus", "strict-gate", "remediation-plan"],
  outputs = { runtime = "out", attestation = "attestation" },
  runtime_closure_roles = ["candidate-runtime"],
  attestation_closure_roles = ["candidate-build", "candidate-compiler", "candidate-runtime", "gate-build", "gate-compiler", "gate-runtime"],
  required_binaries = ["molten", "molten-native-extension-fixture", "molten-collaboration-scope", "molten-addressable-counter"],
  authentication = "independently-authorized-nix-output-signature",
  nonclaims = ["compiler correctness", "production readiness", "runtime authority", "node-verified build provenance"],
}
