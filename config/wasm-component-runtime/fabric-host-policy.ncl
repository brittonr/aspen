# Basalt/UCAN policy contracts for the six closed `aspen:fabric@1.0.0` capability
# interfaces admitted under `molten.wasm.component.fabric.v1`.
# Leaves `host-policy.json` (for inactive `molten.wasm.component.effects.v1`) untouched.
{
  schema_version = "ucan-nickel-contracts.policy.v1",
  contracts = {
    "fabric-dataspace" = {
      id = "fabric-dataspace",
      description = "Bounded federated dataspace assertions, retractions, and queries for aspen:fabric@1.0.0.",
      resource_prefixes = ["molten://dataspace/"],
      abilities = ["dataspace/assert", "dataspace/retract", "dataspace/query"],
    },
    "fabric-actor" = {
      id = "fabric-actor",
      description = "Bounded cluster actor send, timed call, and self-id for aspen:fabric@1.0.0.",
      resource_prefixes = ["molten://actor/"],
      abilities = ["actor/send", "actor/call", "actor/self-id"],
    },
    "fabric-state" = {
      id = "fabric-state",
      description = "Bounded Prolly/checkpointed state reads, writes, deletes, and root queries for aspen:fabric@1.0.0.",
      resource_prefixes = ["molten://state/"],
      abilities = ["state/get", "state/put", "state/delete", "state/checkpoint-root"],
    },
    "fabric-blob" = {
      id = "fabric-blob",
      description = "Bounded durable content-addressed blob reads, writes, and presence checks for aspen:fabric@1.0.0.",
      resource_prefixes = ["molten://blob/"],
      abilities = ["blob/get", "blob/put", "blob/has"],
    },
    "fabric-time" = {
      id = "fabric-time",
      description = "Bounded deterministic logical clock and timer scheduling for aspen:fabric@1.0.0.",
      resource_prefixes = ["molten://time/"],
      abilities = ["time/logical-now", "time/schedule-timer", "time/cancel-timer"],
    },
    "fabric-telemetry" = {
      id = "fabric-telemetry",
      description = "Bounded diagnostic-only redacted telemetry emission for aspen:fabric@1.0.0.",
      resource_prefixes = ["molten://telemetry/"],
      abilities = ["telemetry/emit"],
    },
  },
  backends = {},
}
