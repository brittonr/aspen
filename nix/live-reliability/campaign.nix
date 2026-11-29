# legacyPackages.x86_64-linux.moltenLiveReliability: the OnixOS disposable live campaign
# (`lib.x86_64-linux.moltenLiveReliability` from a caller-supplied OnixOS source) over Aspen's signed
# guest runtime binding. Three Molten VMs plus a controller on one KVM host; every key is generated
# inside the run and each secret stays on its owner. OnixOS is private, so it is never an Aspen flake
# input: scripts/live-reliability-campaign.sh pins the revision and NAR hash, fetches the source and
# calls this. Evidence is single-host, disposable and experimental: it is not production trust,
# production admission, release eligibility or a multi-host claim.
{
  pkgs,
  lib ? pkgs.lib,
  # { source, revision, narHash }: an OnixOS source tree already in the store, its commit and NAR hash.
  onixos,
  binding,
  revision,
  # NAR hash of the evaluated Aspen tree, recorded beside its revision.
  narHash,
  nickel,
  source,
}:
let
  system = "x86_64-linux";
  sourcePath = builtins.unsafeDiscardStringContext (toString onixos.source);
  # Locked by NAR hash: a different tree fails evaluation. OnixOS resolves its own inputs from its own
  # flake.lock, so its transitive pins never enter Aspen's lock or governance pin set.
  onixosFlake = builtins.getFlake "path:${sourcePath}?narHash=${onixos.narHash}";
  checker = onixosFlake.packages.${system}.semantic-history-contract;
  runId = "molten-live-reliability";
  names = [
    "node-a"
    "node-b"
    "node-c"
  ];
  address = index: "192.168.1.${toString (index + 1)}";
  members = lib.imap0 (index: name: {
    inherit name;
    node_id = "node:${name}";
    endpoint = "${address index}:7500";
    peer_addr = "${address index}:7400";
    client_bind_addr = "${address index}:7600";
  }) names;
  endpoints = map (member: member.endpoint) members;

  signature = import ./signature.nix {
    inherit pkgs binding;
    verifier = pkgs.nix;
  };
  read = path: lib.removeSuffix "\n" (builtins.readFile path);
  sourceBindingRef = read "${signature}/binding-ref";

  # Measured product identities: the binding's executable implements the generator and adapter, the
  # pinned checker implements the register model, and the outcome semantics are a fixed document.
  identities =
    pkgs.runCommand "molten-live-identities.json"
      {
        nativeBuildInputs = [
          pkgs.jq
          pkgs.b3sum
        ];
      }
      ''
        executable=$(jq -er .executable_ref ${binding}/binding.json)
        model="blake3:$(b3sum --no-names ${checker}/bin/semantic-history-contract)"
        outcome="blake3:$(printf '%s' 'onixos.live-client.v1 ok-fail-info-pending' | b3sum --no-names)"
        jq -n --arg executable "$executable" --arg model "$model" --arg outcome "$outcome" \
          '{generator_ref: $executable, adapter_ref: $executable, model_ref: $model, outcome_ref: $outcome}' > "$out"
      '';
  selection =
    pkgs.runCommand "molten-live-campaign-selection.json"
      {
        nativeBuildInputs = [ nickel ];
        inputs = builtins.toJSON { inherit endpoints; };
        passAsFile = [ "inputs" ];
      }
      ''
        cp "$inputsPath" inputs.json
        cat > main.ncl <<EOF
        (import "${source}/config/live-reliability/campaign.ncl")
          ((import "$PWD/inputs.json") & { identities = import "${identities}" })
        EOF
        nickel export --format json main.ncl > "$out"
      '';
  selected = builtins.fromJSON (builtins.readFile selection);
  productProfile = selected.register;
  productProfileFile = pkgs.writeText "molten-live-product-profile.json" (builtins.toJSON productProfile);
  # Molten's own admission computes the canonical profile reference the importer requires.
  productRefs = pkgs.runCommand "molten-live-product-refs.json" { } ''
    ${binding}/bin/molten reliability generate --profile ${productProfileFile} --plan plan.json --metadata "$out"
  '';
  profileRef = (builtins.fromJSON (builtins.readFile productRefs)).profile_ref;

  cohort = pkgs.writeText "molten-live-cohort.json" (
    builtins.toJSON {
      schema = "molten.live-cohort.v1";
      run_id = runId;
      extension_id = "registry-extension";
      source_binding_ref = sourceBindingRef;
      workload = productProfile;
      tick_ms = 100;
      grant_lifetime_ms = 14400000;
      inherit members;
    }
  );
  coordinationSettings = lib.listToAttrs (
    map (
      member:
      lib.nameValuePair member.name {
        group_id = productProfile.group;
        peers = map (peer: {
          inherit (peer) node_id;
          address = peer.peer_addr;
        }) (lib.filter (peer: peer.name != member.name) members);
        inherit (member) client_bind_addr;
        public_endpoint = member.endpoint;
      }
    ) members
  );
  coordinationFile = pkgs.writeText "molten-live-coordination.json" (builtins.toJSON coordinationSettings);
  authority = import ./authority.nix {
    inherit
      binding
      signature
      cohort
      productProfile
      runId
      ;
  };
  profile = import ./profile.nix {
    inherit
      lib
      names
      runId
      checker
      profileRef
      ;
    register = productProfile;
    partitionMs = selected.fault.fault.duration_ms;
  };
  readinessCommand = import ./readiness.nix {
    inherit pkgs lib binding;
    inherit sourceBindingRef;
  };
  campaign = onixosFlake.lib.${system}.moltenLiveReliability {
    moltenPackage = binding;
    moltenRevision = revision;
    inherit profile productProfile coordinationSettings;
    nodes = map (member: {
      inherit (member) name;
      address = lib.head (lib.splitString ":" member.endpoint);
    }) members;
    nodeAuthorityModules = lib.listToAttrs (map (member: lib.nameValuePair member.name (authority.node member)) members);
    sourceTrustFiles = lib.genAttrs names (_: "${signature}/source-gate-trust.json");
    controllerAuthorityModule = authority.controller;
    # OnixOS's default isolated key slots: per-node probe.key and transport.key only on their node,
    # client.key only on the controller, operator.key everywhere, all public keys everywhere.
    readinessCommand = "${readinessCommand}";
    # Keep every classification: an invalid or blocked run is retained as evidence, never masked
    # by a failed build. The campaign script reports the classification.
    requireValid = false;
  };
  # Operator-selected import inputs no retained campaign file can establish.
  importInputs =
    pkgs.runCommand "molten-live-import-inputs"
      {
        nativeBuildInputs = [
          pkgs.jq
          pkgs.b3sum
        ];
        fault = builtins.toJSON selected.fault;
        passAsFile = [ "fault" ];
      }
      ''
        mkdir -p "$out"
        b3() { printf 'blake3:%s' "$(b3sum --no-names "$1")"; }
        cp "$faultPath" "$out/fault.json"
        checker=${checker}/bin/semantic-history-contract
        jq -n --arg executable "$checker" --arg digest "$(b3 "$checker")" \
          '{executable: $executable, executable_blake3: $digest, checker_ref: $digest,
            timeout_ms: 20000, max_bytes: 1048576}' > "$out/checker.json"
        jq -n --arg build ${sourceBindingRef} --arg deployment "$(b3 ${cohort})" \
          --arg service "$(b3 ${onixosFlake.outPath}/modules/molten-node.ncl)" \
          --arg profile "$(b3 ${coordinationFile})" --arg artifact "$(b3 ${binding}/bin/molten)" \
          '{"molten-build": $build, deployment: $deployment, "onixos-native-service": $service,
            "service-profile": $profile, artifact: $artifact}' > "$out/identities.json"
      '';
