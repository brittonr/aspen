//! Receipt summaries for bundles, gates, applies, sends, and state.

#[octet::sealed_enum]
enum FieldSpec {
    Str(usize, &'static str),
    OptStr(usize, &'static str),
    SeqLen(usize, &'static str),
    Ratio(usize, &'static str, usize, &'static str),
}

struct SummarySpec {
    label: &'static str,
    arities: &'static [usize],
    schema: Option<(&'static str, &'static str)>,
    prefix: &'static str,
    fields: &'static [(&'static str, FieldSpec)],
}

const fn schema_spec(
    label: &'static str,
    arities: &'static [usize],
    schema: (&'static str, &'static str),
    prefix: &'static str,
    fields: &'static [(&'static str, FieldSpec)],
) -> SummarySpec {
    SummarySpec {
        label,
        arities,
        schema: Some(schema),
        prefix,
        fields,
    }
}

const fn plain_spec(
    label: &'static str,
    arities: &'static [usize],
    prefix: &'static str,
    fields: &'static [(&'static str, FieldSpec)],
) -> SummarySpec {
    SummarySpec {
        label,
        arities,
        schema: None,
        prefix,
        fields,
    }
}

const BUNDLE_SPECS: &[SummarySpec] = &[
    schema_spec(
        "node-control-live-workflow-bundle-v1",
        &[10],
        (crate::codec::NODE_CONTROL_LIVE_WORKFLOW_BUNDLE_SCHEMA, "node control live workflow bundle"),
        "node control live workflow bundle",
        &[
            ("ticket", FieldSpec::Str(5, "ticket-ref")),
            ("admission", FieldSpec::Str(6, "peer-admission-ref")),
            ("grant", FieldSpec::Str(7, "authority-grant-ref")),
            ("receipts", FieldSpec::SeqLen(8, "receipt-refs")),
        ],
    ),
    schema_spec(
        "node-control-live-workflow-bundle-export-receipt-v1",
        &[9],
        (
            crate::codec::NODE_CONTROL_LIVE_WORKFLOW_BUNDLE_EXPORT_RECEIPT_SCHEMA,
            "node control live workflow bundle export receipt",
        ),
        "node control live workflow bundle export",
        &[
            ("decision", FieldSpec::Str(1, "decision")),
            ("bundle", FieldSpec::Str(2, "bundle")),
            ("receipts", FieldSpec::SeqLen(6, "receipts")),
        ],
    ),
    schema_spec(
        "node-control-live-workflow-bundle-import-receipt-v1",
        &[12],
        (
            crate::codec::NODE_CONTROL_LIVE_WORKFLOW_BUNDLE_IMPORT_RECEIPT_SCHEMA,
            "node control live workflow bundle import receipt",
        ),
        "node control live workflow bundle import",
        &[
            ("decision", FieldSpec::Str(1, "decision")),
            ("bundle", FieldSpec::Str(3, "bundle")),
            ("imported", FieldSpec::SeqLen(9, "imported")),
        ],
    ),
];

const GATE_SPECS: &[SummarySpec] = &[
    schema_spec(
        "node-control-live-workflow-bundle-verify-receipt-v1",
        &[10],
        (
            crate::codec::NODE_CONTROL_LIVE_WORKFLOW_BUNDLE_VERIFY_RECEIPT_SCHEMA,
            "node control live workflow bundle verify receipt",
        ),
        "node control live workflow bundle verify",
        &[
            ("decision", FieldSpec::Str(1, "decision")),
            ("bundle", FieldSpec::Str(2, "bundle")),
            ("receipts", FieldSpec::SeqLen(6, "receipts")),
        ],
    ),
    schema_spec(
        "node-control-live-workflow-bundle-gate-receipt-v1",
        &[12],
        (
            crate::codec::NODE_CONTROL_LIVE_WORKFLOW_BUNDLE_GATE_RECEIPT_SCHEMA,
            "node control live workflow bundle gate receipt",
        ),
        "node control live workflow bundle gate",
        &[
            ("decision", FieldSpec::Str(1, "decision")),
            ("bundle", FieldSpec::Str(2, "bundle")),
            ("verify", FieldSpec::OptStr(3, "verify-receipt")),
        ],
    ),
];

