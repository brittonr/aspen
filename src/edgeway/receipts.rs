use super::*;

pub(super) struct ReadReceiptInput<'a> {
    pub(super) decision: &'a str,
    pub(super) object_ref: &'a str,
    pub(super) member: Option<&'a str>,
    pub(super) requester_ref: &'a str,
    pub(super) normalized_range: Option<Range>,
    pub(super) required_chunk_refs: &'a [String],
    pub(super) visibility: &'a Visibility,
    pub(super) diagnostics: &'a [String],
}

pub(super) fn read_receipt_value(input: ReadReceiptInput<'_>) -> Result<IoValue> {
    Ok(record("operator-gateway-read-receipt-v1", vec![
        string(READ_SCHEMA),
        record("decision", vec![string(input.decision)]),
        record("object", vec![string(input.object_ref)]),
        record("member", vec![optional_string_value(input.member)]),
        record("requester", vec![string(input.requester_ref)]),
        record("range", vec![range_value(input.normalized_range)]),
        record("required-chunks", vec![refs_value(input.required_chunk_refs)?]),
        visibility_value(input.visibility)?,
        record("diagnostics", vec![strings_value(input.diagnostics)?]),
        checks_value(&[
            ("readback-decision-before-io", pass_fail(input.decision == "pass")),
            ("visibility-retention-checked", pass_fail(input.decision == "pass")),
            ("gateway-receipt-evidence-only", "pass"),
        ]),
        record("caveat", vec![string(EVIDENCE_ONLY_CAVEAT)]),
    ]))
}

pub(super) struct RangeReceiptInput<'a> {
    pub(super) decision: &'a str,
    pub(super) manifest_ref: &'a str,
    pub(super) normalized_range: Range,
    pub(super) chunk_refs: &'a [String],
    pub(super) diagnostics: &'a [String],
}

pub(super) fn range_receipt_value(input: RangeReceiptInput<'_>) -> Result<IoValue> {
    Ok(record("operator-gateway-range-receipt-v1", vec![
        string(RANGE_SCHEMA),
        record("decision", vec![string(input.decision)]),
        record("manifest", vec![string(input.manifest_ref)]),
        record("range", vec![range_value(Some(input.normalized_range))]),
        record("chunks", vec![refs_value(input.chunk_refs)?]),
        record("diagnostics", vec![strings_value(input.diagnostics)?]),
        checks_value(&[
            ("manifest-ref-bound", "pass"),
            ("range-normalized", "pass"),
            ("chunks-verified-before-bytes", pass_fail(input.decision == "pass")),
            ("gateway-receipt-evidence-only", "pass"),
        ]),
    ]))
}

pub(super) struct IndexReceiptInput<'a> {
    pub(super) decision: &'a str,
    pub(super) bundle_ref: &'a str,
    pub(super) requester_ref: &'a str,
    pub(super) visibility: &'a Visibility,
    pub(super) entries: &'a [IndexEntry],
    pub(super) diagnostics: &'a [String],
}

pub(super) fn index_receipt_value(input: IndexReceiptInput<'_>) -> Result<IoValue> {
    Ok(record("operator-gateway-index-receipt-v1", vec![
        string(INDEX_SCHEMA),
        record("decision", vec![string(input.decision)]),
        record("bundle", vec![string(input.bundle_ref)]),
        record("requester", vec![string(input.requester_ref)]),
        visibility_value(input.visibility)?,
        record("entries", vec![sequence(input.entries.iter().map(index_entry_value).collect())]),
        record("diagnostics", vec![strings_value(input.diagnostics)?]),
        checks_value(&[
            ("read-only-index", "pass"),
            ("hidden-members-omitted", "pass"),
            ("sensitive-metadata-redacted", "pass"),
            ("gateway-receipt-evidence-only", "pass"),
        ]),
        record("caveat", vec![string(EVIDENCE_ONLY_CAVEAT)]),
    ]))
}

pub(super) fn visibility_value(visibility: &Visibility) -> Result<IoValue> {
    Ok(record("visibility", vec![
        record("profile", vec![string(&visibility.profile)]),
        record("policy", vec![refs_value(&visibility.visibility_policy_refs)?]),
        record("retention", vec![refs_value(&visibility.retention_refs)?]),
        record("reveal", vec![refs_value(&visibility.reveal_refs)?]),
        record("redaction", vec![refs_value(&visibility.redaction_refs)?]),
    ]))
}

pub(super) fn index_entry_value(entry: &IndexEntry) -> IoValue {
    record("entry", vec![
        record("name", vec![string(&entry.name)]),
        record("object", vec![optional_string_value(entry.object_ref.as_deref())]),
        record("size", vec![optional_u64_value(entry.size)]),
        record("mime", vec![optional_string_value(entry.mime_hint.as_deref())]),
        record("redacted", vec![string(if entry.redacted { "true" } else { "false" })]),
    ])
}

pub(super) fn range_value(range: Option<Range>) -> IoValue {
    match range {
        Some(range) => record("some", vec![
            record("offset", vec![u64_value(range.offset_bytes)]),
            record("length", vec![u64_value(range.length_bytes)]),
        ]),
        None => record("none", Vec::new()),
    }
}
