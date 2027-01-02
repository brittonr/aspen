use super::super::*;

/// Fields of the claimed-pass fixture layout; a record carrying either is never shard evidence.
pub(in super::super) const OBSOLETE_SHARD_FIELDS: [&str; 2] = ["claimed-decision", "scenario-fixture"];
pub(in super::super) const SHARD_RUN_SHARD_INDEX: usize = 3;
pub(in super::super) const SHARD_RUN_TOPOLOGY_INDEX: usize = 5;
pub(in super::super) const SHARD_RUN_SCOPE_INDEX: usize = 7;
pub(in super::super) const SHARD_RUN_OBSERVATIONS_INDEX: usize = 9;
pub(in super::super) const SHARD_RUN_TRANSPORT_INDEX: usize = 10;
pub(in super::super) const SHARD_RUN_UNAVAILABLE_INDEX: usize = 13;
pub(in super::super) const SHARD_RUN_DIAGNOSTICS_INDEX: usize = 14;
pub(in super::super) const SHARD_RUN_CHECKS_INDEX: usize = 16;
pub(in super::super) const SHARD_RUN_DERIVATION_INDEX: usize = 17;
pub(in super::super) const NODE_OBSERVATION_ARITY: usize = 7;

pub(in super::super) struct ParsedShardRun {
    pub(in super::super) shard_ref: String,
    pub(in super::super) shard_id: String,
    pub(in super::super) decision: String,
    pub(in super::super) topology_ref: String,
    pub(in super::super) evidence_scope: String,
    pub(in super::super) unavailable: bool,
}

/// A shard receipt the aggregate admitted, or the typed reason it denied one.
#[octet::sealed_enum]
pub(in super::super) enum ShardAdmission {
    Admitted(ParsedShardRun),
    Denied(String),
}

// r[impl molten.evidence_gates.vm_shard_derived_decision_only]
// r[impl molten.testing.vm_shard_scope.aggregate_scope_denial]
/// Admits only the complete derived `shard-run.v2` layout whose derivation ref and checks recompute
/// from its own fields and whose decision is consistent with its observations. Legacy claimed-pass
/// shards, fixture values and records carrying obsolete fields are denied.
pub(in super::super) fn admit_shard_run(value: &IoValue) -> Result<ShardAdmission> {
    let shard_ref = crate::codec::canonical_hash(value)?;
    let Some(record) = value.collect_simple_record("nixos-vm-shard-run-v1", None) else {
        return Ok(ShardAdmission::Denied(format!("vm-aggregate-not-a-shard-run:{shard_ref}")));
    };
    let raw = record.fields_iter().cloned().collect::<Vec<_>>();
    let fields = raw.iter().map(value_to_iovalue).collect::<Vec<_>>();
    if let Some(field) = fields.iter().find_map(obsolete_field_label) {
        return Ok(ShardAdmission::Denied(format!("vm-aggregate-obsolete-shard-field:{field}:{shard_ref}")));
    }
    let schema = raw.first().and_then(|schema| required_string(schema, "VM shard schema").ok());
    if fields.len() == LEGACY_SHARD_RUN_ARITY
        || schema.as_deref() == Some(super::super::super::NIXOS_VM_LEGACY_SHARD_RUN_SCHEMA)
    {
        return Ok(ShardAdmission::Denied(format!("vm-aggregate-legacy-shard-layout:{shard_ref}")));
    }
    if !is_layout_complete(&fields, schema.as_deref()) {
        return Ok(ShardAdmission::Denied(format!("vm-aggregate-shard-layout-invalid:{shard_ref}")));
    }
    let Ok(shard) = parse_derived_shard(&raw, shard_ref.clone()) else {
        return Ok(ShardAdmission::Denied(format!("vm-aggregate-shard-layout-invalid:{shard_ref}")));
    };
    let recomputed = shard_derivation_ref(&fields[..SHARD_RUN_DERIVATION_INDEX])?;
    let declared =
        required_record_string(&raw[SHARD_RUN_DERIVATION_INDEX], "derivation", FieldCtx("VM shard derivation"))?;
    if recomputed != declared {
        return Ok(ShardAdmission::Denied(format!("vm-aggregate-shard-derivation-mismatch:{shard_ref}")));
    }
    if !is_shard_consistent(&raw, &fields, &shard)? {
        return Ok(ShardAdmission::Denied(format!("vm-aggregate-shard-inconsistent:{shard_ref}")));
    }
    debug_assert_eq!(recomputed, declared);
    debug_assert_eq!(fields.len(), SHARD_RUN_ARITY);
    Ok(ShardAdmission::Admitted(shard))
}