in
pkgs.runCommand "molten-live-reliability-evidence"
  {
    nativeBuildInputs = [ pkgs.jq ];
    passthru = {
      inherit
        campaign
        selection
        signature
        cohort
        identities
        importInputs
        ;
    };
  }
  ''
    mkdir -p "$out"
    cp -r ${campaign}/live-reliability "$out/live-reliability"
    cp -r ${importInputs} "$out/import-inputs"
    jq -n --arg revision ${lib.escapeShellArg onixos.revision} --arg narHash ${lib.escapeShellArg onixos.narHash} \
      --arg molten ${lib.escapeShellArg revision} --arg moltenNarHash ${lib.escapeShellArg narHash} \
      --arg profile ${profileRef} \
      '{schema: "molten.live-reliability-campaign-inputs.v1",
        onixos: {repository: "onixcomputer/OnixOS", revision: $revision, nar_hash: $narHash},
        molten_revision: $molten, molten_nar_hash: $moltenNarHash, product_profile_ref: $profile,
        non_claims: ["single-host", "disposable-vms", "disposable-keys-and-source-trust",
          "no-wan-or-multi-host-proof", "no-production-admission"]}' \
      > "$out/campaign-inputs.json"
    cat > "$out/tools.json" <<EOF
    {"molten": "${binding}/bin/molten", "checker": "${checker}/bin/semantic-history-contract",
     "b3sum": "${pkgs.b3sum}/bin/b3sum", "python": "${pkgs.python3}/bin/python3",
     "verify": "${onixosFlake.outPath}/tools/live-reliability/verify.py"}
    EOF
  ''
