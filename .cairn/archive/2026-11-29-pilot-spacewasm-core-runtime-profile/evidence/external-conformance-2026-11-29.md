# External conformance, 2026-11-29

This run closes task 12 against the published external cohort. Operator decision 2 of 2026-11-29 made the pushed Mantle `main` commit, its annotated tag and the recorded bundle identity the release-authority publication. Under the same decision the parent chose the Octet and ChaosControl verifier pins at their pushed mains. Every pin below was chosen from those publications, not read back from a submitted receipt. [`operator-configurations.ncl`](operator-configurations.ncl) records them, checked by `OperatorConfiguration`.

Builds and runs used leviathan: Rust ran through `aremote` and Nix through `anix` or plain `nix`. The artifact root was an explicitly selected directory, `<home>/aspen-swarm/spacewasm-close/root`. It held a byte-identical copy of the published bundle (`diff -r` against the store path was empty), the probe, the canonical input `#t` (`81`, BLAKE3 `51d26a6b9bfaec0d66accd6f887d2dd4933b4f0a8f5a2bbba55ea4d60949be22`), one Octet directory per member, and the exported configurations. Every store path below is GC-rooted under `<home>/aspen-swarm/gcroots/`.

## Pins

| Source | Revision and identity | Executable | BLAKE3 |
| --- | --- | --- | --- |
| Mantle | `main` `9dd3f5fc10bd2777df7b6ff7b5036f35e4a7d490`, tag `spacewasm-molten-abi-bundle-7121cbbbc2d7`, change `materialize-molten-spacewasm-abi` | `/nix/store/gvb0p21wxwnbl58xcb86scsisk5s1vi6-mantle-spacewasm-reference-bundler-0.1.0/bin/mantle-spacewasm-reference` | `f2a62bc1b753adbe523dd6b710b0f03d2ee11a0e2cc6416a380c62b2a7a908d1` |
| Octet | `origin/main` `3ddd21ef671f206537d42ad2289467b530b96255` (`github:OnixResearch/octet/3ddd21ef…#cargo-octet`, source `/nix/store/hzhm2clansdqjqal347xmy6lwawmja0m-source`) | `/nix/store/5k0zrzm5h78ynr750miyim0r8sjp9c52-cargo-octet-0.1.1-rc.1/bin/cargo-octet` | `cbb26209c7fd6b2d9647dc36c7ea1006abbdf8a03d9828dbccf32e390c684634` |
| ChaosControl | `main` `a29eb5e0`, archived `2026-11-29-add-spacewasm-full-abi-differential-rail` | `/nix/store/cipvjrcz5ilp010bf3ij6dkyvaxpl7h1-chaoscontrol-spacewasm-molten-abi-differential-0.1.0/bin/spacewasm-molten-abi-differential` | `dc982af5011467c11baa8fc5dde516eaf15d1883dcfaceb1fc9efb0b86d5198f` |
| ChaosControl probe | same | `/nix/store/a6rn3v0vxa8w6nxgd4q1xly47yry4xpl-chaoscontrol-spacewasm-molten-abi-probe/bin/spacewasm-molten-abi-probe` | `0f2d5f3081207864750e11a64199bc8d58161e49c057a1979cf54e62ccf611c8` |

