# Tasks

- [x] [depends:extract-no-std-preserves-packed-kernel] [serial] Extract `crates/molten-dataspace-core` (`#![no_std]` + `alloc`) from `src/runtime/{dataspace,vat,predicates,turn,envelope,spine}` atop `molten-preserves-core`, removing `parts/**/body.rs` shards and keeping Syndicate/`IOValue` bridges in `src/runtime/`. r[molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
- [x] [depends:extract-no-std-preserves-packed-kernel] [parallel] Extract `crates/molten-capability-authority-core` (`#![no_std]` + `alloc`) from `src/capability/`, `src/authority/`, and `src/effects/` atop `molten-preserves-core`. r[molten.authority.no_std_capability_authority_kernel]
- [x] [depends:extract-no-std-preserves-packed-kernel] [parallel] Extract `crates/molten-protocol-session-core` (`#![no_std]` + `alloc`) from `src/protocol/{session,sans/io}` atop `molten-preserves-core`. r[molten.fabric_transport.no_std_protocol_session_kernel]
  - Note: `molten-protocol-session-core` is registered (workspace member and path dependency, Octet scope, release profile, `no-std-kernels` nextest filter, `flake.nix` owned crate + `noStdKernels` entry + `molten-protocol-session-core-no-std` check, `license-policy.tsv`, `scripts/no-std-kernel-plans.sh`, regenerated plans); the five-crate registration task stays open for the other crates.
  - Trellis stays authoritative: the kernel's `choreography::Projector` port is bound to Trellis's verified projection in `src/protocol/projection.rs`; no Trellis code is ported. `protocol_message_remote_envelope_with_evidence` stays in the shell (`src/protocol/relay.rs`) to break the `remote_dataspace` cycle.
- [x] [depends:extract-no-std-preserves-packed-kernel] [parallel] Extract `crates/molten-service-fsm-core` (`#![no_std]` + `alloc`) from `src/service/`, `src/node/service/fsm.rs`, `src/node/profile/`, and `src/lifecycle/` atop `molten-preserves-core`. r[molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
  - Note: `molten-service-fsm-core` is registered (workspace member and path dependency, Octet scope, release profile, nextest `ci`/`deterministic`/`no-std-kernels` filters, `flake.nix` owned crate + `noStdKernels` entry + `molten-service-fsm-core-no-std` check, `license-policy.tsv`, `scripts/no-std-kernel-plans.sh`, `Cargo.lock`, regenerated unit2nix plans, the `core-runtime`/`node-control` audit surfaces); task 6 stays open for the other crates.
  - It depends on `molten-dataspace-core` directly. `node_runtime`'s pure builders (`NodeAdapterBinding`, `ConfigValueInput`, `node_config_value`, `node_adapter_binding`, `REQUIRED_RUNTIME_ADAPTERS`) moved into the kernel's `node_runtime` and stay re-exported at their root paths; every other `node_runtime` item stays in `src/node/`. The text-rendering sensitive-marker scan of `service_records::service_summary` stays in the shell, which hands the result to the kernel's `service_summary_text`.
- [x] [depends:extract-no-std-preserves-packed-kernel] [parallel] Extract `crates/molten-coordination-core` (`#![no_std]` + `alloc`) from `src/coordination/` and the pure transition core of `src/raft/control/`, leaving Redb storage in `src/raft/control/`. r[molten.coordination.no_std_coordination_and_registry_kernel]
- [ ] [serial] Register all five crates in `Cargo.toml`, `[workspace.metadata.octet]`, `.config/nextest.toml`, `flake.nix` (`no_std` compile gates + tests), and `build-plan.json`, verifying canonical packed byte parity across existing suites. r[molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels] r[molten.authority.no_std_capability_authority_kernel] r[molten.fabric_transport.no_std_protocol_session_kernel] r[molten.coordination.no_std_coordination_and_registry_kernel]
- [ ] [serial] Update `docs/architecture.md` and `docs/modularity-boundaries.md`, then run focused suites, Clippy, workspace Octet, Nix checks, and strict Cairn validation. r[molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels] r[molten.authority.no_std_capability_authority_kernel] r[molten.fabric_transport.no_std_protocol_session_kernel] r[molten.coordination.no_std_coordination_and_registry_kernel]

## Handoff (2026-11-26, molten-capability-authority-core): Phase B port and Octet cleanup done

Registered (task 6 stays unchecked for the parent): root `Cargo.toml` (member, path dep, Octet `-p`, release profile), `.config/nextest.toml` `no-std-kernels`, `flake.nix` (`moltenOwnedCrates`, `noStdKernels` entry with probes `src/actions/usage.rs`/`src/denial.rs`, `molten-capability-authority-core-no-std`), `license-policy.tsv`, `scripts/no-std-kernel-plans.sh`, and the `effect-handlers` audit surface (`src/audit/parts/ast_grep/p001/body.rs`). `Cargo.lock` is unchanged; `build-plan.json` and `nix/no-std-kernels/*` were regenerated after the kernel manifest declared `molten-preserves-core` with `default-features = false` (the no_std plan/manifest check requires it).

Ported to the kernel (`crates/molten-capability-authority-core`): every record type (generic `T<V = PackedValue>` with `try_map_value`), typed `AuthorityError` (now also wrapping `ViewError`, `BoundError` and the reader denials in `wire::RecordError`), and every Preserves builder and parser on `molten_preserves_core::{build, view, schema, bounded}`:
- `delegation::{records, admission}`: identity/context/revocation/receipt/capability records, `capability_ref`, currentness, `admit_authority`, `admit_capability_scope`, `gatekeeper_resolve_live_ref`, `replay_verify_receipt`, `revocation_hits_context`, and `cleanup_for_revocation(&[A], .., bound_authority: Fn(&A) -> Option<String>)`; `RuntimeAssertion` and its `IOValue` authority read stay in `src/authority/parts/mod/p000/body.rs`;
- `credential::tokens::{records, receipts}`: token/proofset values, `admit_capability`, UCAN receipt build/parse, `imported_token_authority_denial`;
- `credential::claim::{records, decisions, findings}`: selector/claim/admission records, `capability_request`, `admit`, `decide_use`, `peer_diagnostic`, `readback_summary`, `admission_names_kind`;
- `actions::codec`: every effect `*_value`/`parse_*` pair, `admit_effect_request`, `validate_handle_for_request`, `attenuated_handle_value`, `admit_handler_profile_for_manifest`, `bind_effect_profile_replay_evidence`.
The root shells keep their `IOValue` signatures and convert with `preserves_rail::{packed_from_iovalue, iovalue_from_packed}` and `try_map_value`. One root signature changed: `delegation::receipt_value` now returns `Result<IOValue>`. Its callers propagate the error with `?`: `delegation::parity::authority::cases` and `records_keep_pre_extraction_identities`, and the authority test `identity_records_do_not_grant_without_context`, now return `Result`. The Hegel property `hegel_attenuation_monotonicity_identity_no_authority_and_cleanup` cannot return `Result` (`hegel::Hegel::new` takes `FnMut(TestCase)`), so its identity-only receipt check moved into the `Result`-returning helper `identity_only_receipt_fails`, which the property asserts is `Ok(true)`. Docs: the `docs/technical/**` source links, the `decide_use` scope-field sentence in `authority-claims-and-subjects.md`, and links to the deleted shell parts in `docs/handbook/policy-workflows/*`, `docs/caveat-attenuation-decision.md`, `docs/synit-incorporation-review.md` and `docs/nominal-authority-references.md` now name the kernel files.

Octet cleanup (no lint disabled, no behavior change): the kernel modules whose names the item names repeated are renamed `actions/codec/admission.rs` → `intake.rs`, `delegation/admission/live.rs` → `liveness.rs` and `wire/integer.rs` → `numerals.rs` (public paths unchanged through the `pub use` re-exports; doc links updated). Private items are renamed (`proof_checks`, `DecisionReceiptInput`, `receipted_decision`, `is_kind_named`), and so are three kernel tests (`record_parsers_deny_with_the_shell_messages`, `wire_roundtrip_preserves_exact_fields`, `ucan_verification_records_round_trip_and_bind_their_decision`). Two `_` arms on `Option` matches became `let ... else`. `integer_decimal` divides `u16` limbs and indexes a digit table, so it needs no sentinel fallback. Kernel tests import `crate::tests::support::*`, and the root test modules call `crate::preserves_rail::{canonical_hash, record, string}` and the kernel constants by their qualified paths instead of named imports.

Behavior change (claim `decide_use`, formerly `claim/p002:67`): the required claim kind is now matched exactly against the `<scope ...>` field of an `authority-claim-admission-v1` record instead of searched for in the admission's text rendering. Now denied (text scan admitted): substrings of the admitted kind (`class` for `class-membership`), any other rendered token (`pass`, `claim:attest`, the record label), and forged non-admission values that mention the kind. Now admitted (text scan denied): kinds the text syntax escapes (`"`, `\`, tab). Exact unescaped kinds are unchanged. Tests: `src/capability/claim/authority/binding/tests.rs`.

## Verification (2026-11-26, molten-capability-authority-core)

- `aremote 'cargo test -p molten-capability-authority-core'`: 35 passed (new kernel tests in `src/tests/{authority/delegation,credential/receipts,actions/codec,wire}.rs` cover record round trips, exact shell denial messages, u64 out-of-range text, cleanup's bound-authority closure, structural claim-kind binding, and the legacy declared-effect shape).
- `aremote 'cargo test -p molten --lib -- authority:: delegation:: capability effects envelope:: native_host fabric_crypto_identity:: audit'`: 213 passed, 2 ignored. The `admit_authority_*`, `cleanup_*`, `capability_scope_admission_*` and `gatekeeper_*` security tests are unchanged apart from fully qualified helper paths, and the three `delegation::parity` tests pass with unchanged identities.
- `aremote 'cargo test -p molten --lib --features spacewasm-pilot -- spacewasm::'`: 40 passed, 1 ignored.
- `aremote 'cargo test -p molten --test nativesystemextension'`: 31 passed, 2 ignored.
- `aremote 'cargo clippy --workspace --all-targets -- -D warnings'`: exit 0, no warnings.
- `aremote 'cargo octet check --artifact-dir /tmp/octet-auth4'`: exit 0, status clean, 0 findings in the workspace (the previous run reported 51 in the touched files).
- `anix build -L .#checks.x86_64-linux.molten-capability-authority-core-no-std .#checks.x86_64-linux.license-boundary`: exit 0; the kernel's 35 tests pass inside the check.
- `scripts/no-std-kernel-plans.sh --check`: exit 0; `Cargo.lock` unchanged.
- `python3 scripts/check-doc-links.py --root .`: 320 files, 0 findings.
- `cairn validate --strict`: valid.

## Verification (2026-11-26, molten-protocol-session-core)

- `aremote 'cargo test -p molten-protocol-session-core'`: 24 passed (Hegel properties included; request-response install and gate refs equal the pre-extraction refs through the fixture projector).
- `aremote 'cargo test -p molten --lib -- conversation:: sans_io_protocol_core:: remote upgrades:: migrations:: meshspace:: daemon_core::'`: 184 passed, including `conversation::tests::parity::*` and `daemon_core::baseline::*`, which pin request-response, gate, denied-install, facade, sans-I/O, and live-workflow refs produced by the `IOValue` implementation at `054b09732`.
- `aremote 'cargo test -p molten --bin molten protocol'`: 2 passed. `aremote 'cargo test -p molten --test directlanstreams'`: 46 passed, 1 ignored. `aremote 'cargo test -p molten --lib -- audit'`: 9 passed (no audit surface globs `src/protocol/**`).
- The only cliharness case that drives protocol sessions (`cli_node_live_ticket_and_authority_import_receipts_work`) is `#[ignore]` (needs independently provisioned signed producer output) and was not run.
- `aremote 'cargo clippy --workspace --all-targets -- -D warnings'`: clean. `aremote 'cargo octet check --artifact-dir $CARGO_TARGET_DIR/octet'`: status clean, 0 findings.
- `anix build -L .#checks.x86_64-linux.molten-protocol-session-core-no-std .#checks.x86_64-linux.license-boundary`: pass. `scripts/no-std-kernel-plans.sh --check`: pass.
- Review fixes: `aremote 'cargo test -p molten-protocol-session-core'`: 29 passed (adds the exact pre-extraction `u64` diagnostics for 2^64, -1, ±2^200 and a non-integer, a long-division Hegel property, and the three `send_evidence_prefix` refusals through a forged gate). Root suites: 185 passed, including the choice/offer install and gate refs pinned at `054b09732` and `daemon_core::baseline::archived_signed_vm_workflow_gate_replays_to_its_recorded_receipt`, which replays the archived 2026-11-16 signed-VM inputs to gate ref `blake3:54c316c0…`. Workspace clippy clean; Octet clean, 0 findings; strict Cairn valid.

## Verification (2026-11-26, molten-dataspace-core)

Task 1 is complete. Tasks 6 and 7 stay unchecked; the crate is registered (root `Cargo.toml`, `.config/nextest.toml`, `flake.nix` owned crates + `noStdKernels` + `molten-dataspace-core-no-std`, `license-policy.tsv`, `scripts/no-std-kernel-plans.sh`, the `core-runtime` audit surface, `Cargo.lock`, all unit2nix plans).

Octet cleanup (no behavior change, no disabled lints): modules whose items repeat their module name are mounted under internal names. The top-level ones are republished at their old paths with `compat_module!` (`admission`→`ingress`, `boundary`→`fault`, `envelope`→`carrier`, `error`→`denial`, `turn`→`journal`, `value`→`datum`). The nested ones (`turn::step`→`command`, `dataspace::{decode,demand,local}`→`{parsing,liveness,loopback}`, `spine::basalt`→`delegation`, and the twelve flagged `predicates::*` modules) are reached through their parents' re-exports; their `compat_module!` aliases had no caller and were deleted in the review cleanup below. Files are grouped by responsibility into `dataspace/snapshot/`, `predicates/{dataspace,vat}/` and `predicates/tests/vat/`; underscore file names are gone (`tests/predicate_parity.rs` is now `tests/parity.rs`). Private non-trait imports are glob imports of the owning module; renamed imports use the original names. Validators return their diagnostics instead of taking `&mut Vec<String>`, demand merging is a `ServiceDemandSet` method, sorted-unique demand refs collect through a `BTreeSet`, and decimal rendering in `packed.rs` reads the quotient byte without a fallible conversion. No root caller changed; the `docs/technical/{dataspaces,vats}/*` links point at the moved files.

Commands (leviathan via `aremote`/`anix`, worktree root):
- `cargo test -p molten-dataspace-core`: 100 passed.
- `cargo test -p molten --lib -- <filter>`: `engine::` 50, `harness` 22, `testbed::` 141, `meshspace::recorded` 7, `world_replay` 20, `remote` 33, `federation` 4, `lifecycle` 60, `capability_qualification` 39, `audit` 9 passed; 0 failed.
- `cargo test -p molten --test fabricboundarycompat --test worldsnapshot --test cliharness`: 5, 15 and 55 passed (13 ignored), 0 failed.
- `cargo clippy --workspace --all-targets -- -D warnings`: clean.
- `cargo octet check` (workspace): clean, 0 findings in every crate.
- `anix build -L .#checks.x86_64-linux.molten-dataspace-core-no-std .#checks.x86_64-linux.license-boundary`: both built (the no-std check runs the kernel's 100 tests).
- `scripts/no-std-kernel-plans.sh --check`: exit 0.
- `cairn validate --strict`: valid.

Parity evidence: `src/runtime/parity.rs` (`engine::parity::vat_fixture_refs_match_the_pre_extraction_capture`) asserts the twelve vat-fixture refs captured on the pre-extraction commit `05bd8e440` (capture recorded below). The kernel's `src/tests/goldens.rs` holds 59 captured refs and 2 captured texts (`exhausted.reason`, `pattern.bad.diagnostics`), which `src/tests.rs` and `src/tests/parity.rs` assert; the Phase B commit message's "73 captured refs" was wrong, and the table had 60 refs until the review cleanup removed `snapshot-bytes`, a duplicate of `snapshot`. `src/runtime/values.rs` asserts IOValue bridge bytes/refs equal the rail's.

Root callers changed (callers convert at the boundary; canonical bytes unchanged): `src/runtime/{mod,admission,bridge,config,dataspace/*,envelope/*,execution,vat p001/p002/p004,values,parity}.rs`; `src/harness/schema/trace/{events,calls}.rs`, `src/harness/schema/{checks/crossing,gates/{covenant,evaluator,rules},grants/{grants,proofs,warrant},model/fields}.rs`, `src/harness/parts/{runner/p000..p002,gate/p004}`; `src/capability_qualification/products/world/{runtime,restore,replay,replay/history,replay/ports}.rs`; `src/world_snapshot/local/{profile,runtime,runtime/readback}.rs` (`LogicalRuntimeImage.history` is now `Vec<PackedValue>`); `src/federation/lifecycle/status.rs`, `src/federation/parts/mod/{p000,p002}`; `src/remote/parts/dataspace/{p002,p006,p007,p010/body,p010/recorded,p011}`; `src/lifecycle/parts/mod/{p001,p005,p006}`; `src/service/parts/runtime/p002`; `src/authority/parts/mod/{p000,p001}`; `src/cli/runtime/worldsnapshot.rs`; their tests and `tests/{parts/cliharness/p026,worldsnapshot/fixture}.rs`; `crates/molten-node-host/{Cargo.toml,src/error/convert.rs,tests/nodehostboundary.rs}`. Docs: `docs/technical/{dataspaces,vats}/*`, `docs/deferred-decisions.md`, `docs/atlas.{ncl,md,html}` now link into the kernel.

## Verification (2026-11-26, molten-service-fsm-core)

Task 4 is complete; tasks 6 and 7 stay unchecked. No `parts/**/body.rs` shard remains under `src/service/`, `src/lifecycle/`, `src/node/service/` or `src/node/profile/`; the kernel is 100 real modules of at most 300 lines.

Commands (leviathan via `aremote`/`anix`, worktree root):
- `cargo test -p molten-service-fsm-core`: 121 passed.
- `cargo test -p molten --lib -- <filter>` (root modules are mounted as `registry`, `worker_core`, `watchdog`, `phases`, `daemon_core`, `kernel`, `proof_trace_core`): `service_records` 1, `registry::` 7, `worker_core::` 4, `watchdog::` 4, `node_service_fsm` 2, `node_profile_config` 6, `lifecycle` 53, `phases::` 10, `engine::` 50, `remote` 33, `pilot::` 9, `daemon_core` 75, `kernel::` 42 (1 ignored), `audit` 9, `proof_trace_core` (state-machine proof traces) 5, `operator` 25 passed; 0 failed. `service_runtime`, `service_supervision` and `node_daemon` match no test names.
- `cargo test -p molten-evidence-proof-core`: 43 passed.
- `cargo test -p molten --test cliharness node`: 2 passed, 10 ignored; `--test cliharness service` matches no case (68 filtered out); `cargo test -p molten --bin molten -- service node`: 3 passed (including `cli_service_supervision_commands_work`).
- `cargo clippy --workspace --all-targets -- -D warnings`: clean.
- `cargo octet check` (workspace): 0 findings in the kernel and every touched root file; the only 2 findings are `excessive_file_length` on the root `Cargo.toml` (324 lines before this change; its compaction is part of the integration merge).
- `anix build -L .#checks.x86_64-linux.molten-service-fsm-core-no-std .#checks.x86_64-linux.license-boundary`: both built (the no-std check runs the kernel's 121 tests).
- `scripts/no-std-kernel-plans.sh --check`: exit 0. `python3 scripts/check-doc-links.py --root .`: 320 files, 0 findings. `cairn validate --strict`: valid.

Parity evidence: refs captured from the unmodified `IOValue` implementation at `76f2efeb5` before porting (service records in all seven status states and deny forms; lifecycle transitions, transition receipts, trace events, turn failures, scope cleanups, monitor receipts, supervisor decisions, service assertions, probes and backoff profiles, plus 27 validator messages; every node service FSM transition and rejection; node config, backed, development-override and local-default profile resolutions; service runtime suites, runs, replays and summaries; supervision fixture records, runs, replays and gate receipts) are asserted by the kernel's `*/tests/parity*` modules and through the root `IOValue` facades in `src/service/{records,runtime,supervision}/`, `src/lifecycle/tests/parity.rs`, `src/node/service/fsm/` and `src/node/profile/config/`.

Root callers changed (canonical bytes unchanged): `src/cli/runtime/service/{io,ops}.rs` (supervision run and gate values are `PackedValue`, converted with `iovalue_from_packed`); `src/remote/parts/dataspace/p007/body.rs` (scope-cleanup receipt value); `src/testing/prooftrace/parts/tests/p000/body.rs` (lifecycle fixture values; `src/testing/prooftrace.rs` and its `StepReceiptVerifier` are unchanged and call the root `lifecycle::validate_transition_receipt`, which now calls the kernel); `src/node/parts/runtime/{p000,p003,p006}/body.rs` (moved builders re-exported, `validate_adapter_name` delegates to the kernel); `src/audit/parts/ast_grep/p001/body.rs` (audit surfaces); `src/authority/parts/mod/p003/body.rs` (an unused test alias that failed `clippy -D warnings` at the base). Docs: `docs/technical/dataspaces/service-dependency-conversations.md`, `docs/technical/operations/production-profile-admission.md`, `docs/plugin-lifecycle-fsm.md`, `docs/synit-incorporation-review.md`.

## Verification (2026-11-26, molten-coordination-core)

- Task 5 is complete. `molten-coordination-core` is registered in `Cargo.toml`, `[workspace.metadata.octet]`, `.config/nextest.toml`, `flake.nix`, `license-policy.tsv` and `scripts/no-std-kernel-plans.sh`. Task 6 stays unchecked for the other four crates.
- **Root shell:** `src/coordination/mod.rs` mounts `facade`, `pacing` (live clock), `rebasing` (basis transitions), `golden` and `tests`. The `parts/mod/p0*` shards and `kernel.rs` are deleted. `src/raft/control/` keeps the Redb store, the text command screen and the `Failure` conversion.
- **Callers changed** (the `IOValue` → `PackedValue` type change):
  - `src/cli/workflow/coordination/{io.rs,ops.rs}`;
  - `src/cli/workflow/job/schedule.rs` and `src/cli/workflow/job/schedule/{run.rs,phase.rs,output.rs}`;
  - `src/cli/runtime/raft/io.rs` and `src/delivery/parts/idempotency/p000/body.rs`;
  - `src/main/tests/ops/misc/coordination.rs` and `src/main/tests/job/job-worker.rs`.
  - Ledger, catalog-MCP and text output go through the `preserves_rail` IOValue bridge.
- **Golden parity:** `src/coordination/golden.rs` (the fixture and the full-primitive scenario) and `src/raft/control/golden.rs` (the control registry) build values with `molten_preserves_core::build`. Both pass against the constants captured from the pre-extraction `IOValue` code at 524d3e08a.
- **Security tests:** these pass inside the root `coordination` filter below:
  - live-clock admission: `production_constructors_accept_only_live_clocks`, `live_coordination_clock_samples_a_non_regressing_node_monotonic_basis`, `mismatched_basis_or_regressing_clock_sample_is_denied`, `extreme_clock_samples_are_denied_and_leases_stay_representable`;
  - leases never extend across a clock rebase: `clock_transition_accepts_only_a_live_clock_and_repeated_recreation_never_extends_leases`, `recreate_clock_three_times_without_extending_leases`;
  - unauthorized mutations are denied: `hostile_mutations_do_not_expire_a_live_lock_but_the_clock_expires_an_idle_one`, `lock_acquire_release_stale_fencing_and_duplicate_are_receipted`, `local_stale_reads_are_labeled_and_cannot_authorize_mutations`, `coordination_engine_epoch_gate_denies_stale_or_inactive_consensus_evidence`, `coordination_rejects_malformed_content_refs`.
  - In `src/raft/control/tests.rs`, which runs under the `quorum::` filter because `src/raft/control` is mounted as `quorum`: `actor_messages_and_missing_authority_do_not_append`.
  - The kernel tests and Hegel properties are listed under `r[verify molten.coordination.no_std_coordination_and_registry_kernel]`.
- **Octet tool quirk:** the installed `cargo-octet` treats any source path with a `registry` component as generated or vendored source, so it reports nothing for those files. The upstream `octet` source no longer does this. The kernel's control registry therefore lives in `src/roster/`, mounted as the hidden `roster` module and republished by `compat_module!(registry, roster)`, so `molten_coordination_core::registry::*` paths are unchanged. No root `src/**/registry/**` file was touched by this extraction.
- **Octet fixes:**
  - `invalid!` is defined in `lib.rs` before every module and called through textual macro scoping. The `pub(crate) use invalid;` re-export is removed.
  - The `roster/` submodules are mounted under names their items do not repeat.
  - Imports are qualified with `scripts/octet-qualify-imports.rs`.
- **Manifest change:** `molten-preserves-core` is now depended on with `default-features = false`, which the flake's plan/manifest agreement check requires.
- `aremote 'cargo octet check --artifact-dir /tmp/octet-coord3'`: Status clean, 0 findings across the workspace. Before the rename it reported 706 findings, all in `roster/**`.
- `aremote 'cargo test -p molten-coordination-core'`: 42 passed, 0 failed.
- Root suites: `aremote 'cargo test -p molten --lib --bins -- orchestration:: coordination raft_control coordination_delivery fabric_time golden quorum::'` gave lib 118 passed and bin 3 passed, 0 failed. The earlier partial run recorded 119; root `src/` was not changed in this pass.
- CLI tests:
  - `aremote 'cargo test -p molten --bin molten -- cli_job_dag_commands_work cli_coordination_commands_work cli_raft_commands_work cli_delivery_idempotency_commands_work'`: 4 passed. These tests live in the binary's tests, not in `cliharness`; `--test cliharness cli_job_dag_commands_work` matches 0 tests.
  - `aremote 'cargo test -p molten --test cliharness -- node_control job'`: 2 passed, 1 ignored (`cli_node_control_ingress_build_publish_deliver_work` needs provisioned `MOLTEN_TEST_SOURCE_TRUST` producer output).
- Clippy: `aremote 'cargo clippy --workspace --all-targets -- -D warnings'` and the same command with `--features test-fixtures` are both clean.
- Lockfile and plans:
  - `aremote 'cargo metadata --format-version 1'` followed by `apull Cargo.lock` left `Cargo.lock` unchanged.
  - Regenerated with `unit2nix --workspace`, the release-policy plan, `unit2nix -p molten-core --no-default-features --features executable-extents`, and `scripts/no-std-kernel-plans.sh`. The changes are input hashes only; after the clock-sealing fix below, `build-plan.json` resolves `molten-coordination-core` with `"features": []`.
  - `scripts/no-std-kernel-plans.sh --check` exits 0.
- `anix build -L .#checks.x86_64-linux.molten-coordination-core-no-std .#checks.x86_64-linux.license-boundary`: both built; the no_std test run passed 42.
- `cairn validate --root . --policy …/cairn-policy.json --strict`: valid.
- **Clock-sealing fix (review FIX-FIRST 1–2, NIT 3):**
  - The kernel has no `test-fixtures` feature, and the root `test-fixtures` no longer forwards one. The kernel's `install_clock_for_test` is `#[cfg(test)]` `pub(crate)`, so no library build compiles it. The root tests' hook is the `InstallClockForTest` trait in the `#[cfg(test)]` module `src/coordination/tests.rs`, which rebuilds the runtime under the shell seal and restores every committed field.
  - `CoordinationClockPort` gained `type Admission`. `CoordinationRuntime::build` takes one by value, and `clock::commit_clock_transition` takes its next clock as `clock::AdmittedClock { clock, admission }`. The shell's admission is `CoordinationClockSeal` (`src/coordination/pacing.rs`); its field is private, and only the coordination shell issues it after its own checks. Outside callers therefore cannot pick the clock or the shared reading. The public routes stay `new_coordination_runtime{,_with_control_group}`, `new_coordination_simulation_runtime` and `recreate_coordination_live_clock`.
  - `record/operation.rs` restores the delivery shell's `… count N exceeds bound 4096` text. It is tested by `policy_ref_lists_past_the_bound_are_denied_with_the_delivery_bound_text`.
  - Negative tests: four `compile_fail` doctests on `CoordinationClockSeal`. They cover minting a seal (E0451), the kernel `build` with `()` (E0308), the kernel `commit_clock_transition` with a caller-chosen reading (E0308), and `install_clock_for_test` on a root runtime (E0599). The runtime denials are `production_constructors_accept_only_live_clocks` and `clock_transition_accepts_only_a_live_clock_and_repeated_recreation_never_extends_leases`; both are unchanged and pass.
  - Verification:
    - `aremote 'cargo test -p molten-coordination-core'`: 43 passed.
    - `aremote 'cargo test -p molten --lib -- orchestration:: coordination quorum:: coordination_delivery fabric_time golden'`: 118 passed.
    - `aremote 'cargo test -p molten --doc CoordinationClockSeal'`: 4 compile-fail doctests passed.
    - `anix build` of `molten-coordination-core-no-std` and `license-boundary`: built, with 43 no_std tests passing.
    - `scripts/no-std-kernel-plans.sh --check` exits 0, and strict `cairn validate` is valid.

## Review cleanup (2026-11-28, dataspace and authority notes)

**Dataspace (ReviewDataspace):**
- **Ref count.** The Parity evidence paragraph above is corrected: 59 kernel ref goldens and 2 texts, plus the 12 vat refs in root.
- **Vat refs captured.** Each of the 12 refs in `src/runtime/parity.rs` equals the base output. Commands:
  - `git worktree add --detach /tmp/aspen-vat-capture-05bd8e440 05bd8e440`.
  - Add a throwaway test, `src/runtime/vat_capture.rs` (mounted `#[cfg(test)] mod vat_capture;`), that prints each fixture ref in `PRE_EXTRACTION_REFS` order.
  - In the checkout: `aremote 'cargo test -p molten --lib print_vat_fixture_refs -- --nocapture'`: 1 passed.
  - `git worktree remove --force /tmp/aspen-vat-capture-05bd8e440` (`--force` because of the throwaway files).
  - Output (`CAPTURE <label> <ref>`): `vat-run blake3:574a3735be5e6915df48cfd9e109bcbb08ef11c6d93dd5f51379dea7f9dbf979`, `vat-snapshot blake3:ccc76e94d12c3d2df469ce952e50d6ab496b3dcfc540fd2c2018535812abe4c3`, `vat-snapshot-fixture blake3:c451f6ed2c4a1e6575d65f9b8ae7dc7393b0eb520a3570572acdef386f3beb0d`, `vat-promise blake3:4b5b87ea79825445a190d216f1c30d46d90483b8ebde8bd6a5beb5aa5a3eac2e`, `vat-ambient blake3:b4e7b89b4a27ea0d20b91cce14d25748c4e471eb8d8139f574b0e59255e6e243`, `vat-rights blake3:1852c5e452ef91b23540c036baa357ba4a45a609b79076c7ee13378aafee5d67`, `vat-distributed blake3:f4b3a29b84c30740a60842ffaae725943916e0f843629ae5d4b4e0461b1acb0d`, `vat-restore blake3:7f02de3f5e2a2edbdc2105610f4c13d1278e412a771024380b8e3d3c4fbb233c`, `vat-time-travel blake3:e374b6d51bbe64a888807d3af35e85edeb9e6729b1499a237d5d20bca333518d`, `vat-replay blake3:43213e5023106e79fb5073705d1370b6a8bdbf416425e345d47d61ba2e427bbf`, `vat-graph blake3:35cbaf39a18102551438fbf0888d82ca1a36f708133340b49a96848b15f07951`, `vat-storage blake3:920ae668d9c7cca7d6d8cbab6d8a49842b6903c01a83fe40b524930875441b85`.
- **Dependent assertions removed.** Three assertions could not fail on their own, so they are gone:
  - the `snapshot-bytes` assertion in the kernel's `src/tests.rs` and its golden (`snapshot_ref` hashes the same canonical bytes);
  - the `assert_ne!` after the pinned `exhausted.reason` equality;
  - the root test `vat_fixture_refs_are_distinct_canonical_refs`, which the pinned constants imply.
- **Dead aliases.** No caller anywhere in the workspace (Rust and Markdown searched). Deleted the `compat_module!` aliases in `predicates/mod.rs` (twelve), `dataspace/mod.rs` (`decode`, `local`, and also `demand`, which had no caller either), `spine/mod.rs` (`basalt`) and `turn/mod.rs` (`step`).
- **Strict-decode classification shared.** It now lives in `molten_preserves_core::reader::failure::StrictDecodeError`, which implements `Classified`. Malformed input is `Preserves`; NonCanonical and Limit failures are `InvalidHarness`. The messages are the rail's.
  - The rail's `strict_decode_failure` (`src/preserves/parts/rail/p001/body.rs`) returns `MoltenError::from_kernel(StrictDecodeError(error))`.
  - The kernel's `DataspaceError::{Malformed, Canonical}` are replaced by `DataspaceError::Decode(StrictDecodeError)`.
  - Tests pin the base texts: `strict_failures_keep_the_shell_class_and_message` (preserves-core), and `malformed_snapshot_bytes_are_preserves_failures`, `non_canonical_snapshot_bytes_are_harness_denials`, `over_limit_snapshot_bytes_are_harness_denials` (dataspace kernel, `dataspace/tests/p001.rs`).
- **Public API changes against `05bd8e440`:**
  - `molten::runtime::ContentRef` is the kernel type (`molten_preserves_core::identity::ContentRef`). Its `parse` returns `RefError`, not `Failure`.
  - `Envelope::from_dto`/`to_dto` are methods of the `EnvelopeTextBridge` trait, which callers must import.
  - `RuntimePredicateReceipt.value` and `BasaltUcanAuthorityReceipt.value` are `PackedValue`.
  - These methods no longer return `Result`: the `*_ref()` identity methods (`amplification_ref`, `assertion_ref`, `authority_ref`, `call_ref`, `cleanup_ref`, `dependency_ref`, `event_ref`, `facet_ref`, `lifetime_ref`, `message_ref`, `observer_ref`, `pattern_ref`, `pipeline_ref`, `promise_ref`, `snapshot_ref`, `step_ref`, `transaction_ref`, `use_ref`), `Envelope::{canonical_bytes, canonical_hash, boundary}`, `RuntimeSnapshot::canonical_bytes`, `RuntimeValue::{string, canonical_bytes}` and `ServiceDemandAssertion::to_assertion_value`.
  - Kernel-side, from this cleanup: `DataspaceError::Decode` replaces `Malformed`/`Canonical`; the dead aliases above are gone; `molten_preserves_core::reader::failure::StrictDecodeError` is new.
- **Replacement test.** `invalid_content_ref_is_rejected` (`src/runtime/envelope/tests.rs`) parses the old input `b3:not-canonical`. The kernel `ContentRef` must deny it with `RefError::MissingPrefix`, and the rail `ContentRef` with the base text `invalid harness artifact: content ref must start with blake3:, got b3:not-canonical`.

**Authority (ReviewAuthorityMerged):**
- **One reader.** The shell's `bound_authority` is deleted. `cleanup_for_revocation` passes the kernel's `delegation::bound_authority_ref` the assertion's packed value. Both readers accepted exactly `<authority "...">`.
- **Macro.** `value_carrier!` is crate-private again. It has no `#[macro_export]`; `lib.rs` mounts `carrier` with `#[macro_use]` (Octet's `non_trait_imports` rejects `pub(crate) use value_carrier;`), and the call sites use `value_carrier!`.
- **Constant and doc.** `denial::NESTED_INVALID_HARNESS_PREFIX` is removed; the messages use `molten_preserves_core::view::NESTED_INVALID_HARNESS_PREFIX`. The module doc names `Failure::from_kernel`.
- **Parity table.** The authority parity table moved to `crates/molten-capability-authority-core/src/tests/authority/goldens.rs`, and `src/authority/parity/authority.rs` mounts it with `#[path]`. The kernel test `context_round_trips_and_its_identity_is_the_pinned_parity_ref` builds the table's `context` inputs and compares the ref with its pinned row.
- **IOValue conversion: declined (optional).** `decide_use` converts the admission because the kernel reads its label, arity and `<scope ...>` field. A cheaper `IOValue`-side check would add a second reader of that record, which is what the first note removes.

Verification (leviathan via `aremote`/`anix`, worktree root):
- `cargo test -p molten-dataspace-core -p molten-capability-authority-core -p molten-resources-core -p molten-preserves-core`: 103, 35, 85 and 60 passed.
- `cargo test -p molten --lib -- engine:: authority:: delegation:: capability effects envelope:: supplies preserves`: 310 passed, 1 ignored, 0 failed.
- `cargo clippy --workspace --all-targets -- -D warnings`: exit 0.
- `cargo octet check` (workspace): status clean, 0 findings. A first run found one `module_file_count` finding after a new `dataspace/tests/p007.rs`, so those tests moved into `p001.rs`.
- `scripts/no-std-kernel-plans.sh --check` (with `MOLTEN_ROOT` set to the synced tree): exit 0. No manifest or `Cargo.lock` changed.
- `anix build -L --no-link` of `molten-dataspace-core-no-std`, `molten-capability-authority-core-no-std`, `molten-resources-core-no-std` and `molten-preserves-core-no-std`: exit 0. Their test runs pass 103, 35, 85 and 60.
- `cairn validate --strict`: valid.
