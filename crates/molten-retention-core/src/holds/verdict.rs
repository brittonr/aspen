//! Retention receipts and tombstones: the audit records of every retention decision.

use molten_preserves_core::model::*;

use crate::codec::reader::*;
use crate::codec::shapes::*;
use crate::guard::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
use crate::vocab::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Receipt {
    pub receipt_ref: String,
    pub decision: String,
    pub action: String,
    pub object_ref: String,
    pub object_kind: String,
    pub retention_class: String,
    pub requester_ref: String,
    pub index_ref: String,
    pub pin_refs: Vec<String>,
    pub retained_refs: Vec<String>,
    pub remote_refs: Vec<String>,
    pub tombstone_ref: Option<String>,
    pub diagnostics: Vec<String>,
    pub value: PackedValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tombstone {
    pub tombstone_ref: String,
    pub object_ref: String,
    pub object_kind: String,
    pub retention_class: String,
    pub action: String,
    pub receipt_ref: String,
    pub policy_refs: Vec<String>,
    pub evidence_refs: Vec<String>,
    pub value: PackedValue,
}

#[derive(Debug, Clone, Copy)]
pub struct ReceiptBuildInput<'a> {
    pub decision: &'a str,
    pub action: &'a str,
    pub object_ref: &'a str,
    pub object_kind: &'a str,
    pub retention_class: &'a str,
    pub requester_ref: &'a str,
    pub index_ref: &'a str,
    pub pin_refs: &'a [String],
    pub retained_refs: &'a [String],
    pub remote_refs: &'a [String],
    pub policy_refs: &'a [String],
    pub evidence_refs: &'a [String],
    pub tombstone_ref: Option<&'a str>,
    pub diagnostics: &'a [String],
}

#[derive(Debug, Clone, Copy)]
pub struct TombstoneBuildInput<'a> {
    pub object_ref: &'a str,
    pub object_kind: &'a str,
    pub retention_class: &'a str,
    pub action: &'a str,
    pub receipt_ref: &'a str,
    pub policy_refs: &'a [String],
    pub evidence_refs: &'a [String],
}

type StoreResult<T, S> = crate::failure::Result<T, crate::failure::PortError<<S as crate::port::Store>::Error>>;

fn invalid(message: &str) -> crate::failure::KernelError {
    crate::failure::KernelError::invalid_harness(message)
}

// r[impl molten.resources.no_std_retention_and_resources_kernels]
pub fn build_receipt(input: ReceiptBuildInput<'_>) -> crate::failure::Result<Receipt> {
    validate_receipt_input(&input)?;
    let is_authority_bound = input.decision == "pass" || input.action == ACTION_ELIGIBILITY;
    let value = molten_preserves_core::build::record("retention-receipt-v1", vec![
        molten_preserves_core::build::string(molten_preserves_core::schema::RETENTION_RECEIPT_SCHEMA),
        tagged_text(molten_preserves_core::view::FieldLabel("decision"), input.decision),
        tagged_text(molten_preserves_core::view::FieldLabel("action"), input.action),
        object_value(crate::codec::shapes::ObjectIdentity {
            object_ref: input.object_ref,
            object_kind: input.object_kind,
        }),
        tagged_text(molten_preserves_core::view::FieldLabel("class"), input.retention_class),
        tagged_text(molten_preserves_core::view::FieldLabel("requester"), input.requester_ref),
        tagged_text(molten_preserves_core::view::FieldLabel("index"), input.index_ref),
        tagged_texts("pins", input.pin_refs),
        tagged_texts("retained", input.retained_refs),
        tagged_texts("remote", input.remote_refs),
        tagged_optional_ref("tombstone", input.tombstone_ref),
        tagged_texts("diagnostics", input.diagnostics),
        tagged_texts("policy", input.policy_refs),
        crate::codec::shapes::checks_value(&[
            ("reference-index-bound", "pass"),
            ("policy-bound", pass_or_deny(!input.policy_refs.is_empty())),
            ("authority-bound", pass_or_deny(is_authority_bound)),
            ("mutable-name-not-gc-proof", "pass"),
            ("remote-cache-considered", "pass"),
        ]),
    ]);
    debug_assert!(input.decision == "pass" || input.decision == "deny");
    debug_assert!(!input.object_ref.is_empty());
    parse_receipt(&value)
}

