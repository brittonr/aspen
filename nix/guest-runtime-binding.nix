{ pkgs, fullBinding }:

# Runtime-only guest profile of the signed source binding for VM nodes. The full binding retains
# store references to its entire measured build closure (about 85 GB) because full admission
# NAR-hashes every build path at startup; a VM only needs the node binary, its runtime cohort and
# the gate cohort. Admission of this profile measures exactly that cohort and is not full build
# provenance (r[molten.startup_binding.guest_profile], r[molten.startup_binding.guest_admission]).
pkgs.runCommand "molten-guest-runtime-binding-v1"
  {
    nativeBuildInputs = [ pkgs.python3 pkgs.b3sum pkgs.nix ];
    # Input-addressed so the operator signature, not content addressing, authenticates it.
    preferLocalBuild = true;
    allowSubstitutes = false;
  }
  ''
    python3 ${../scripts/produce-guest-runtime-binding.py} --full ${fullBinding} \
      --full-producer ${../scripts/produce-startup-source-binding.py}
  ''
