# Tasks

- [x] [serial] Implement bounded deterministic receive gate and private GatedInbound with compile-fail coverage. r[molten.fabric_transport.receive_gate]
- [x] [serial] Add explicit direct profile and exact actual-peer/protocol/role/generation/operation admission. r[molten.fabric_transport.direct_lan]
- [x] [serial] Implement fixed-memory protected-socket streaming with lifecycle/uncertainty and no replay. r[molten.fabric_transport.direct_stream_bounds]
- [x] [serial] Author real same-host separate-process denial/fault/cleanup qualification tests. r[molten.fabric_transport.direct_lan] r[molten.fabric_transport.receive_gate] r[molten.fabric_transport.direct_stream_bounds]
- [x] [serial] Document selected consumer/runtime handoff and external qualification prerequisites. r[molten.fabric_transport.direct_lan] r[molten.fabric_transport.direct_stream_bounds]
- [x] [serial] Parent runs focused tests, source gates and strict lifecycle validation after integration. r[molten.fabric_transport.direct_lan] r[molten.fabric_transport.receive_gate] r[molten.fabric_transport.direct_stream_bounds]
- [x] [serial] Qualify cancellation, deadline and dropped-future boundaries with independently observed protected effects, cleanup and replay fencing; repair any incorrect non-delivery classification. r[molten.fabric_transport.direct_stream_bounds]
- [x] [serial] Execute actual two-host and exact Kiln/Cloud Hypervisor qualification when target/cohort is supplied. r[molten.fabric_transport.direct_stream_bounds]

The repaired parent selection passed 15 direct-stream cases and nine workspace controls. The [earlier complete workspace execution](../../../evidence/integrated-cutover-2026-11-16/earlier-checks.json) and [final ordered source checks](../../../evidence/integrated-cutover-2026-11-16/checks.json) retain their distinct stages, including the earlier failed and later repaired Clippy result. No two-host/Kiln/Cloud Hypervisor execution was asserted then; the final task stayed open until the 2026-11-29 runs below.

The cancellation review on issue #15 reproduced a false `NotDelivered` after a protected open wrote to its peer and was then cancelled ([before-fix observation](evidence/cancellation-20261117/reproduction.json)). The operation now marks entry into `open` before awaiting it. The 2026-11-17 parent run passed 44 direct-stream tests, 25 transport library tests including the registered-request drop test, the protected-port doc test, Clippy and a clean Octet workspace check; its [retained barrier observations](evidence/cancellation-20261117/checks.json) are same-host loopback evidence only.

## Verification (2026-11-29, two-host harness)

