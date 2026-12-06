# Fabric authority guidance dispositions

| Claim in `docs/fabric-port-ownership.md` | Disposition | Executable owner or why text remains |
|---|---|---|
| Port inventory: trait owner, names, parameters, typed output and failures | Restates types | `src/fabric_membership/ports.rs`, `src/fabric_time/ports.rs`, `src/fabric_transport/ports.rs`, `src/fabric_durability/ports.rs`. This evidence does not require preloading the inventory. Keep the searchable reference for cross-port navigation. |
| Pure policy cannot construct adapters; adapters own mechanisms, not policy | Mechanical for listed dependency forms; judgment for intent | `checks.fabric-port-boundaries` rejects the named source shapes. Whether a new function is policy, or which shell owns an effect, needs architectural review. |
| Denial must precede persistence and lifecycle; effect starts after intent | Mechanical | `execute_assignment_command` and `assignment_shell_records_intent_before_effect_and_surfaces_uncertainty`; denied authority leaves intent and lifecycle traces empty. |
| External effect failure remains uncertain; definite refusal is not an attempted effect | Mechanical with a known hole | The lifecycle port carries `effect_may_have_happened`, and durable reopen tests prove a pending role intent does not replay. The registered experiment plants locally executed transitions to catch commit-stage false-positive effect claims. |
| Exact-intent reconciliation, authorized quarantine, successor fencing | Mechanical | The persistence codec owns intent/proof matching, and `src/fabric_membership/parts/tests/p003/body.rs` and `p004/body.rs` exercise refusal cases. Keep semantic descriptions for reviewing new proofs; string identity alone is not authority. |
| Named reliability commands, wire fields and selection bounds | Restates types and CLI; mechanical validation | Reliability CLI parsers and typed request/selection validators own these facts. Example invocations are reference material, not default instructions. |
| No implicit write retries and no readiness before actual endpoint admission | Mechanical for existing protocol; judgment for operational inference | Runtime/client denial and uncertainty types are executable; reviewers must reject evidence from a local fixture as proof of live readiness. |
| Live cohort fault procedures and qualification/non-claims | Judgment plus executable deployment inputs | Campaign selections and validators admit supported runs; no static source check can decide whether external evidence justifies a deployment. Keep these as on-demand operator guidance. |

Classification covers the authority slice exercised by the second experiment; it does not certify the full operational manual. Nothing in an experiment transcript changes deployment authority.