- Bundle `/nix/store/938i1dqs5b54s7fm485wzgadspps66fn-mantle-spacewasm-reference-bundle-e24cf09355a90497148eb5029fdb8e3400bd63e3`: `bundle_identity` `7121cbbbc2d77b0fea6300cfe2583e5bada46e0d1eef87f55516c016b4a63d84`, `cohort_identity` `fb2c9e84459271828ad6840093c80af359508f47b06125f6741b14a31c9cc103`, manifest BLAKE3 `d87c401c59be3c386110972e7725f75ffef308a821ceaddbbfba807a2163ec2f`. The pinned verifier reported it `valid` with that bundle identity.
- Octet `spacewasm-molten-abi-pilot` profile identity at `3ddd21ef`: `b3:c0e7dfbd2e5cc4bcfa20d6c763c7793399d62e583ccd4729a82ff3d282e44d78`, from `standards/wasm-artifact/generated/profiles.json` (BLAKE3 `ff1dd3c59d234eed704206a4d2705bfbcfd6fe2fcc70193a6c285d9ff2d86ec3`). This differs from the `b3:2fd08aba…7956` that the archived `add-spacewasm-pilot-abi-admission` measured on 2026-10-29. The profile changed on Octet `main` after that measurement, and the trust pin follows the selected revision.
- Runtime cohort `b3:7c537eef…74a2` and NASA revision `e24cf093…63e3` matched in every receipt.

## Octet static receipts

For each member, the pinned tool ran under `env -i` as `cargo-octet evidence collect --rail wasm-artifact --input <member> --config <profiles.json> --profile spacewasm-molten-abi-pilot --artifact-dir octet/<member> --output-format json`, followed by `cargo-octet artifact verify --artifact-dir octet/<member>`. All eight collected `status: passed` with zero findings, and all eight verified `valid`. `wasm-artifact.bin` equals the member bytes.

| Member | Module BLAKE3 (Mantle `digest_blake3`) | `evidence-rail-receipt.json` BLAKE3 |
| --- | --- | --- |
| `molten-abi-roundtrip` | `2911373bdae40e87c9c2eb90ce968bd471e95e116e508e2682e492c8b4ed680d` | `f0561306072a09c72f44d522dc4c81a77d6980d48423021d58f81e91ac1c931e` |
| `molten-abi-hostcall` | `e10f40637925643fa645822f16dcbc1e0e5f97e07eaf24f3ea6da2a1a4261db4` | `43a5bb79b1133d08461a26fdc40145782cb9f1183aa31ab2dac5de67435ed26b` |
| `molten-abi-invalid-pointer` | `a8c45ff77179f028745bf524e27bcf7c58af22740dda46e40255c632b6590334` | `cd00f7946cfd8585ff9054a1097ea34a2dbbf2d3730a49121cd1c3823e45ddf6` |
| `molten-abi-invalid-output` | `306cc0cbfbcd3759dcc61dafd1f522d9b0fa957a6968817b0a7b4e06aec85eb3` | `bb750abdaa165fbabb0e14839beac8b60ed358bec9a4c08cad18bb5b14116371` |
| `molten-abi-memory-limit` | `c101775078108f8ff48a770b2a6614e796f03ceece1792d29a3c024c44ffe028` | `b003766c1ebd27afaf83e40be6ebefb35a351f65864fbb7fc217cc3e7cef3bac` |
| `molten-abi-stack-limit` | `06e50758e0d66020a42d8a26bab062cecfd32c8e17f9dfbbf169ec91abfc0cc0` | `7b835d0f8d70c17ea87f8e9b828af875766fdfc291f4a92f7d703c392bee6e7f` |
| `molten-abi-trap` | `c3bf2a4876a516d275898f0383b2a55068e9f4c946e766f82894f46b7a416d45` | `4e950a94d90f23839de59a1db0ea652cf3a1b9284b104ff4f486ecb834295123` |
| `molten-abi-out-of-fuel` | `f5f1bb2b053b628f01b948fc033ec9b353f2b8c86b500ca994487bf1d4dda8fc` | `163c22e8439ed564df97e32ad7166ce70ee9ffa92eabd93579c3caba5fbb0c71` |

## Mismatches found and repaired

The first configured run denied with `external verifier denied: exit status: 1` before any execution. Three consumer defects surfaced, and none was a pin mismatch. Each repair keeps the same exact expected values.