const APPLY_SPECS: &[SummarySpec] = &[
    schema_spec(
        "node-control-live-workflow-bundle-apply-receipt-v1",
        &[17, 15],
        (
            crate::codec::NODE_CONTROL_LIVE_WORKFLOW_BUNDLE_APPLY_RECEIPT_SCHEMA,
            "node control live workflow bundle apply receipt",
        ),
        "node control live workflow bundle apply",
        &[
            ("decision", FieldSpec::Str(1, "decision")),
            ("bundle", FieldSpec::Str(3, "bundle")),
            ("mode", FieldSpec::Str(8, "mode")),
            ("send", FieldSpec::OptStr(11, "send-receipt")),
        ],
    ),
    schema_spec(
        "node-control-live-workflow-bundle-reconcile-receipt-v1",
        &[13],
        (
            crate::codec::NODE_CONTROL_LIVE_WORKFLOW_BUNDLE_RECONCILE_RECEIPT_SCHEMA,
            "node control live workflow bundle reconcile receipt",
        ),
        "node control live workflow bundle reconcile",
        &[
            ("decision", FieldSpec::Str(1, "decision")),
            ("bundle", FieldSpec::Str(3, "bundle")),
            ("envelope", FieldSpec::OptStr(8, "envelope")),
            ("control", FieldSpec::OptStr(7, "control-receipt")),
        ],
    ),
];

const SEND_SPECS: &[SummarySpec] = &[
    schema_spec(
        "node-control-live-send-retry-receipt-v1",
        &[14],
        (crate::codec::NODE_CONTROL_LIVE_SEND_RETRY_RECEIPT_SCHEMA, "node control live send retry receipt"),
        "node control live send retry",
        &[
            ("decision", FieldSpec::Str(1, "decision")),
            ("attempt", FieldSpec::Ratio(2, "attempt", 3, "max-attempts")),
            ("envelope", FieldSpec::Str(10, "envelope")),
        ],
    ),
    schema_spec(
        "node-control-live-send-duplicate-receipt-v1",
        &[13],
        (
            crate::codec::NODE_CONTROL_LIVE_SEND_DUPLICATE_RECEIPT_SCHEMA,
            "node control live send duplicate receipt",
        ),
        "node control live send duplicate",
        &[
            ("operation", FieldSpec::Str(9, "operation")),
            ("prior", FieldSpec::Str(10, "prior-send-receipt")),
        ],
    ),
    schema_spec(
        "node-control-live-send-receipt-v1",
        &[15, 13],
        (crate::codec::NODE_CONTROL_LIVE_SEND_RECEIPT_SCHEMA, "node control live send receipt"),
        "node control live send",
        &[
            ("decision", FieldSpec::Str(1, "decision")),
            ("from", FieldSpec::Str(4, "from-peer")),
            ("to", FieldSpec::Str(5, "to-node")),
            ("ticket", FieldSpec::Str(6, "receiver-ticket")),
            ("envelope", FieldSpec::Str(9, "envelope")),
        ],
    ),
    schema_spec(
        "node-control-live-transport-receipt-v1",
        &[13, 11],
        (crate::codec::NODE_CONTROL_LIVE_TRANSPORT_RECEIPT_SCHEMA, "node control live transport receipt"),
        "node control live transport",
        &[
            ("operation", FieldSpec::Str(1, "operation")),
            ("decision", FieldSpec::Str(2, "decision")),
            ("envelope", FieldSpec::Str(7, "envelope")),
            ("ingress", FieldSpec::OptStr(8, "ingress-receipt")),
        ],
    ),
];

