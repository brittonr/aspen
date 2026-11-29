# Node and controller authority modules for OnixOS `moltenLiveReliability` (OnixOS 71870f36 key layout).
# OnixOS keeps each secret on its owner: a node holds only its own /run/live-authority/{probe,transport}.key,
# the controller only /run/live-authority/client.key, every VM the campaign issuer operator.key, and every VM
# all public keys in /run/live-authority/public/keys.json. These modules only materialize artifact files:
# `molten reliability live-authority` lowers the shared cohort document from the published public keys,
# admits this host's own secrets against them and writes the unsigned policy and grants that
# `molten reliability provision` (authority::provision) signs inside each authority root. OnixOS supplies
# every unit that consumes them (authority, native molten-node, transport-key, init, serve, client authority).
{
  binding,
  signature,
  cohort,
  productProfile,
  runId,
}:
let
  molten = "${binding}/bin/molten";
  nodeArtifacts = "/run/molten-artifacts/molten-coordination-authority";
  clientArtifacts = "/run/molten-artifacts/molten-client-authority";
  keys = "/run/live-authority";
  oneshot = {
    Type = "oneshot";
    RemainAfterExit = true;
    UMask = "0077";
  };
in
{
  node =
    member:
    { config, ... }:
    {
      # Root: expose the binding signature to the guest store and derive this member's own material:
      # {operator-key,policy,grant,probe-key,transport-key,readiness-admission}.json.
      systemd.services.molten-live-authority-input = {
        description = "Derive disposable Molten coordination authority and import the binding signature";
        requiredBy = [ "molten-coordination-authority.service" ];
        before = [ "molten-coordination-authority.service" ];
        after = [ "nix-daemon.socket" ];
        serviceConfig = oneshot;
        script = ''
          set -euo pipefail
          ${config.nix.package}/bin/nix --extra-experimental-features nix-command \
            store copy-sigs --substituter file://${signature}/cache ${binding}
          install -d -m 0700 ${nodeArtifacts}
          ${molten} reliability live-authority --cohort ${cohort} --keys ${keys} \
            --node ${member.name} --out ${nodeArtifacts}
        '';
      };
      environment.etc."molten-live/endpoint-proof.json".text = builtins.toJSON {
        schema = "molten.coordination-endpoint.v1";
        inherit (member) node_id;
        endpoint = member.endpoint;
        run_id = runId;
        profile = productProfile;
      };
      environment.systemPackages = [ config.nix.package ];
    };

  # One <member>/{operator-key,policy,grant,probe-key}.json per endpoint; each probe-key.json names only
  # that member's published probe public key, so the controller never holds a node's probe secret.
  controller =
    { ... }:
    {
      systemd.services.molten-live-client-input = {
        description = "Derive disposable per-endpoint Molten client authority";
        requiredBy = [ "molten-client-authority.service" ];
        before = [ "molten-client-authority.service" ];
        serviceConfig = oneshot;
        script = ''
          set -euo pipefail
          install -d -m 0700 ${clientArtifacts}
          ${molten} reliability live-authority --cohort ${cohort} --keys ${keys} \
            --controller --out ${clientArtifacts}
        '';
      };
    };
}
