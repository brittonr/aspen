# Guest-execution bundle import (2026-11-29)

Molten now imports ChaosControl guest-execution bundles as their own external evidence class. The importer is `conformance::guestbundle`, behind `molten test chaoscontrol import-guest`. The bundles are ChaosControl #19's retained three-guest cohort campaigns (ChaosControl `main` `2fc7bb08`, archive `2026-11-29-add-molten-bounded-cohort`). The instrumentation importer is unchanged and still denies the guest-execution class.

## Inputs

Each import reads two kinds of input:

- the signed bundle directory that `guest-execution-bundle export` wrote, from `--bundle-root`;
- the inputs supplied apart from the bundle, from `--source-root`.

The supplied inputs are:

- **Policy.** One [policy](guest-import-20261129/policies/) per campaign, schema `molten.chaoscontrol-expected-guest-execution.v1`. It names:
  - producer: ChaosControl `2fc7bb080911c0c3704cf2db8a517418a993514b`, tool `guest-execution-bundle`. The tool revision is an operator record that the bundle does not bind: `1a5629b3` for batch `z1`, and `4e5421ea` for the earlier `x1`, `xm`, `f1` and replay runs.
  - the campaign id and the disposable `ssh-ed25519` campaign key. The key is the one in the campaign's retained trust record. `trust-retire` deleted the secret, and no other copy of the public key exists.
  - the protocol and workload profiles from the campaign's cohort input, and the boundary ref;
  - seed 42 and the fault-schedule digest;
  - the expected verdict from ChaosControl #19's expectation table, and the replay class.
- **Closure.** The expected closure is chosen by campaign from #19's image table, never from the bundle's sources. The importer then requires every guest source to name that closure.

  | Campaigns | Image | Manifest | Executable |
  | --- | --- | --- | --- |
  | `z1-*` except `z1-q-*` | R2 (Aspen `c7648afb3`) | `blake3:8fc3a5e714943e94d57abc70797786760b19c6d41419a7e26ecbf57b1cd3b8aa` | `blake3:f0ee134721ec34ec71237ea6cf640f1f42a06069fffe6897e87b9f877ebcdd65` |
  | `z1-q-*` | Q2 mutant | `blake3:33e7e627a29d2e5a1874eff9b84e9f007b0340248f99041595a43b7d2d68e5b6` | `blake3:28626f13374f12ff1857cbee488ff345a4a333d8d6152654b8be3abd2d9a5ab0` |
  | `xm-*`, `replay-xm-*` | M mutant | `blake3:1580d9e781b0b457d91fa85c96f0d2102d6df24686e4d2fb13b9736283cf8fe9` | `blake3:d8b940c1769b1c7e6cec0bc61bc759b0ea4201d12513f6610418ca1a8e0b2087` |
  | `x1-*` | R (Aspen `6ee37bbf5`) | `blake3:c45d7d77efdf2fdf50b2ef7a284202f3bb130680e331fb4f2e9336f98cbf4af8` | `blake3:091b4c90297154ea5246d6ead3ab2a94df7ac7787d3ed5bf6e10a1c9300aa8d8` |
  | `f1-*`, `replay-f1-*` | Aspen `d882c6625` | `blake3:26cf96726431ad2f340c770476a516606ade8e8ee1dad95e018d3511b8ce44db` | `blake3:0631e5f572bc29ddec31eb467b848b4ae1add18c0de48e6060fc22b86381f416` |

  Each closure's `manifest.json`, `manifest.sig` and `signing-key.pub` come from its store path.
- **Trust.** The campaign trust record and its signature.
- **Replay verdict.** For a replay, ChaosControl's `replay-verdict.json`. The original execution ref comes from the original campaign's bundle, and the expected class is `snapshot_backed_reproduced`.

## Command

The commands ran on the campaign host, on this branch with `chaoscontrol-conformance` (debug build):

```sh
molten test chaoscontrol import-guest --source-root SRC/<run> --expected expected.json \
  --closure-manifest manifest.json --closure-signature manifest.sig --closure-public-key signing-key.pub \
  --trust trust.json --trust-signature trust.json.sig [--replay-verdict replay-verdict.json] \
  --bundle-root chaos-cohort-runs/<run>/bundle --ledger LEDGER
molten test chaoscontrol status --ledger LEDGER --receipt-ref <receipt>
```

