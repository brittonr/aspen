# Tasks

- [x] [serial] Implement bounded deterministic receive gate and private GatedInbound with compile-fail coverage. r[molten.fabric_transport.receive_gate]
- [x] [serial] Add explicit direct profile and exact actual-peer/protocol/role/generation/operation admission. r[molten.fabric_transport.direct_lan]
- [x] [serial] Implement fixed-memory protected-socket streaming with lifecycle/uncertainty and no replay. r[molten.fabric_transport.direct_stream_bounds]
- [x] [serial] Author real same-host separate-process denial/fault/cleanup qualification tests. r[molten.fabric_transport.direct_lan] r[molten.fabric_transport.receive_gate] r[molten.fabric_transport.direct_stream_bounds]
- [x] [serial] Document selected consumer/runtime handoff and external qualification prerequisites. r[molten.fabric_transport.direct_lan] r[molten.fabric_transport.direct_stream_bounds]
- [x] [serial] Parent runs focused tests, source gates and strict lifecycle validation after integration. r[molten.fabric_transport.direct_lan] r[molten.fabric_transport.receive_gate] r[molten.fabric_transport.direct_stream_bounds]
- [x] [serial] Qualify cancellation, deadline and dropped-future boundaries with independently observed protected effects, cleanup and replay fencing; repair any incorrect non-delivery classification. r[molten.fabric_transport.direct_stream_bounds]
- [ ] [serial] Execute actual two-host and exact Kiln/Cloud Hypervisor qualification when target/cohort is supplied. r[molten.fabric_transport.direct_stream_bounds]

The repaired parent selection passed 15 direct-stream cases and nine workspace controls. The [earlier complete workspace execution](../../../evidence/integrated-cutover-2026-11-16/earlier-checks.json) and [final ordered source checks](../../../evidence/integrated-cutover-2026-11-16/checks.json) retain their distinct stages, including the earlier failed and later repaired Clippy result. No two-host/Kiln/Cloud Hypervisor execution is asserted; that final task stays open.

The cancellation review on issue #15 reproduced a false `NotDelivered` after a protected open wrote to its peer and was then cancelled ([before-fix observation](evidence/cancellation-20261117/reproduction.json)). The operation now marks entry into `open` before awaiting it. The 2026-11-17 parent run passed 44 direct-stream tests, 25 transport library tests including the registered-request drop test, the protected-port doc test, Clippy and a clean Octet workspace check; its [retained barrier observations](evidence/cancellation-20261117/checks.json) are same-host loopback evidence only.

## Verification (2026-11-29, two-host harness)

Task 10 stays open: the two-host harness exists, but no two-host run has executed and the Kiln bridge and Cloud Hypervisor run are not started. The harness is the ignored `direct_stream_two_host_qualification` in `tests/directlanstreams.rs` (inventory category `two-host-lan`, environment-blocked), selected only by `MOLTEN_DIRECT_STREAM_TWO_HOST` settings; same-host cases are unchanged. It writes `run-manifest.preserves`/`.txt` into `evidence/two-host-<date>/`. The runbook for britton-desktop and aspen3 is in [docs/direct-lan-streaming.md](../../../docs/direct-lan-streaming.md#two-host-mode-and-runbook), which also replaces the stale Kiln Iroh 0.95.1 text (Kiln now pins 1.1.0; Aspen still locks 1.0.0).

Checks run on leviathan through `aremote`/`anix`:

- `cargo test -p molten --test directlanstreams -- --test-threads=1`: 56 passed, 2 ignored (`direct_stream_child_role`, `direct_stream_two_host_qualification`); includes ten new positive/negative `twohost::tests`.
- `cargo clippy --workspace --all-targets -- -D warnings`: clean.
- `cargo test -p molten-core --doc`: 12 passed; `cargo test -p molten --doc`: 1 passed; `cargo test -p molten-core fabric_transport::receive`: 5 passed; `cargo test -p molten --lib fabric_transport`: 33 passed.
- `cargo octet check --artifact-dir target/octet`: Status clean, 0 findings.
- `MOLTEN_ROOT=$PWD scripts/no-std-kernel-plans.sh --check`: passed.
- `nix build .#checks.x86_64-linux.ci-coverage-audit`: passed (41 script tests, ignored-test audit clean).

Locally: `cargo fmt --all -- --check`, `python3 scripts/test_ci_coverage.py` (41 OK), `python3 scripts/ci-coverage.py --root . ignored-tests`, `scripts/evidence-publication-guard.py` and `scripts/check-doc-links.py` on the edited docs, and strict `cairn validate`.
