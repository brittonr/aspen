//! The chunk-store receipt record: pass and denial constructors and the parser.

pub(in crate::blocks) struct ChunkReceiptValueInput<'a> {
    pub(in crate::blocks) operation: &'a str,
    pub(in crate::blocks) decision: &'a str,
    pub(in crate::blocks) manifest_ref: Option<&'a str>,
    pub(in crate::blocks) chunk_refs: &'a [String],
    pub(in crate::blocks) checks: Vec<(&'a str, &'a str)>,
    pub(in crate::blocks) details: Vec<preserves::IOValue>,
}

pub(in crate::blocks) fn receipt_value(input: ChunkReceiptValueInput<'_>) -> preserves::IOValue {
    crate::codec::record("chunk-store-receipt-v1", vec![
        crate::codec::string(crate::codec::CHUNK_STORE_RECEIPT_SCHEMA),
        crate::codec::record("operation", vec![crate::codec::string(input.operation)]),
        crate::codec::record("decision", vec![crate::codec::string(input.decision)]),
        crate::codec::record("manifest", vec![
            input.manifest_ref.map(crate::codec::string).unwrap_or_else(|| crate::codec::record("none", vec![])),
        ]),
        crate::codec::record("chunks", vec![crate::codec::sequence(
            input.chunk_refs.iter().map(crate::codec::string).collect(),
        )]),
        crate::codec::record("checks", vec![crate::codec::sequence(
            input
                .checks
                .into_iter()
                .map(|(name, status)| {
                    crate::codec::record("check", vec![crate::codec::string(name), crate::codec::string(status)])
                })
                .collect(),
        )]),
        crate::codec::record("details", vec![crate::codec::sequence(input.details)]),
    ])
}

pub(in crate::blocks) fn denial_receipt_value(
    operation: &str,
    manifest_ref: Option<&str>,
    chunk_refs: &[String],
    reason: impl Into<String>,
    checks: Vec<(&str, &str)>,
) -> preserves::IOValue {
    let reason = reason.into();
    receipt_value(ChunkReceiptValueInput {
        operation,
        decision: "deny",
        manifest_ref,
        chunk_refs,
        checks,
        details: vec![crate::codec::record("reason", vec![crate::codec::string(&reason)])],
    })
}

pub fn parse_receipt_value(
    value: &preserves::IOValue,
    expected_receipt_ref: Option<&str>,
) -> crate::failures::Result<crate::blocks::ChunkReceipt> {
    let fields = crate::blocks::tree::wire::fields::simple_record(value, "chunk-store-receipt-v1", 7)?;
    crate::blocks::tree::wire::fields::require_schema(
        &fields[0],
        crate::codec::CHUNK_STORE_RECEIPT_SCHEMA,
        crate::codec::FieldLabel("chunk store receipt"),
    )?;
    let operation = crate::blocks::tree::wire::fields::record_string(&fields[1], "operation")?;
    let decision = crate::blocks::tree::wire::fields::record_string(&fields[2], "decision")?;
    let manifest_ref = crate::blocks::tree::wire::fields::record_optional_string(&fields[3], "manifest")?;
    let chunk_refs = crate::blocks::tree::wire::fields::record_string_sequence(&fields[4], "chunks")?;
    let check_values = crate::blocks::tree::wire::fields::record_sequence(&fields[5], "checks")?;
    let details = crate::blocks::tree::wire::fields::record_sequence(&fields[6], "details")?;
    if operation.is_empty() {
        return Err(crate::failures::Failure::invalid_harness("chunk store receipt operation must not be empty"));
    }
    if decision != "pass" && decision != "deny" {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "chunk store receipt decision must be pass or deny, got {decision}"
        )));
    }
    if let Some(manifest_ref) = &manifest_ref {
        crate::blocks::tree::layout::filename_for_ref(manifest_ref)?;
    }
    for chunk_ref in &chunk_refs {
        crate::blocks::tree::layout::filename_for_ref(chunk_ref)?;
    }
    let mut checks = Vec::new();
    for check_value in &check_values {
        let check = crate::blocks::tree::wire::fields::simple_record(check_value, "check", 2)?;
        let name = crate::blocks::tree::wire::fields::required_string(&check[0], "check name")?;
        let status = crate::blocks::tree::wire::fields::required_string(&check[1], "check status")?;
        if name.is_empty() {
            return Err(crate::failures::Failure::invalid_harness("chunk store receipt check name must not be empty"));
        }
        if status != "pass" && status != "fail" {
            return Err(crate::failures::Failure::invalid_harness(format!(
                "chunk store receipt check status must be pass or fail, got {status}"
            )));
        }
        crate::bounded::push(
            &mut checks,
            crate::blocks::ChunkReceiptCheck { name, status },
            crate::blocks::tree::limits::MAX_CHUNK_STORE_CHECKS,
            "chunk store receipt checks",
        )?;
    }
    let receipt_ref = crate::codec::canonical_hash(value)?;
    if let Some(expected) = expected_receipt_ref
        && receipt_ref != expected
    {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "chunk store receipt hash mismatch: got {receipt_ref}, expected {expected}"
        )));
    }
    debug_assert!(!operation.is_empty());
    debug_assert!(checks.len() <= crate::blocks::tree::limits::MAX_CHUNK_STORE_CHECKS);
    Ok(crate::blocks::ChunkReceipt {
        receipt_ref,
        operation,
        decision,
        manifest_ref,
        chunk_refs,
        checks,
        details,
        value: value.clone(),
    })
}
