# Closure bound for the runtime binding (`out` of `molten-nix-source-binding-v2`).
#
# A node store must hold the runtime output and its closure, never the build closure. The check
# reads the output's actual Nix closure and requires: no `.drv`, no reference to the attestation,
# exactly the measured `runtime-closure` listing plus the output itself, and a total NAR size and
# path count under the declared bounds.
# r[impl molten.startup_binding.runtime_closure]
{ pkgs, startupSourceBinding }:
let
  # Declared bounds. The measured v2 runtime closure is recorded in the change's tasks.md.
  maxClosureBytes = 2147483648;
  maxClosurePaths = 64;
  # Compared by name only, so the check never depends on (or realizes) the attestation's closure.
  attestation = builtins.unsafeDiscardStringContext "${startupSourceBinding.attestation}";
in
pkgs.runCommand "molten-startup-source-binding-runtime-closure"
  {
    __structuredAttrs = true;
    exportReferencesGraph.closure = [ startupSourceBinding ];
    nativeBuildInputs = [ pkgs.python3 ];
  }
  ''
    python3 - "$NIX_ATTRS_JSON_FILE" ${startupSourceBinding} ${attestation} \
      ${toString maxClosureBytes} ${toString maxClosurePaths} > report.txt <<'PY'
    import json
    import sys

    attrs, output, attestation, max_bytes, max_paths = sys.argv[1:]
    closure = {info["path"]: info for info in json.load(open(attrs))["closure"]}
    listing = {entry["path"] for entry in json.load(open(f"{output}/runtime-closure"))["paths"]}
    derivations = sorted(path for path in closure if path.endswith(".drv"))
    total = sum(info["narSize"] for info in closure.values())
    if derivations:
        raise SystemExit(f"runtime closure contains derivations: {derivations[:8]}")
    if attestation in closure:
        raise SystemExit("runtime closure contains the build attestation")
    if set(closure) - {output} != listing:
        raise SystemExit(f"runtime closure differs from its listing: {sorted(set(closure) ^ (listing | {output}))[:8]}")
    if total > int(max_bytes) or len(closure) > int(max_paths):
        raise SystemExit(f"runtime closure {total} bytes / {len(closure)} paths exceeds {max_bytes} / {max_paths}")
    print(f"runtime closure: {len(closure)} paths, {total} NAR bytes, 0 derivations")
    print(f"output NAR bytes: {closure[output]['narSize']}")
    PY
    cat report.txt
    install -Dm0444 report.txt "$out/report.txt"
  ''
