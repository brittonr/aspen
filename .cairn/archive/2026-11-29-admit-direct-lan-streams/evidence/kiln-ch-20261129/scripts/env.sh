BRIDGE_OUT=/nix/store/c233j5dhbfssdb8lpdv5zk6r7wa3zk9b-kiln-migration-bridge-0.1.0
BRIDGE=$BRIDGE_OUT/bin/kiln-migration-bridge
GUEST=/nix/store/pjs9qkhq8vagpfwhb4l0ybrjpms3gi9s-kiln-lattice-worker-guest
CH=/nix/store/pn7pp97wzvnp2awss31j5gna11a89n8q-cloud-hypervisor-54.0/bin/cloud-hypervisor
CHR=/nix/store/pn7pp97wzvnp2awss31j5gna11a89n8q-cloud-hypervisor-54.0/bin/ch-remote
CPUID=/nix/store/572a3pi7jg44dxhi0zgmk18x51is8sqj-cpuid-20260503/bin/cpuid
PORT=47923
KILN_REV="e03ae5e0d+bridge-repin(diff-b3=42b7bdaef56308a30e1449e22f02a8b1dd4e077095ccb038b2b7cddab1537795)"
MOLTEN=7d1cbbb9f08895742bd7b82598a4148010e99913
export KILN_MICROVM_REQUIRED=1