The full output is [import.log](guest-import-20261129/import.log) (BLAKE3 `679b50d5f4c0ed8c865f0ca8a3ff59a2a921010b1cfc60240debdc296f797fda`).

## Receipts

Every import exited 0. `status` then reran the admission from each receipt's retained inputs, exited 0 and reproduced the status. Each receipt records `authority: false`.

| Run | Closure | Verdict | Replay class | Execution ref | Receipt |
| --- | --- | --- | --- | --- | --- |
| `z1-ctl-n-085624` | R2 | pass | not-replayed | `blake3:53d869b3c31130fe352888dac4727e2326bc162abaf48abeb0cde3ed2e4e683b` | `blake3:c3460b21711ee2ff88bdd9afee42a29f46020fd3481eb0b98bc3e6620a62046d` |
| `z1-ctl-s-085646` | R2 | pass | not-replayed | `blake3:77f23d2bcffae79b8de7bd3c4dffcee43fc8c85d83bf7108e66aa31d6558a451` | `blake3:ffe5f298259771d20d39a5f7085884f6253836ab305d4029fa5c5c9468acf0b0` |
| `z1-partition-heal-a-085645` | R2 | pass | not-replayed | `blake3:ba8e10c43f9400238f4e9815a82798d4b78952a46ff1e8e1cf3debf12a67e72d` | `blake3:470d04e6064fa1fc36fac80e9238c4cafa4ac6476fd0f64bef7afb55fb0f5420` |
| `z1-partition-heal-b-085658` | R2 | pass | not-replayed | `blake3:a8995d6ffc91086daceb6f13c81d054df71a8c66a952ae09965e71dace834ee4` | `blake3:96d73e897d50864c12bb6ac32e5872d8ea79d4d3423d0525c0d854a0cd04d36f` |
| `z1-process-restart-085740` | R2 | pass | not-replayed | `blake3:d1ce16359a41ac520722d768dc9edac1affbaed8e1b40010c10ac20d106157ab` | `blake3:504897e0caed0f9e808292f3ecfba2cd691c073af18a50d5e2fdbae3ded0fdec` |
| `z1-restart-after-apply-085757` | R2 | pass | not-replayed | `blake3:159cfcfca60349b0fae7aa05471adf2c458496d0a09e6841c1f4e0ca2bd7b6d3` | `blake3:16555e761f7e67dbe7c0e69d799057e4dad88d012ac1bf3b7cd65cb78331cdc2` |
| `z1-flush-085836` | R2 | pass | not-replayed | `blake3:eaa75e9c2d0eefbc7f90780ecdaa45c4e9d743328164f99c76a640ab1fe9ded8` | `blake3:1027de8cad9d36d4e23a3d256d616c15a668f8e63364fc20660efd3e27c91f76` |
| `z1-lie-085915` | R2 | fail | not-replayed | `blake3:07bf2d3d9e97385fbdbbec2133a3146dd9648fe018564c34519f7f36dd3ac19a` | `blake3:048cb1ea46ce7490532a9edbfe7695362950559624eab451627e372701550175` |
| `z1-q-restart-after-apply-a-085935` | Q2 | fail | not-replayed | `blake3:67153291250544d777aadcf211dda92d561cc4b11edb5eb47108a05de5626267` | `blake3:899870953171cba0be7a47d65e27913448f783303202a0d6f9a197f9c7c80174` |
| `z1-q-restart-after-apply-b-090136` | Q2 | fail | not-replayed | `blake3:b47ca67cdaf3068cc73fdbc166832df46511044d3a55ce6e2a0a668e38ec52bb` | `blake3:0fc5186ab26d12ac8b089828943e19b22304c8fb3621b339b7624a2ca74eca08` |
| `xm-flush-a-070555` | M | fail | not-replayed | `blake3:8690bb3876018c59a220599b38e8244c824fe1753cd753435da310b72642b39e` | `blake3:c37d7b8476dca79fce7ec8db72deaeecef5b544cfa7eaa813f23a04129a4eb37` |
| `xm-flush-b-070612` | M | fail | not-replayed | `blake3:0a8bf6edcf3d81e2233a2a1047b35c630058b69140941ac49703a8a18bd2dfc6` | `blake3:ca1633f4badf48d72cbb92f36dba3ecbcbdeb073d7af9b1448cfeb55f5df7ef4` |
| `x1-flush-070638` | R | pass | not-replayed | `blake3:174278ff514be871f5d0b7943cd3c1412d8679581beb4ca001acdaf333d6b652` | `blake3:b027a18ba1eeba6f24d55f67f9c8f4c664599952ecbb81376186a99b731893a2` |
| `f1-lie-062145` | `d882c6625` | fail | not-replayed | `blake3:9fca08470b1c1fdbd512e763e4307d6efe4dc7841102b6a1a9ccceb46cde9754` | `blake3:405a82c66a00d39cb904aa9ec9d9e0be7cc5c17de894436f9393c169c9f48dfe` |
| `replay-xm-flush-a-2` | M | fail | `snapshot_backed_reproduced` of `8690bb38…` | `blake3:2cd210de3038a7cfdddefd2311e5b908c155034cf843a972e62605b5164ee29a` | `blake3:132af674bfc40ee7b45901313b76d9dcf64094739b989fd13c3c9cc409ae9deb` |
| `replay-xm-flush-a-3` | M | fail | `snapshot_backed_reproduced` of `8690bb38…` | `blake3:4742d1d403c11b7cb73997f586db60428ec257a08af1e96a0fba0dc37a8bdd35` | `blake3:2922f59cbeb8a83f07718e4925fe09579b48f606d6ceec8bbbcf0b8d65ca1fb9` |
| `replay-f1-lie` | `d882c6625` | fail | `snapshot_backed_reproduced` of `9fca0847…` | `blake3:e31adbe2a2feb949cd5e5fbf68699efc1091e4cff9d3feec3fb2cb4c41ad2fca` | `blake3:10943672d5cdabae5af7a36012c9e62d66db6f8a09f5412141d8a2ffd934a78a` |

