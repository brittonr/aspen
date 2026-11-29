# Disposable source trust for the OnixOS live campaign. Operator decision 4 (2026-11-29, recorded in
# add-live-consensus-reliability-adapter tasks.md § Prerequisites and non-claims): live-campaign keys
# and source trust may be generated inside the build. The build generates an Ed25519 key, signs the
# exact binding output's Nix
# path-info fingerprint, keeps only the public key, the signature (as a file:// narinfo the guest
# imports with `nix store copy-sigs`) and the molten-node-source-trust-v1 selection, and discards the
# secret. Experimental and single-campaign: this is not production or release trust.
{
  pkgs,
  binding,
  verifier,
}:
pkgs.runCommand "molten-live-source-signature"
  {
    nativeBuildInputs = [ (pkgs.python3.withPackages (python: [ python.cryptography ])) ];
    __structuredAttrs = true;
    exportReferencesGraph.closure = [ binding ];
    # A fresh key per realisation; never substituted from a cache.
    allowSubstitutes = false;
    preferLocalBuild = true;
  }
  ''
    python3 ${../../scripts/live-reliability-sign-binding.py} \
      --attrs "$NIX_ATTRS_JSON_FILE" \
      --binding ${binding} \
      --nix ${verifier}/bin/nix \
      --b3sum ${pkgs.b3sum}/bin/b3sum \
      --out "$out"
  ''
