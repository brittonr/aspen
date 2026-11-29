# Deployment-selected operator configurations for the 2026-11-29 external conformance run.
# Every pin below is the parent-selected published identity (operator decision 2 of 2026-11-29),
# not a value read back from a submitted receipt. Paths other than verifier executables are
# relative to the explicitly selected artifact root (see external-conformance-2026-11-29.md).
let C = import "../../../../config/spacewasm/contracts.ncl" in
let checked = fun value => value | C.OperatorConfiguration in
let pins = {
  # Mantle `main` 9dd3f5fc10bd2777df7b6ff7b5036f35e4a7d490, tag spacewasm-molten-abi-bundle-7121cbbbc2d7.
  mantle = {
    path = "/nix/store/gvb0p21wxwnbl58xcb86scsisk5s1vi6-mantle-spacewasm-reference-bundler-0.1.0/bin/mantle-spacewasm-reference",
    blake3 = "f2a62bc1b753adbe523dd6b710b0f03d2ee11a0e2cc6416a380c62b2a7a908d1",
  },
  # Octet `origin/main` 3ddd21ef671f206537d42ad2289467b530b96255, package `cargo-octet` (wrapped).
  octet = {
    path = "/nix/store/5k0zrzm5h78ynr750miyim0r8sjp9c52-cargo-octet-0.1.1-rc.1/bin/cargo-octet",
    blake3 = "cbb26209c7fd6b2d9647dc36c7ea1006abbdf8a03d9828dbccf32e390c684634",
  },
  # ChaosControl `main` a29eb5e0, archived 2026-11-29-add-spacewasm-full-abi-differential-rail.
  chaos = {
    path = "/nix/store/cipvjrcz5ilp010bf3ij6dkyvaxpl7h1-chaoscontrol-spacewasm-molten-abi-differential-0.1.0/bin/spacewasm-molten-abi-differential",
    blake3 = "dc982af5011467c11baa8fc5dde516eaf15d1883dcfaceb1fc9efb0b86d5198f",
  },
  bundle_identity = "7121cbbbc2d77b0fea6300cfe2583e5bada46e0d1eef87f55516c016b4a63d84",
  cohort_identity = "fb2c9e84459271828ad6840093c80af359508f47b06125f6741b14a31c9cc103",
  # `spacewasm-molten-abi-pilot` identity emitted by the pinned Octet for its generated profiles.json.
  octet_profile_identity = "b3:c0e7dfbd2e5cc4bcfa20d6c763c7793399d62e583ccd4729a82ff3d282e44d78",
  # /nix/store/a6rn3v0vxa8w6nxgd4q1xly47yry4xpl-chaoscontrol-spacewasm-molten-abi-probe/bin/spacewasm-molten-abi-probe
  probe_blake3 = "0f2d5f3081207864750e11a64199bc8d58161e49c057a1979cf54e62ccf611c8",
} in
# The segmented side grants one instruction per segment, and every segment is a status event.
# At 100,000 the out-of-fuel replay status exceeded the 1 MiB publication bound and was refused,
# so the turn budget is 2,048: far above every completing member, and the receipt stays bounded.
let turn_fuel = 2048 in
let profile_with = fun segment pages => (import "../../../../config/spacewasm/profile.ncl") & {
  limits.total_fuel | force = turn_fuel,
  limits.segment_fuel | force = segment,
  limits.memory_pages | force = pages,
} in
let make = fun row member step side segment pages => checked {
  profile = profile_with segment pages,
  trust = pins,
  name = member,
  scenario = step,
  bundle = "bundle",
  octet = "octet/%{member}",
  module = "bundle/fixtures/wasm/%{member}.wasm",
  probe = "bin/spacewasm-molten-abi-probe",
  input = "fixtures/input.preserves",
  chaos_report = "out/%{row}-%{side}-chaos.json",
} in
# Left is segmented at one instruction per grant; right runs the whole turn as one grant.
let pair = fun row member scenario => {
  left = make row member scenario "left" 1 256,
  right = make row member scenario "right" turn_fuel 256,
} in
{
  replay = {
    roundtrip = pair "roundtrip" "molten-abi-roundtrip" "Standard",
    trap = pair "trap" "molten-abi-trap" "Standard",
    out_of_fuel = pair "out-of-fuel" "molten-abi-out-of-fuel" "Standard",
    stale = pair "stale" "molten-abi-roundtrip" "StaleGeneration",
    cancel = pair "cancel" "molten-abi-out-of-fuel" { Cancel = { after_segments = 0, reason = "fixture-cancel" } },
    uncertain = pair "uncertain" "molten-abi-hostcall" { HostUncertain = { reason = "fixture-after-commit" } },
    invalid_output = pair "invalid-output" "molten-abi-invalid-output" "Standard",
  },
  # The memory-limit member declares two fixed pages; the explicit one-page profile denies it at admission.
  memory_limit = make "memory-limit" "molten-abi-memory-limit" "Standard" "single" turn_fuel 1,
}
