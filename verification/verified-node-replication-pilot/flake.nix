{
  description = "Frozen verified-node-replication pilot replay (opt-in research, isolated from the Aspen root flake)";

  # This flake exists only to keep the pilot's historical verifier cohort out of the root `flake.lock`, which
  # carries one reviewed Octet revision. The replay needs its original Octet Verus profile and package, so it
  # pins that cohort here with its own lock. Neither pin is a fallback for the other.
  inputs = {
    # Same nixpkgs revision as the root flake, so the probe tools match the root package set.
    nixpkgs.url = "github:NixOS/nixpkgs/f9d8b65950353691ab56561e7c73d2e1063d810b";
    octet.url = "github:OnixResearch/octet?rev=fc38f59330b626961d166febfdf1a5aa6575460f";
  };

  outputs =
    { nixpkgs, octet, ... }:
    let
      system = "x86_64-linux";
      pkgs = nixpkgs.legacyPackages.${system};
      repositoryRoot = ../..;
      pilot = import ../../nix/verified-node-replication-pilot.nix {
        inherit pkgs;
        octetPackages = octet.packages.${system};
        octetRevision = "fc38f59330b626961d166febfdf1a5aa6575460f";
        profileDir = ./.;
        workspaceSource = pkgs.lib.cleanSourceWith {
          src = repositoryRoot;
          filter =
            path: type:
            let
              base = baseNameOf path;
            in
            !(base == ".direnv" || base == ".git") && path != "${toString repositoryRoot}/target";
        };
        savedEvidenceDir = ../../.cairn/archive/2026-07-11-consume-octet-verus-toolchain/evidence;
      };
    in
    {
      packages.${system} = {
        verified-node-replication-pilot = pilot.check;
        default = pilot.check;
      };
    };
}