1. **Octet receipt field names.** `verify_octet` read `/schema` and `/rail`. Octet's `octet-evidence-rail-receipt/v1` writes `schema_version` and `rail_id` (`cargo-octet/src/evidence_rails.rs` at `3ddd21ef`, the `EvidenceRailReceipt` fields `schema_version` and `rail_id`, which have used these names since July 2026). The verifier now requires `/schema_version` = `octet-evidence-rail-receipt/v1` and `/rail_id` = `wasm-artifact`. `octet_receipt_binds_the_collector_v1_field_names` accepts the collector's shape and rejects a receipt that carries only the old `/schema` and `/rail` names, or another rail.
2. **Mantle directory handoff.** `mantle-spacewasm-reference verify /proc/<pid>/fd/N` exited 1 with `bundle root is not a real directory`. `require_real_directory` in Mantle `crates/crunch-spacewasm/src/lib.rs` at `9dd3f5fc1` uses `symlink_metadata` and refuses a symlinked root, and a procfs descriptor entry is a magic link. Directory capabilities are now handed off as `/proc/<pid>/fd/N/`. The trailing slash resolves the link to the already-open directory, and the same pinned verifier then reported the bundle valid. Files keep the bare descriptor path. `directory_handoff_is_the_open_directory_not_a_symlink` covers the handoff, and `directory_handoff_ignores_a_directory_substituted_at_the_source_path` shows that a directory renamed into the source path after opening is not what the verifier reads.
3. **Fuel yield at the turn bound.** The out-of-fuel row then failed `validate_schedule` (`actual executed segmentation or deterministic no-execution boundary not observed`). The engine yielded `out-of-fuel` even when the exhausted grant was the turn's whole remaining `total_fuel`, so the uninterrupted side always showed a fuel yield, followed by a resume that could only fail. The engine now ends that turn with `total-instruction-bound`, and `validate_schedule` is unchanged (declared behaviour change, see design decision 6). `exhausting_the_turn_budget_terminates_without_a_resumable_fuel_yield` covers it: a whole-turn grant has no fuel yield, a segmented turn yields, and both end with `TotalFuel` at exactly the 100-instruction bound. Before the change the whole-turn case yielded. No fixture or golden receipt pinned the old whole-turn yield. The spacewasm status receipts have no checked-in goldens, and the only consumers of the yield (`validate_schedule` and the smoke) required its absence.

A configuration-side bound also showed. With `total_fuel` 100,000 the segmented out-of-fuel replay produced one status event per instruction. Its canonical status exceeded the 1 MiB publication bound and was refused (`fixture status byte bound`); nothing was written. The operator turn budget is therefore 2,048, the same for both sides. It stays far above every completing member's work, and the bound itself is unchanged.

## Configured replay smoke

Each row ran `SPACEWASM_ROOT=<root> SPACEWASM_OUTPUT=<fresh empty dir> SPACEWASM_LEFT=configs/<row>-left.json SPACEWASM_RIGHT=configs/<row>-right.json SPACEWASM_EXPECTED_TERMINAL=<class> cargo test --locked -p molten --features spacewasm-pilot --lib spacewasm::operator::smoke::configured_replay_smoke -- --ignored --exact --nocapture`. The left side used `segment_fuel` 1 and the right `segment_fuel` = `total_fuel` = 2,048. Every row passed, and canonical readback against the independently computed profile references printed `Status: passed`. Each receipt identity equals the BLAKE3 of its `status.preserves`.

