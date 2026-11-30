# Product-owned profile over Nix build facts; signing remains an independent operator effect.
#
# One hermetic derivation, two outputs (`molten-nix-source-binding-v2`):
# - `out` is the runtime binding nodes admit: binaries, policy, profile, gate cohorts and receipts,
#   `binding.json`, and the measured candidate runtime closure. Its own Nix closure is that runtime
#   closure and nothing else, so a guest store never carries the build closure.
# - `attestation` is the build attestation the approval host keeps: the six measured build,
#   compiler and runtime graphs, `build-closure`, `candidate.drv` and `attestation.json`.
#   `binding.json` names it only by `provenance_ref`, the BLAKE3 of its `build-closure` bytes.
# r[impl molten.startup_binding.guest_producer]
{ pkgs, source, buildCandidate, buildGate, rustToolchain, gateCompiler }:
let
  candidate = buildCandidate source;
  gates = buildGate source;
  policy = source + "/dylint.toml";
  profile = source + "/config/startup-source-profile.ncl";
in
pkgs.runCommand "molten-node-source-binding-v2"
  {
    __structuredAttrs = true;
    outputs = [ "out" "attestation" ];
    nativeBuildInputs = [ pkgs.python3 pkgs.b3sum pkgs.nix ];
    # Structured attributes deliver each graph as path-info JSON in `.attrs.json`.
    exportReferencesGraph = {
      candidate-build = candidate.drvPath;
      candidate-compiler = rustToolchain;
      candidate-runtime = candidate;
      gate-build = gates.drvPath;
      gate-compiler = gateCompiler;
      gate-runtime = gates;
    };
    # The runtime output may reference neither its attestation nor any build derivation; the
    # producer also refuses to write a `.drv` hash into it, and `checks.startup-source-binding-
    # runtime-closure` bounds its whole closure.
    outputChecks.out = {
      disallowedReferences = [ "attestation" ];
      disallowedRequisites = [ candidate.drvPath gates.drvPath ];
    };
    # An input-addressed output is required: CA trust must not bypass an actual signature.
    preferLocalBuild = true;
    allowSubstitutes = false;
  }
  ''
    mkdir -p retained
    cp -R ${gates}/primary retained/primary
    cp -R ${gates}/library retained/library
    chmod -R u+w retained
    cd ${source}
    ${candidate}/bin/molten test octet gate \
      --artifacts "$NIX_BUILD_TOP/retained/primary" --profile strict-ci \
      --receipt-out "$NIX_BUILD_TOP/retained/gate-receipt.preserves"
    ${candidate}/bin/molten test octet remediation plan \
      --artifacts "$NIX_BUILD_TOP/retained/primary" \
      --lib-artifacts "$NIX_BUILD_TOP/retained/library" \
      --focused-object-corpus "$NIX_BUILD_TOP/retained/primary/object-corpus-receipt.json" \
      --receipt-out "$NIX_BUILD_TOP/retained/remediation-plan.preserves"
    python3 ${./../scripts/produce-startup-source-binding.py} \
      --attrs "$NIX_ATTRS_JSON_FILE" \
      --candidate ${candidate} --source ${source} --gates "$NIX_BUILD_TOP/retained" \
      --toolchain ${rustToolchain} --derivation ${candidate.drvPath} \
      --policy ${policy} --profile ${profile}
  ''
