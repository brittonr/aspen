# Remaining dependency audit findings

The 2026-11-19 remediation refreshed every registry crate whose advisory had a
semver-compatible fix and took the default closure's reachable vulnerabilities
from 38 to 4
([record](../.cairn/archive/2026-11-19-remediate-default-closure-advisories/evidence/advisory-remediation-2026-11-19.json)).
The syndicate chain landed at `f3f52f753`, removing `tracing-subscriber@0.2.25`.
The [current default Linux audit observation](../evidence/dependency-audit-default-2026-11-21/observation.json)
evaluated 740 packages at RustSec `4ef2df8e806a65e2f1ecc14f56f51249062b23d6`.
It still denies: 155 findings, including 22 advisory records and three
reachable vulnerabilities. The observation records every finding and the
passing prerequisite and planted-advisory fixture checks. It grants no exception.

## Advisories that need an upstream move

| Finding | Owner | Why it cannot move here |
| --- | --- | --- |
| `rsa@0.9.10` (`>=0.10.0`) | basalt | basalt pins `rsa = "=0.9.10"` and `jsonwebtoken = "=11.0.0"`; jsonwebtoken 11 requires rsa 0.9, so rsa 0.10 needs a jsonwebtoken release that accepts it |
| `crypto-bigint@0.5.5` (`>=0.7.6`) | basalt | reaches the closure through `jsonwebtoken -> p256 -> elliptic-curve`; same pin |
| `imbl-sized-chunks@0.1.3` (`>=0.2.0`) | Nickel pin | `nickel-lang-vector` selects 0.1; 0.2 is semver-breaking and lives in the pinned Nickel source |

The `rsa` advisory describes a timing side channel on RSA decryption with a
private key. Basalt's only `rsa` runtime path is `jsonwebtoken` RS256
verification against a public JWKS (`basalt/src/oidc_exchange/core.rs`), so the
advisory's attack path is not exercised. That scoping does not fix the pinned
version and is not a claim that RSA decryption would be safe here.

No `[[advisory-exception]]` is added. An exception requires owner, review and a
90-day expiry; these three vulnerability records are blocked upstream work, and an exception would
convert a known mismatch into silent acceptance. A vendored `[patch]` inside
this workspace is not a substitute either: it would diverge from the pinned
identities the release evidence binds.

## Package-evidence findings

| Finding | Count | Meaning | Closure |
| --- | ---: | --- | --- |
| `unavailable-notices` | 85 | the crate source ships no file starting `LICENSE`, `NOTICE`, `COPYING`, `COPYRIGHT` or `AUTHORS` and declares no `license-file`; the audit retains only local bytes | an upstream release that ships the text |
| `unavailable-license` | 38 | the package declares no valid SPDX expression; a `license-file` alone is not an expression | an upstream SPDX expression |
| `license-policy` | 5 | the declared SPDX expression is outside `allowed_licenses` in the audit policy | a reviewed license choice or an upstream relicense |
| `source-policy` | 5 | a resolved source is outside the audit source policy | confirm exact source acquisition and apply a reviewed source policy |

The audit tool has no exception path for notice or SPDX findings, by design:
accepting a package without its license text would make the retained notice
bytes a false claim. Closing these classes needs either upstream evidence or a
new reviewed acceptance rule with its own requirement, owner and expiry.

## The pilot's Wasmtime cohort (Retired)

The archived Wasmtime 33.0.0 `component-rpc` / `component-rpc-telemetry` pilot
(`wasmtime-rpc`, `wasmtime-wasi-rpc`, `wrpc-runtime-wasmtime`, `wrpc-transport`,
`src/componentrpc/`, `tests/componentrpc.rs`, `config/component-rpc/`) has been retired
and removed from the workspace. `Cargo.lock` now carries a single Wasmtime 49.0.5 +
Cranelift 0.136.5 stack with zero Wasmtime 33 packages; requesting `--features component-rpc`
fails explicitly in Cargo, and selecting any retired Wasmtime 33 profile identifier fails
closed in `molten-wasm-policy-core`. Historical evidence remains untouched under
`.cairn/archive/2026-11-18-pilot-wrpc-component-transport/`.

In the same Phase 1 deduplication pass, the unused `iroh-docs 0.101.0` dependency (and its
duplicate `redb 3.1.3` transitive edge) was removed from `Cargo.toml`, and `iroh` was
upgraded from `1.1.0` to `1.5.0` alongside `iroh-blobs 0.105.0`, `iroh-gossip 0.102.0`,
`iroh-metrics 1.0.3`, `iroh-relay 1.6.0`, and `n0-dns-resolver 0.1.2` (dropping
`hickory-resolver`, keeping `rustls 0.23.46 >= 0.23.46`, and avoiding the affected
`iroh-relay 1.4.2` window; `iroh-gossip 0.103.0` awaits `choregraph-nickel` relaxing its
exact `serde = "=1.0.228"` pin). Remaining `redb` 2.6.3 (`verified-logic` in Basalt) and
`redb` 3.1.3 (`durable-authority-state-redb`) edges await their tracked upstream 4.x
upgrades.

## Upstream ownership

None of the three fixing crates is owned here: `rsa` arrives through
`secretspec 0.17.0`, `crypto-bigint` through `k256 0.13.4`, and `imbl-sized-chunks`
through the pinned Nickel source. The one owned move — Basalt replacing `jsonwebtoken`
with a `ring` RS256 verifier — is recorded in
[upstream ownership](dependency-audit-upstream-ownership.md), together with why
adopting that revision does not change this audit yet.

## Reopening

Reopen the advisory rows when the Basalt-related closure can move RSA and k256,
or when the pinned Nickel source moves `nickel-lang-vector` to imbl 0.2.
Reopen the evidence rows when an upstream
publishes the missing license text, or when a reviewed SPDX-only acceptance rule
is proposed with its own requirement and expiry. Reopen the cohort row only
through a pilot retirement or re-qualification change.