| Row | Member | Scenario | Terminal | Replay receipt |
| --- | --- | --- | --- | --- |
| roundtrip | `molten-abi-roundtrip` | `Standard` | `finished` | `blake3:183014a90ebf70a24d202e3b832cd20ec859958637d3d8684dc43d7f41631fd7` |
| trap | `molten-abi-trap` | `Standard` | `deterministic-trap` (`unreachable`) | `blake3:fb901f898f02f66194299446c2885bc6efd3a286e710cb9df6128dd3c6f4d292` |
| out-of-fuel | `molten-abi-out-of-fuel` | `Standard` | `total-instruction-bound` | `blake3:19c3f9d7971d2b212a6fe8da1bbbe257429fdeb1d2253d0a9c410911f3c92dbc` |
| stale | `molten-abi-roundtrip` | `StaleGeneration` | `denied` | `blake3:dfc5b28b9bf28c44dc17811ca6c97886f8848201dcb438bf6752ea46d3c00d61` |
| cancel | `molten-abi-out-of-fuel` | `Cancel` after 0 segments | `cancelled` | `blake3:77f3e416b7c4b960b3709d82eb09638908d61848c9dc5039a13c4458eb932866` |
| uncertain | `molten-abi-hostcall` | `HostUncertain` | `effect-uncertain` | `blake3:d62f95656c6354448c5b63e1ec3eb9a3ea4e0bed7bc89a17fdb9f9c5a58d5c35` |
| invalid-output | `molten-abi-invalid-output` | `Standard` | `invalid-canonical-output` | `blake3:163290f827396bef6a711cf2dc9bd0a1f98d86324b5b469b330fb94853ba0b6f` |

The ChaosControl reports that the pinned differential wrote during verification returned `match` on both sides of every row. Left and right reports were byte-identical:

| Member | Reference outcome | Report BLAKE3 |
| --- | --- | --- |
| roundtrip | `completed` | `6d2e4495b6506dceaf3e36d01d668c52bb32d8e297ebe40cf77f37ca2e4bff50` |
| hostcall | `completed` | `c6a62aadb51513f31b564f70317bfdd9bc9222b210d29416bc86467caab48ce9` |
| invalid-output | `invalid-output` | `663e9cc09aeeebd6d5da7ccf6d28530cd7ba14acc84f770db29294f892aaf50d` |
| trap | `trap` / `unreachable` | `5dacaa442f728fc6fe425f6dfe2a7fb312e69d9093bf8472278bc5aafbf7adf0` |
| out-of-fuel | `fuel-exhausted` | `24a38a9129f3c802b27fa14f217e3e232f291606763517057de1903e0585e398` |
| memory-limit | `memory-limit` | `8f58a580656deb47f3da4ca73e5508fd7adc7b79c4f2263922a9ad79ea79e692` |

The out-of-fuel member still binds after the fuel change. ChaosControl reports `fuel-exhausted` for the exact module, and Aspen's fixture expectation for `molten-abi-out-of-fuel` remains `Failure::TotalFuel` (`total-instruction-bound`). Both name exhaustion of the turn's instruction budget. Aspen does not compare the two class names in code: it admits the report by `verdict` `match`, the closed outcome set and the exact module, input and probe identities.

## Memory-limit admission denial

The feature-enabled `molten spacewasm run-fixture --root <root> --configuration configs/memory_limit.json --output-root <fresh dir>` used the explicit one-page profile. It verified the same pinned Mantle, Octet and ChaosControl evidence, then wrote the canonical admission denial `molten-spacewasm-fixture-admission-status-v1`. The blocker was `module: explicit bounded MVP memory maximum required`, with `passed` `#t` and `experimental-not-release-evidence`. Its status BLAKE3 is `b609cdecfe49bb95f4ffcd9b7e0f2bcd405fa6c112826ce82a9705c88df34ed2`. `molten spacewasm show --kind admission-denial` read it back as passed with the promotion blocker, and `--kind execution` refused the same bytes. That readback's `--profile` reference `blake3:cdf4c59a44810acaf5b69974ad758ad5804d6e722ef714f867e7c5a4d3bac064` was taken from the emitted denial, so this readback checks canonical identity and kind, not an independently computed profile.

## Not shown

- These rows show agreement on the exact published members, the input `#t` and these bounds only. They make no runtime-correctness, sandbox-completeness, portability, production or release claim. The pilot stays experimental and unpromoted.
- `molten-abi-invalid-pointer` and `molten-abi-stack-limit` passed Octet and the published differential, but they are not among the seven replay rows run here.
- The fixture authority is the isolated fixture-only Ed25519 root, not a production credential.