Task 10 stays open: the two-host harness exists, but no two-host run has executed and the Kiln bridge and Cloud Hypervisor run are not started. The harness is the ignored `direct_stream_two_host_qualification` in `tests/directlanstreams.rs` (inventory category `two-host-lan`, environment-blocked), selected only by `MOLTEN_DIRECT_STREAM_TWO_HOST` settings; same-host cases are unchanged. It writes `run-manifest.preserves`/`.txt` into `evidence/two-host-<date>/`. The runbook for britton-desktop and aspen3 is in [docs/direct-lan-streaming.md](../../../docs/direct-lan-streaming.md#two-host-mode-and-runbook), which also replaces the stale Kiln Iroh 0.95.1 text (Kiln now pins 1.1.0, and Aspen's lock is also Iroh 1.1.0).

Checks run on leviathan through `aremote`/`anix`:

- `cargo test -p molten --test directlanstreams -- --test-threads=1`: 56 passed, 2 ignored (`direct_stream_child_role`, `direct_stream_two_host_qualification`); includes ten new positive/negative `twohost::tests`.
- `cargo clippy --workspace --all-targets -- -D warnings`: clean.
- `cargo test -p molten-core --doc`: 12 passed; `cargo test -p molten --doc`: 1 passed; `cargo test -p molten-core fabric_transport::receive`: 5 passed; `cargo test -p molten --lib fabric_transport`: 33 passed.
- `cargo octet check --artifact-dir target/octet`: Status clean, 0 findings.
- `MOLTEN_ROOT=$PWD scripts/no-std-kernel-plans.sh --check`: passed.
- `nix build .#checks.x86_64-linux.ci-coverage-audit`: passed (41 script tests, ignored-test audit clean).

Locally: `cargo fmt --all -- --check`, `python3 scripts/test_ci_coverage.py` (41 OK), `python3 scripts/ci-coverage.py --root . ignored-tests`, `scripts/evidence-publication-guard.py` and `scripts/check-doc-links.py` on the edited docs, and strict `cairn validate`.

## Verification (2026-11-29, two-host run)

Task 10 stays open. The two-host run executed and failed one of 16 cases, and the Kiln bridge and Cloud Hypervisor precopy run has not started.

The run followed the [runbook](../../../docs/direct-lan-streaming.md#two-host-mode-and-runbook), with britton-desktop as listener and parent and aspen3 as client. It used the declared onix-core `aspen-direct-stream` firewall rule (onix-core `ad87c338`) and added no `nft` rules. Before the run, aspen3's eth0 still held the address in the settings.

- Source: REV `7d1cbbb9f08895742bd7b82598a4148010e99913`. The test binary was built once on leviathan with `cargo test -p molten --test directlanstreams --no-run` and has BLAKE3 `df39b9b3c5f8082994a4367abd72e49cd41df68bb6c6e824072265f1cd5e5e39`. The copies on leviathan, britton-desktop and aspen3 hash the same.
- Run id: `two-host-1795977673845-2144595`. Transport: `molten-iroh-direct-lan-stream-v1`, `direct-ip`, relay disabled, discovery disabled, explicit unicast bind, listener port 47923.
- Listener (britton-desktop), as recorded in the manifest:
  - EndpointId `972af07147638b380723794b5d2ff4a3ca75b7ab3339dc76860d39482724a9c3`
  - host name `blake3:9c63ce5fbca93a49fa618f4285832968bff6d673669ff7706122dc6958edf270`
  - machine id `blake3:69566f7b553e54f4ab6d8b7958f64bf88db42cf9a1904fddcb87c77ef00b6bd9`
  - kernel 6.18.60
  - address: `private-ipv4`, `blake3:b3364a1ade9adb76ac2d25c407bc3fb0bad6015fc4895497786215b8e035ac21`, port 47923
- Client (aspen3), as recorded in the manifest:
  - EndpointId `9d9548bc6ba7aecf2bdb90da7f9a203c93a1791ba14d3517cb025f12ea3e0222`
  - host name `blake3:73f1a73140cd982e21d124f97e0089f920336076da56411d4f43cc7c8a65cffb`
  - machine id `blake3:5ebaccf4dba4bb4918bfb5c6359575195fa1ad7b16ca9c8735dd6f5a33ec47bd`
  - kernel 6.18.60
  - address: `private-ipv4`, `blake3:4bbe4584006ec5e869d1ffe4fb4b6011f87e52edc742c3bac30aec623aaf5474`, ephemeral port
- Cases (wall time in ms): 15 passed, 1 failed.
  - Passed: positive (563), wrong-peer (707), stale (502), revoked (332), alpn (291), scope (377), over-bound (332), slow (669), disconnect (367), ack-loss (1052), restart (307), cancel (109), drain (89), concurrent (285), crossed-context (1).
  - Failed: queue-saturation (16086). The listener role on britton-desktop exited 101 before writing its artifact. It panicked at `tests/fixtures/direct-lan-streams/role.rs:149` because its terminal was `Timeout` where `Clean` was expected. The 16086 ms wall time matches the case's 16000 ms `total_timeout_ms`. The parent was still waiting for the listener's `receiver-paused` marker (`placement/case.rs` `saturate`), so the listener's protected application never accepted the stream before the timeout. The parent never reached the producer-blocked check or the control probe. The manifest records the panic, and the case retains no evidence.
  - The cause was not investigated further, and the case was not rerun.
- Firewall counter: the declared rule (`iifname "enp13s0" ip saddr 192.168.1.0/24 udp dport 47923`) went from 0 packets / 0 bytes before the run to 13 packets / 15964 bytes after it, a delta of +13 packets / +15964 bytes. `nixos-fw` accepts established and related traffic before it jumps to `input-allow`, so the counter counts only packets that open new flows, not stream bytes.
- Evidence: [two-host-20261129](evidence/two-host-20261129/) holds `run-manifest.preserves`, `run-manifest.txt` and each retained case's artifact index and native outputs, 34 files in all. `python3 scripts/evidence-publication-guard.py` on those 34 files scanned them with 0 rejected, so no redaction was needed.
- Cleanup: the runtime keys, settings, log and binaries in `~/aspen-two-host` were removed from both hosts after the run.

What remains for task 10:

- Diagnose and fix the cross-host queue-saturation timeout, then rerun the two-host qualification at a fixed REV.
- Run the Kiln bridge and Cloud Hypervisor precopy qualification.

## Verification (2026-11-29, queue-saturation diagnosis and two-host rerun)

The queue-saturation failure was a two-host harness bug, not a network deadline that needed a bump or a stall in pause and backpressure signalling. Neither the 16000 ms `total_timeout_ms` nor any transport bound changed.

Cause:

- Each client role binds its protected Unix socket at `<remote_root>/<run dir>/<case>/client-socket-1/service.sock`. With the runbook's `remote_root` and the old run directory (the full run id), the queue-saturation path was 111 bytes. A Linux Unix socket address holds at most 107 path bytes: Rust's `SocketAddr::from_pathname`, which Tokio's `UnixListener::bind` uses through mio, refuses 108 or more with `path must be shorter than SUN_LEN`. Every other socket-owning case fit (wrong-peer 105, positive 103). The case name is the longest one, so this was the only case that failed.
- The client therefore exited before dialing. The listener waited in `accept` (no idle bound applies before a connection exists) until its 16 s total deadline and returned `Timeout`, and the parent watched only the listener for `receiver-paused`. The firewall counter agrees: the run's +13 new-flow packets match the 13 client flows of the other cases (concurrent opens two), and queue-saturation opened none.
- Loopback reproduction: `direct_stream_saturation_reports_client_exit_before_listener_deadline` gives a same-host client an over-long socket path. With the old `saturate` wait, it failed exactly like the two-host run: the listener panicked at `role.rs` (`Timeout`, expected `Clean`) after 16.24 s, reported as "role exited before artifact: exit status: 101". With the fix, it reports the client's own exit while the listener is still waiting.

Fixes, in commit `4d4422c8b13f8cf857ed53b6df1d0615d13fb088`:

- `role::socket_path` is the one definition of a role's socket path.
- `twohost::remote::check_socket_paths` refuses, before ssh opens, a `remote_root` under which any case's client socket path exceeds the limit (`two-host-socket-path-too-long`).
- The client-side run directory is `run-<pid>` rather than the full run id, which leaves 49 bytes for `remote_root`.
- `saturate` waits for `receiver-paused` with `await_file_watching`, which fails as soon as the client exits and attaches the client's log.

Attempt b at that commit ([two-host-20261129b](evidence/two-host-20261129b/), run `two-host-1795979842105-2898168`, BLAKE3 `ac1001c6f4a6ac58dd8c7ee0bce4d561eeb0ab386062e51138df110f05753d8a`) confirmed the socket fix: the listener accepted the queue-saturation stream. The case then failed after 601 ms with "client-host artifact probe failed: exit status: 127". That exposed a second harness bug on a path the first run never reached: the `producer-blocked` probe used `if [ -f … ]; then …; fi`, and ssh runs it in aspen3's login shell, fish, which rejects it ("Missing end to balance this if statement", status 127). The other 15 cases passed. The run kept 34 evidence files, and the publication guard rejected none of them.

Commit `595645f0e39c611da9c6504e40b707b74e94b650` changes the probe to `test -f P || exit 3; head -c N -- P`, which was checked under fish on aspen3 and under POSIX sh. `quote` now refuses a backslash, because fish and POSIX sh read one differently inside single quotes. The runbook documents both limits.

Tests added: `direct_stream_saturation_reports_client_exit_before_listener_deadline`, `twohost::socket_tests::{two_host_socket_preflight_refuses_the_failed_run_layout, two_host_socket_preflight_admits_the_compact_runbook_layout, two_host_socket_preflight_refuses_an_overlong_remote_root, two_host_artifact_probe_reports_present_and_absent_without_compound_syntax}`, and a backslash refusal in `two_host_shell_quoting_keeps_paths_single_words`.

Rerun at the fixed commit: 16 of 16 passed. It followed the [runbook](../../../docs/direct-lan-streaming.md#two-host-mode-and-runbook) with britton-desktop as listener and parent and aspen3 as client, using the declared onix-core `aspen-direct-stream` rule; no `nft` rules were added. aspen3's eth0 still held the address in the settings, and the run held the shared `/tmp/aspen-qual-lock` on aspen3 from 19:39:19Z until it finished, then released it.

- Source: REV `595645f0e39c611da9c6504e40b707b74e94b650`. The test binary was built once on leviathan (`directlanstreams-0e171ab665b17040`) and has BLAKE3 `ebc483f3650bcd82fe4cbd1e86071b1077773cbed8af82e5add5e65fc49fd6c7`. The copies on leviathan, britton-desktop and aspen3 hash the same.
- Run id: `two-host-1795981160083-3249225`. Transport: `molten-iroh-direct-lan-stream-v1`, `direct-ip`, relay disabled, discovery disabled, explicit unicast bind, listener port 47923. Fresh keys were generated on each host.
- Listener (britton-desktop): EndpointId `e2dbe43645c7cd859a4010e9e7ea15847e8f07f29b7edc033d52876871fb4737`; host name, machine id, kernel and address digests are the same as in the first run.
- Client (aspen3): EndpointId `b1baa2a838f21b048cb843a878b85246cd4f15b2d54423b580e84d7f46315ad5`; host name, machine id, kernel and address digests are the same as in the first run.
- Cases (wall time in ms), all passed: positive (695), wrong-peer (414), stale (429), revoked (428), alpn (264), scope (342), over-bound (371), slow (677), disconnect (345), ack-loss (1205), restart (403), cancel (144), drain (173), concurrent (253), queue-saturation (724), crossed-context (0).
- queue-saturation: both sides ended `delivered`/`clean` on `direct-ip`. The client sent 4194304 bytes and received 492; the listener received 4194304 bytes and sent 492, in 469 ms on the listener side. Pause, the control probe's refusal and release all ran inside the unchanged 3000 ms idle and 16000 ms total bounds.
- Firewall counter: the declared rule went from 27 packets / 33156 bytes to 42 / 51576, a delta of +15 new-flow packets. That is the 13 flows of the first run plus the queue-saturation client and its control probe. Attempt b had raised the counter from 13 to 27.
- Evidence: [two-host-20261129c](evidence/two-host-20261129c/) holds 37 files (both manifests and every case, including queue-saturation). The publication guard scanned these files together with attempt b's, 71 in all, and rejected none.
- Cleanup: `~/aspen-two-host` (keys, settings, log, binary, closure list) was removed from both hosts, and the evidence stays only in the worktree.

Checks run on leviathan through `aremote` at the final source:

- `cargo test -p molten --test directlanstreams -- --test-threads=1`: 61 passed, 2 ignored.
- `cargo clippy --workspace --all-targets -- -D warnings`: clean.
- `cargo octet check --artifact-dir $CARGO_TARGET_DIR/octet-qs-<ts>`: Status clean, 0 findings. The worktree's synced `target` is a dangling symlink on leviathan, so `--artifact-dir target/octet` fails with `create artifact root … File exists` even though it reports 0 findings.

Locally: `cargo fmt --all -- --check`, `python3 scripts/ci-coverage.py --root . ignored-tests` (exit 0; no `#[ignore]` added), `scripts/check-doc-links.py` and `scripts/evidence-publication-guard.py` on the edited doc and the new evidence.

## Verification (2026-11-29, Kiln Cloud Hypervisor half)

Kiln's `kiln-migration-bridge` carried a Cloud Hypervisor v54.0.0 precopy migration from aspen1 to aspen3 over this profile on UDP 47923, through the same onix-core `aspen-direct-stream` rule. The [run manifest](evidence/kiln-ch-20261129/run-manifest.json) and every case are under [kiln-ch-20261129](evidence/kiln-ch-20261129/).

- Source: Kiln `e03ae5e0` plus the bridge repin to Molten `7d1cbbb9f08895742bd7b82598a4148010e99913`, since committed as Kiln `b46c8831` (main `7792a0d1`). The bridge lock keeps Iroh 1.1.0 and NOQ 1.2.0. The manifest names the bridge closure, the Cloud Hypervisor binary BLAKE3 and version, and the guest kernel and initrd BLAKE3.
- Same Aspen code: `git diff 7d1cbbb9f 595645f0e -- src crates Cargo.toml Cargo.lock flake.nix flake.lock` is empty, so this run and the two-host harness run above exercise the same direct-stream product code.
- Hosts: aspen1 (kernel 7.3.0) is the source and aspen3 (6.18.60) the target; both are Ryzen AI MAX+ 395 with microcode `0xb700037`. Their cpu0 CPUID dumps are byte-identical, which is a host observation, not KVM's supported set. aspen1's clock was 7.3 s behind with NTP unsynchronized.
- Positive: both bridges exited 0 with `delivered`, `clean` and `direct-ip`; 805,347,678 bytes went from source to target and 256 back; the destination was `Paused` and never resumed; each evidence file hashes to its `evidence_ref`, with distinct actual peers.
- Faults: cancellation, reset, revocation, idle bound, wrong peer and wrong VMM matched Kiln's table on the first pass.
  - Replay: the first attempt reused the evidence directory and tested its create-only guard instead; its files are kept and labelled so. The rerun, with the consumed state and a fresh evidence directory, refused on both sides with exit 2 (`denied`) and 0 bytes.
  - Backpressure: with seccomp on, the destination VMM was killed by its own filter (SIGSYS on `restart_syscall`) after SIGSTOP and SIGCONT, so a stopped Cloud Hypervisor v54 VMM cannot resume; that run is kept as a finding. The rerun with `--seccomp log` on the destination VMM only, disclosed in the manifest, delivered with both bridges exiting 0 and the destination `Paused`.
- Firewall: aspen3's rule counter rose from 0 to 8, one per run that reached the network; aspen1's stayed at 0 because the source binds an ephemeral port.
- Evidence: private keys and handoffs are left out and private addresses redacted; the evidence and outcome files are byte-identical to Kiln's copy. The publication guard scanned 555 files and rejected none.

Task 10 is complete: the two-host harness passed 16 of 16 at `595645f0e` and the Kiln bridge run passed its positive case and all nine fault cases. Neither run claims destination resume, placement, downtime, live migration, restore compatibility across the two kernels, relay, WAN or NAT behaviour, and the backpressure case ran with relaxed destination seccomp.