pub(in super::super) fn is_layout_complete(fields: &[IoValue], schema: Option<&str>) -> bool {
    fields.len() == SHARD_RUN_ARITY
        && schema == Some(super::super::super::NIXOS_VM_SHARD_RUN_SCHEMA)
        && fields[1..]
            .iter()
            .zip(SHARD_RUN_FIELD_LABELS)
            .all(|(field, label)| field.collect_simple_record(label, Some(1)).is_some())
}

pub(in super::super) fn obsolete_field_label(field: &IoValue) -> Option<&'static str> {
    OBSOLETE_SHARD_FIELDS.into_iter().find(|label| field.collect_simple_record(label, None).is_some())
}

pub(in super::super) fn parse_derived_shard(fields: &[Value<IoValue>], shard_ref: String) -> Result<ParsedShardRun> {
    let is_unavailable =
        simple_field_record(&fields[SHARD_RUN_UNAVAILABLE_INDEX], "unavailable", FieldCtx("VM shard unavailable"))?[0]
            .as_boolean()
            .ok_or_else(|| Failure::invalid_harness("VM shard unavailable must be a boolean"))?;
    debug_assert_eq!(fields.len(), SHARD_RUN_ARITY);
    debug_assert!(!shard_ref.is_empty());
    Ok(ParsedShardRun {
        shard_ref,
        shard_id: required_record_string(&fields[SHARD_RUN_SHARD_INDEX], "shard", FieldCtx("VM shard id"))?,
        decision: required_record_string(&fields[SHARD_RUN_DECISION_INDEX], "decision", FieldCtx("VM shard decision"))?,
        topology_ref: required_record_ref(
            &fields[SHARD_RUN_TOPOLOGY_INDEX],
            "topology",
            FieldCtx("VM shard topology"),
        )?,
        evidence_scope: required_record_string(
            &fields[SHARD_RUN_SCOPE_INDEX],
            "evidence-scope",
            FieldCtx("VM shard scope"),
        )?,
        unavailable: is_unavailable,
    })
}

/// Checks recompute from the shard's fields, a pass has no diagnostics and is executable,
/// observations never share a node id or receipt, and a multi-node pass binds a transport pair.
pub(in super::super) fn is_shard_consistent(
    raw: &[Value<IoValue>],
    fields: &[IoValue],
    shard: &ParsedShardRun,
) -> Result<bool> {
    let observations =
        required_sequence_record(&raw[SHARD_RUN_OBSERVATIONS_INDEX], "node-observations", FieldCtx("shard"))?;
    let transport =
        required_ref_sequence_record(&raw[SHARD_RUN_TRANSPORT_INDEX], "transport", FieldCtx("shard transport"))?;
    let diagnostics = required_string_sequence_record(
        &raw[SHARD_RUN_DIAGNOSTICS_INDEX],
        "diagnostics",
        FieldCtx("shard diagnostics"),
    )?;
    let checks = shard_checks_value(&ShardCheckFacts {
        evidence_scope: &shard.evidence_scope,
        unavailable: shard.unavailable,
        observation_count: observations.len(),
        transport_count: transport.len(),
    });
    if checks != fields[SHARD_RUN_CHECKS_INDEX] {
        return Ok(false);
    }
    if shard.decision != "pass" {
        return Ok(shard.decision == "deny" && !diagnostics.is_empty());
    }
    let is_pass_shape = diagnostics.is_empty()
        && shard.evidence_scope == super::super::super::NIXOS_VM_SCOPE_EXECUTABLE_VM
        && !shard.unavailable
        && !observations.is_empty()
        && (observations.len() < 2 || transport.len() == CROSS_NODE_TRANSPORT_RECEIPTS);
    debug_assert_eq!(checks, fields[SHARD_RUN_CHECKS_INDEX]);
    debug_assert_eq!(shard.decision, "pass");
    Ok(is_pass_shape && are_observations_distinct(&observations)?)
}

pub(in super::super) fn are_observations_distinct(observations: &[Value<IoValue>]) -> Result<bool> {
    let mut seen = OrderedSet::new();
    for observation in observations {
        let observation = value_to_iovalue(observation);
        let fields = simple_record(&observation, "node-observation", NODE_OBSERVATION_ARITY)?;
        for value in fields.fields_iter() {
            let text = required_string(value, "node observation")?;
            if text == UNOBSERVED_NODE_IDENTITY {
                return Ok(false);
            }
            // The node name is field 0; every later field is an identity or receipt that one node owns.
            if !seen.insert(text) {
                return Ok(false);
            }
        }
    }
    Ok(true)
}