const STATE_RECORD_SPECS: &[SummarySpec] = &[
    plain_spec("node-control-lock-v1", &[6], "node control lock", &[
        ("startup", FieldSpec::Str(2, "startup")),
        ("owner", FieldSpec::Str(3, "owner")),
    ]),
    plain_spec("node-control-service-lock-v1", &[11, 10], "node control service lock", &[
        ("startup", FieldSpec::Str(2, "startup")),
        ("topic", FieldSpec::Str(4, "topic")),
        ("max_ticks", FieldSpec::Str(5, "max-ticks")),
    ]),
    plain_spec("node-control-service-heartbeat-receipt-v1", &[10, 9], "node control service heartbeat", &[
        ("decision", FieldSpec::Str(1, "decision")),
        ("startup", FieldSpec::Str(2, "startup")),
        ("tick", FieldSpec::Str(4, "tick")),
    ]),
];

pub(in super::super) fn bundle_summary(value: &preserves::IOValue) -> crate::failures::Result<Option<String>> {
    summarize_specs(value, BUNDLE_SPECS)
}

pub(in super::super) fn gate_summary(value: &preserves::IOValue) -> crate::failures::Result<Option<String>> {
    summarize_specs(value, GATE_SPECS)
}

pub(in super::super) fn apply_summary(value: &preserves::IOValue) -> crate::failures::Result<Option<String>> {
    summarize_specs(value, APPLY_SPECS)
}

pub(in super::super) fn send_summary(value: &preserves::IOValue) -> crate::failures::Result<Option<String>> {
    summarize_specs(value, SEND_SPECS)
}

pub(in super::super) fn state_summary(value: &preserves::IOValue) -> crate::failures::Result<Option<String>> {
    if let Some(summary) = super::super::stamping::phrasing::run_state_summary(value)? {
        return Ok(Some(summary));
    }
    if let Ok(health) = crate::kernel::parse_node_health_receipt(value) {
        return Ok(Some(format!(
            "node health decision={} receipt={} replay={}",
            health.decision, health.receipt_ref, health.replay_status
        )));
    }
    if let Ok(shutdown) = crate::kernel::parse_node_shutdown_receipt(value) {
        let count = shutdown.adapters.len();
        return Ok(Some(format!(
            "node shutdown decision={} receipt={} adapters={count}",
            shutdown.decision, shutdown.receipt_ref
        )));
    }
    summarize_specs(value, STATE_RECORD_SPECS)
}

fn summarize_specs(value: &preserves::IOValue, specs: &[SummarySpec]) -> crate::failures::Result<Option<String>> {
    for spec in specs {
        let Some(fields) = spec.arities.iter().find_map(|&arity| value.collect_simple_record(spec.label, Some(arity)))
        else {
            continue;
        };
        if let Some((schema, schema_label)) = spec.schema {
            super::super::records::guards::require_schema(&fields[0], schema, schema_label)?;
        }
        let pairs = spec
            .fields
            .iter()
            .map(|(key, field)| Ok(format!("{key}={}", extract_field(&fields, field)?)))
            .collect::<crate::failures::Result<Vec<_>>>()?;
        return Ok(Some(format!("{} {}", spec.prefix, pairs.join(" "))));
    }
    Ok(None)
}

fn extract_field(
    fields: &preserves::Record<preserves::Value<preserves::IOValue>>,
    spec: &FieldSpec,
) -> crate::failures::Result<String> {
    match *spec {
        FieldSpec::Str(index, label) => super::super::records::fields::record_string(&fields[index], label),
        FieldSpec::OptStr(index, label) => {
            Ok(super::super::records::fields::record_optional_string(&fields[index], label)?
                .unwrap_or_else(|| "none".to_string()))
        }
        FieldSpec::SeqLen(index, label) => {
            Ok(super::super::records::fields::record_sequence_len(&fields[index], label)?.to_string())
        }
        FieldSpec::Ratio(num_idx, num_label, den_idx, den_label) => Ok(format!(
            "{}/{}",
            super::super::records::fields::record_string(&fields[num_idx], num_label)?,
            super::super::records::fields::record_string(&fields[den_idx], den_label)?
        )),
    }
}