// r[impl molten.resources.no_std_retention_and_resources_kernels]
pub fn build_tombstone(input: TombstoneBuildInput<'_>) -> crate::failure::Result<Tombstone> {
    require_ref(input.receipt_ref, molten_preserves_core::view::FieldLabel("retention tombstone receipt ref"))?;
    let value = molten_preserves_core::build::record("retention-tombstone-v1", vec![
        molten_preserves_core::build::string(molten_preserves_core::schema::RETENTION_TOMBSTONE_SCHEMA),
        object_value(crate::codec::shapes::ObjectIdentity {
            object_ref: input.object_ref,
            object_kind: input.object_kind,
        }),
        tagged_text(molten_preserves_core::view::FieldLabel("class"), input.retention_class),
        tagged_text(molten_preserves_core::view::FieldLabel("action"), input.action),
        tagged_text(molten_preserves_core::view::FieldLabel("receipt"), input.receipt_ref),
        tagged_texts("policy", input.policy_refs),
        tagged_texts("evidence", input.evidence_refs),
        tagged(
            "public-metadata",
            molten_preserves_core::build::sequence(vec![
                tagged_text(molten_preserves_core::view::FieldLabel("object-kind"), input.object_kind),
                tagged_text(molten_preserves_core::view::FieldLabel("class"), input.retention_class),
                tagged_text(molten_preserves_core::view::FieldLabel("content"), "redacted-or-deleted"),
            ]),
        ),
        crate::codec::shapes::checks_value(&[
            ("audit-visible-tombstone", "pass"),
            ("secret-content-not-leaked", "pass"),
            ("deletion-not-hidden", "pass"),
        ]),
    ]);
    debug_assert!(!input.receipt_ref.is_empty());
    debug_assert!(!input.object_ref.is_empty());
    parse_tombstone(&value)
}

/// Decodes a receipt after the retention-receipt boundary schema accepted it.
// r[impl molten.resources.no_std_retention_and_resources_kernels]
pub fn parse_receipt(value: &PackedValue) -> crate::failure::Result<Receipt> {
    crate::holds::frame::check_receipt_boundary(value)?;
    let message = "expected <retention-receipt-v1 ...>";
    let [
        schema,
        decision,
        action,
        object,
        class,
        requester,
        index,
        pins,
        retained,
        remote,
        tombstone,
        notes,
        _,
        checks,
    ] = expect_fields(value, molten_preserves_core::view::FieldLabel("retention-receipt-v1"), 14, message)?
    else {
        return Err(invalid(message));
    };
    require_schema(
        schema,
        molten_preserves_core::schema::RETENTION_RECEIPT_SCHEMA,
        molten_preserves_core::view::FieldLabel("retention receipt schema"),
    )?;
    let decision = record_string(decision, "decision")?;
    let action = record_string(action, "action")?;
    let (object_ref, object_kind) = parse_object_value(object)?;
    let retention_class = record_string(class, "class")?;
    let requester_ref = record_ref(requester, "requester")?;
    let index_ref = record_ref(index, "index")?;
    let pin_refs = record_ref_sequence(pins, "pins")?;
    let retained_refs = record_ref_sequence(retained, "retained")?;
    let remote_refs = record_ref_sequence(remote, "remote")?;
    let tombstone_ref = record_optional_ref(tombstone, "tombstone")?;
    let diagnostics = record_string_sequence(notes, "diagnostics")?;
    require_check(
        &parse_checks(checks)?,
        "reference-index-bound",
        molten_preserves_core::view::FieldLabel("retention receipt"),
    )?;
    validate_action(&action)?;
    validate_class(&retention_class)?;
    debug_assert!(!object_ref.is_empty());
    debug_assert!(!index_ref.is_empty());
    Ok(Receipt {
        receipt_ref: molten_preserves_core::build::canonical_hash(value),
        decision,
        action,
        object_ref,
        object_kind,
        retention_class,
        requester_ref,
        index_ref,
        pin_refs,
        retained_refs,
        remote_refs,
        tombstone_ref,
        diagnostics,
        value: value.clone(),
    })
}