The table covers:

- the ten `z1` campaigns with a pass or fail verdict;
- the `xm`, `x1` and `f1` findings;
- the three reproduced replays.

Every `fail` row is a retained negative control or finding. In each, both the producer oracle and Molten's own chain rules report a re-exported command below the replica's highest index. Some campaigns have no guest-execution bundle to import:

- `z1-partition-no-heal-085719`, `z1-process-kill-085817` and `z1-crash-no-reboot-085855` are `incomplete`;
- `replay-xm-flush-a` was `snapshot_backed_not_reproduced`, and its export failed.

Their `export.txt` records the intake error.

Real negative: the policy names the R2 closure for the Q2 bundle `z1-q-restart-after-apply-a-085935`. The import exits 1 with `chaoscontrol-evidence-denied:consumer` and creates no ledger.

## Committed fixture

`tests/fixtures/chaoscontrol-guest/z1-process-restart-085740/` holds byte-exact copies of that campaign's bundle files:

- `bundle.json` and its signature;
- the trust record and its signature;
- `sources.json`;
- the five interpreted run members, 48 KB in all.

It also holds the policy above. `closures/{r2,q2}/` holds both closures' signed manifests.

The bundle's signature-bound artifacts are not committed: kernel, initrd, disk image, serial logs and setup snapshot, about 1.2 GB. Molten does not re-measure them, so the fixture needs only their signed digests. `bundle.json` keeps its producer-written absolute `initrd` location, because the bytes are signed. That field is only a location and is not identity.

The pure core reproduces the real receipt `blake3:504897e0…` from the fixture. The `derived` unit tests re-sign the fixture under a test campaign key after each change. From it they derive:

- a snapshot-backed replay;
- the fsync-lie re-export shape;
- the coherent forgeries behind each typed denial.

The retained replay and failing bundles are not committed. With their fault-outcome logs, each is about 0.5 MB.

## Non-claims

- One bounded campaign per receipt, under a disposable campaign key, with no operator trust root. The signature proves only that the retained campaign key signed these bytes.
- Molten re-measures the run-config, observations, drains, fault schedule and fault outcomes. The kernel, initrd, disk image, serial logs and setup snapshot are signature-bound only; ChaosControl's verifier re-measured them.
- The replay class is ChaosControl's `replay-verdict`, rechecked against every fact the signed replay bundle binds. Molten does not compare the original and replayed observations itself.
- Repeatability is not claimed: one of the three `xm-flush-a` replays did not reproduce.
- No KVM campaign ran message loss, reorder, quorum loss, leader crash or snapshot catch-up.
- Partition has no failing negative control.
- Not established: authority, policy, security, Byzantine tolerance, production SLOs, deployment, release eligibility, physical power-loss durability, SMP determinism, or consensus correctness beyond the tested prefix property.
