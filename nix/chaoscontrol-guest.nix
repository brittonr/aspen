# Runtime-only ChaosControl guest closure for the single-vCPU three-guest Raft profile
# (`chaoscontrol-three-guest-raft-v1`).
#
# `node` is the release-profile `molten` library test executable with the
# `chaoscontrol-conformance` feature; its libtest entry
# `fabric_consistency::raft::live_process::guest::chaoscontrol_guest_node` is the guest node.
# Source, vendored crate and toolchain paths are remapped so the executable keeps only its
# runtime libraries. `package` measures the executable, its runtime closure and a newc image of
# that closure with BLAKE3, then signs the manifest with an ed25519 key generated inside this
# build and discarded: disposable experimental trust, never operator or production trust.
# ChaosControl supplies the kernel (`net-vmlinux` at its own revision).
# r[impl molten.chaoscontrol_client.guest_boundary]
{
  pkgs,
  rustToolchain,
  source,
  vendor,
  sourceRevision,
}:
let
  node =
    pkgs.runCommand "molten-chaoscontrol-guest-node"
      {
        nativeBuildInputs = [
          rustToolchain
          pkgs.pkg-config
          pkgs.clang
          pkgs.perl
          pkgs.python3
          pkgs.removeReferencesTo
        ];
        CARGO_INCREMENTAL = "0";
        CARGO_NET_OFFLINE = "true";
        CARGO_PROFILE_RELEASE_DEBUG = "0";
        CARGO_PROFILE_RELEASE_STRIP = "debuginfo";
        disallowedReferences = [
          source
          vendor
          rustToolchain
        ];
      }
      ''
        set -euo pipefail
        export HOME="$TMPDIR/home"
        mkdir -p "$HOME" "$out/bin"
        cp -r ${source} source
        chmod -R u+w source
        cd source
        export CARGO_HOME="$PWD/.cargo-home"
        mkdir -p "$CARGO_HOME"
        cp ${vendor}/config.toml "$CARGO_HOME/config.toml"
        export CARGO_TARGET_DIR="$NIX_BUILD_TOP/target"
        export RUSTFLAGS="--remap-path-prefix=$PWD=/molten --remap-path-prefix=$CARGO_HOME=/cargo --remap-path-prefix=/nix/store=/store"
        cargo test --locked --offline --release -p molten --lib --features chaoscontrol-conformance --no-run \
          --message-format=json > "$TMPDIR/artifacts.json"
        executable=$(python3 - "$TMPDIR/artifacts.json" <<'PY'
        import json, sys
        found = []
        for line in open(sys.argv[1]):
            message = json.loads(line) if line.startswith("{") else {}
            target = message.get("target", {})
            if message.get("reason") == "compiler-artifact" and message.get("profile", {}).get("test") \
                    and target.get("name") == "molten" and target.get("kind") == ["lib"] and message.get("executable"):
                found.append(message["executable"])
        if len(found) != 1:
            raise SystemExit(f"expected one molten library test executable, found {found}")
        print(found[0])
        PY
        )
        cp "$executable" "$out/bin/molten-guest-node"
        chmod 0555 "$out/bin/molten-guest-node"
        remove-references-to -t ${source} -t ${vendor} -t ${rustToolchain} "$out/bin/molten-guest-node"
      '';
  closure = pkgs.closureInfo { rootPaths = [ node ]; };
  package =
    pkgs.runCommand "molten-chaoscontrol-guest"
      {
        nativeBuildInputs = [
          pkgs.python3
          pkgs.nix
          pkgs.b3sum
          pkgs.openssl
        ];
        passthru = { inherit node closure; };
      }
      ''
        set -euo pipefail
        python3 ${../scripts/produce-chaoscontrol-guest.py} \
          --node ${node}/bin/molten-guest-node \
          --store-paths ${closure}/store-paths \
          --source ${source} \
          --source-revision ${pkgs.lib.escapeShellArg sourceRevision} \
          --out "$out"
      '';
  entry = "fabric_consistency::raft::live_process::guest::chaoscontrol_guest_node";
  # Remeasure the package offline: disposable signature (and a tampered-manifest denial), every
  # BLAKE3 artifact ref, the image member list, and the executable running from its own runtime
  # closure with a rejected launch (status 2) and an unselected no-op run (status 0).
  check =
    pkgs.runCommand "molten-chaoscontrol-guest-closure-check"
      {
        nativeBuildInputs = [
          pkgs.python3
          pkgs.b3sum
          pkgs.openssl
          pkgs.cpio
        ];
      }
      ''
        set -euo pipefail
        guest=${package}
        python3 - "$guest" <<'PY'
        import json, subprocess, sys
        guest = sys.argv[1]
        manifest = json.load(open(f"{guest}/manifest.json"))
        open("public.der", "wb").write(bytes.fromhex("302a300506032b6570032100" + open(f"{guest}/signing-key.pub").read().strip()))
        open("signature.bin", "wb").write(bytes.fromhex(open(f"{guest}/manifest.sig").read().strip()))
        open("tampered.json", "w").write(open(f"{guest}/manifest.json").read().replace('"vcpus_per_guest":1', '"vcpus_per_guest":2'))
        for name in ["binary", "image", "closure"]:
            artifact = manifest[name]
            digest = subprocess.run(["b3sum", "--no-names", f"{guest}/{artifact['path']}"], check=True,
                                    capture_output=True, text=True).stdout.strip()
            assert artifact["blake3"] == "blake3:" + digest, name
        closure = json.load(open(f"{guest}/closure/store-paths.json"))
        assert len(closure["paths"]) == manifest["closure_paths"]
        assert manifest["vcpus_per_guest"] == 1 and "production-trust" in manifest["non_claims"]
        print(f"runtime closure {manifest['closure_paths']} paths, {sum(p['nar_bytes'] for p in closure['paths'])} NAR bytes")
        PY
        openssl pkey -pubin -inform DER -in public.der -out public.pem
        openssl pkeyutl -verify -pubin -inkey public.pem -rawin -in "$guest/manifest.json" -sigfile signature.bin
        if openssl pkeyutl -verify -pubin -inkey public.pem -rawin -in tampered.json -sigfile signature.bin; then
          echo "tampered guest manifest verified" >&2
          exit 1
        fi
        cpio -it < "$guest/image/molten-guest.cpio" > members.txt
        grep -qx 'molten/bin/molten-guest-node' members.txt
        grep -qx 'molten/closure.json' members.txt
        "$guest/bin/molten-guest-node" --list --exact ${entry} > tests.txt
        grep -qx '${entry}: test' tests.txt
        "$guest/bin/molten-guest-node" --exact ${entry} --nocapture --test-threads=1
        set +e
        MOLTEN_GUEST_INPUT=/absent/cohort.json MOLTEN_GUEST_ID=0 MOLTEN_GUEST_MODE=fresh \
          MOLTEN_GUEST_DATA=/absent/data MOLTEN_GUEST_FIRST_SEQUENCE=1 \
          "$guest/bin/molten-guest-node" --exact ${entry} --nocapture --test-threads=1
        status=$?
        set -e
        if [ "$status" -ne 2 ]; then
          echo "rejected guest launch exited $status, expected 2" >&2
          exit 1
        fi
        touch "$out"
      '';
in
{
  inherit package check;
}