// r[impl molten.resources.no_std_retention_and_resources_kernels]
pub fn parse_tombstone(value: &PackedValue) -> crate::failure::Result<Tombstone> {
    let message = "expected <retention-tombstone-v1 ...>";
    let [schema, object, class, action, receipt, policy, evidence, _, checks] =
        expect_fields(value, molten_preserves_core::view::FieldLabel("retention-tombstone-v1"), 9, message)?
    else {
        return Err(invalid(message));
    };
    require_schema(
        schema,
        molten_preserves_core::schema::RETENTION_TOMBSTONE_SCHEMA,
        molten_preserves_core::view::FieldLabel("retention tombstone schema"),
    )?;
    let (object_ref, object_kind) = parse_object_value(object)?;
    let retention_class = record_string(class, "class")?;
    let action = record_string(action, "action")?;
    let receipt_ref = record_ref(receipt, "receipt")?;
    let policy_refs = record_ref_sequence(policy, "policy")?;
    let evidence_refs = record_ref_sequence(evidence, "evidence")?;
    require_check(
        &parse_checks(checks)?,
        "audit-visible-tombstone",
        molten_preserves_core::view::FieldLabel("retention tombstone"),
    )?;
    validate_class(&retention_class)?;
    validate_action(&action)?;
    debug_assert!(!object_ref.is_empty());
    debug_assert!(!receipt_ref.is_empty());
    Ok(Tombstone {
        tombstone_ref: molten_preserves_core::build::canonical_hash(value),
        object_ref,
        object_kind,
        retention_class,
        action,
        receipt_ref,
        policy_refs,
        evidence_refs,
        value: value.clone(),
    })
}

// r[impl molten.resources.no_std_retention_and_resources_kernels]
pub fn read_receipt<S: crate::port::Store + ?Sized>(store: &S, receipt_ref: &str) -> StoreResult<Receipt, S> {
    require_ref(receipt_ref, molten_preserves_core::view::FieldLabel("retention receipt ref"))?;
    let value = crate::port::fetch(store, crate::port::Directory::Receipts, receipt_ref)?;
    Ok(parse_receipt(&value)?)
}

/// Reads a tombstone and denies one stored under another reference.
// r[impl molten.resources.no_std_retention_and_resources_kernels]
pub fn read_tombstone<S: crate::port::Store + ?Sized>(store: &S, tombstone_ref: &str) -> StoreResult<Tombstone, S> {
    require_ref(tombstone_ref, molten_preserves_core::view::FieldLabel("retention tombstone ref"))?;
    let value = crate::port::fetch(store, crate::port::Directory::Tombstones, tombstone_ref)?;
    let tombstone = parse_tombstone(&value)?;
    if tombstone.tombstone_ref != tombstone_ref {
        return Err(invalid("stored retention tombstone ref mismatch").into());
    }
    Ok(tombstone)
}

fn validate_receipt_input(input: &ReceiptBuildInput<'_>) -> crate::failure::Result<()> {
    if input.decision != "pass" && input.decision != "deny" {
        return Err(invalid("retention receipt decision must be pass or deny"));
    }
    validate_action(input.action)?;
    require_ref(input.object_ref, molten_preserves_core::view::FieldLabel("retention receipt object ref"))?;
    validate_name(input.object_kind, molten_preserves_core::view::FieldLabel("retention receipt object kind"))?;
    validate_class(input.retention_class)?;
    require_ref(input.requester_ref, molten_preserves_core::view::FieldLabel("retention receipt requester ref"))?;
    require_ref(input.index_ref, molten_preserves_core::view::FieldLabel("retention receipt index ref"))?;
    validate_refs(input.pin_refs, "retention receipt pin ref")?;
    validate_refs(input.retained_refs, "retention receipt retained ref")?;
    validate_refs(input.remote_refs, "retention receipt remote ref")?;
    validate_refs(input.policy_refs, "retention receipt policy ref")?;
    validate_refs(input.evidence_refs, "retention receipt evidence ref")?;
    require_optional_ref(input.tombstone_ref, "retention receipt tombstone ref")?;
    ensure_diagnostic_count(input.diagnostics, "retention receipt diagnostics")
}
