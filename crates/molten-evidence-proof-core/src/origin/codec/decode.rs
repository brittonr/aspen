//! Provenance record, build record and receipt parsers, and the operator summary.

use crate::denial::*;
use crate::origin::model::*;
use crate::origin::rules::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// Parses a provenance record; the pre-build-record form without `<build-records ...>` is
/// accepted with no build record refs.
pub fn parse_record(value: &molten_preserves_core::model::PackedValue) -> Result<Record> {
    let (fields, build_record_refs) = match crate::packed::fields(value, "provenance-record-v1", 12) {
        Some(fields) => (fields, Some(&fields[11])),
        None => {
            let fields = crate::packed::fields(value, "provenance-record-v1", 11)
                .ok_or_else(|| KernelError::invalid("expected <provenance-record-v1 ...>"))?;
            (fields, None)
        }
    };
    require_schema(
        &fields[0],
        molten_preserves_core::schema::PROVENANCE_RECORD_SCHEMA,
        molten_preserves_core::view::FieldLabel("provenance record"),
    )?;
    let trust_state = record_string(&fields[2], "trust-state")?;
    validate_trust_state(&trust_state)?;
    debug_assert!(fields.len() >= 11);
    debug_assert!(!trust_state.is_empty());
    Ok(Record {
        record_ref: molten_preserves_core::build::canonical_hash(value),
        artifact_ref: record_ref(&fields[1], "artifact")?,
        trust_state,
        source_refs: record_ref_sequence(&fields[3], "source")?,
        dependency_closure_ref: record_ref(&fields[4], "dependency-closure")?,
        toolchain_refs: record_ref_sequence(&fields[5], "toolchain")?,
        builder_ref: record_ref(&fields[6], "builder")?,
        review_refs: record_ref_sequence(&fields[7], "review")?,
        test_refs: record_ref_sequence(&fields[8], "tests")?,
        source_gate_refs: record_ref_sequence(&fields[9], "source-gates")?,
        policy_refs: record_ref_sequence(&fields[10], "policy")?,
        build_record_refs: match build_record_refs {
            Some(refs) => record_ref_sequence(refs, "build-records")?,
            None => Vec::new(),
        },
        value: value.clone(),
    })
}

pub fn parse_build_record(value: &molten_preserves_core::model::PackedValue) -> Result<BuildRecord> {
    let fields = crate::packed::fields(value, "provenance-build-record-v1", 10)
        .ok_or_else(|| KernelError::invalid("expected <provenance-build-record-v1 ...>"))?;
    require_schema(
        &fields[0],
        molten_preserves_core::schema::PROVENANCE_BUILD_RECORD_SCHEMA,
        molten_preserves_core::view::FieldLabel("provenance build record"),
    )?;
    let build_params = record_build_params_sequence(&fields[5], "build-params")?;
    debug_assert_eq!(fields.len(), 10);
    debug_assert!(build_params.len() <= crate::origin::MAX_BUILD_PARAMS);
    Ok(BuildRecord {
        record_ref: molten_preserves_core::build::canonical_hash(value),
        expected_artifact_ref: record_ref(&fields[1], "expected-artifact")?,
        source_refs: record_ref_sequence(&fields[2], "source")?,
        dependency_closure_ref: record_ref(&fields[3], "dependency-closure")?,
        toolchain_refs: record_ref_sequence(&fields[4], "toolchain")?,
        build_params,
        builder_ref: record_ref(&fields[6], "builder")?,
        nix_derivation_refs: record_ref_sequence(&fields[7], "nix-derivations")?,
        policy_refs: record_ref_sequence(&fields[8], "policy")?,
        evidence_refs: record_ref_sequence(&fields[9], "evidence")?,
        value: value.clone(),
    })
}

pub fn parse_build_verification_receipt(
    value: &molten_preserves_core::model::PackedValue,
) -> Result<BuildVerificationReceipt> {
    let fields = crate::packed::fields(value, "provenance-build-verify-receipt-v1", 8)
        .ok_or_else(|| KernelError::invalid("expected <provenance-build-verify-receipt-v1 ...>"))?;
    require_schema(
        &fields[0],
        molten_preserves_core::schema::PROVENANCE_BUILD_VERIFY_RECEIPT_SCHEMA,
        molten_preserves_core::view::FieldLabel("provenance build verification receipt"),
    )?;
    let decision = record_string(&fields[1], "decision")?;
    if !matches!(decision.as_str(), "pass" | "deny") {
        return Err(KernelError::invalid(format!("invalid provenance build verification decision `{decision}`")));
    }
    debug_assert_eq!(fields.len(), 8);
    debug_assert!(matches!(decision.as_str(), "pass" | "deny"));
    Ok(BuildVerificationReceipt {
        decision,
        receipt_ref: molten_preserves_core::build::canonical_hash(value),
        expected_artifact_ref: record_ref(&fields[2], "expected-artifact")?,
        actual_artifact_ref: record_ref(&fields[3], "actual-artifact")?,
        build_record_ref: record_ref(&fields[4], "build-record")?,
        diagnostics: record_string_sequence(&fields[5], "diagnostics")?,
        value: value.clone(),
    })
}

/// A one-line rendering of a provenance record, build record, receipt or build verify receipt.
pub fn summary(value: &molten_preserves_core::model::PackedValue) -> Result<String> {
    if let Ok(record) = parse_record(value) {
        debug_assert!(!record.record_ref.is_empty());
        return Ok(format!(
            "provenance record artifact={} trust_state={} build_records={} record={}",
            record.artifact_ref,
            record.trust_state,
            record.build_record_refs.len(),
            record.record_ref
        ));
    }
    if let Ok(record) = parse_build_record(value) {
        debug_assert!(!record.record_ref.is_empty());
        return Ok(format!(
            "provenance build record expected_artifact={} sources={} toolchains={} params={} record={}",
            record.expected_artifact_ref,
            record.source_refs.len(),
            record.toolchain_refs.len(),
            record.build_params.len(),
            record.record_ref
        ));
    }
    let receipt = crate::packed::fields(value, "provenance-receipt-v1", 10)
        .or_else(|| crate::packed::fields(value, "provenance-receipt-v1", 9));
    if let Some(fields) = receipt {
        require_schema(
            &fields[0],
            molten_preserves_core::schema::PROVENANCE_RECEIPT_SCHEMA,
            molten_preserves_core::view::FieldLabel("provenance receipt"),
        )?;
        return Ok(format!(
            "provenance receipt decision={} operation={} artifact={}",
            record_string(&fields[1], "decision")?,
            record_string(&fields[2], "operation")?,
            record_ref(&fields[4], "artifact")?
        ));
    }
    if let Some(fields) = crate::packed::fields(value, "provenance-build-verify-receipt-v1", 8) {
        require_schema(
            &fields[0],
            molten_preserves_core::schema::PROVENANCE_BUILD_VERIFY_RECEIPT_SCHEMA,
            molten_preserves_core::view::FieldLabel("provenance build verify receipt"),
        )?;
        return Ok(format!(
            "provenance build verify receipt decision={} expected={} actual={}",
            record_string(&fields[1], "decision")?,
            record_ref(&fields[2], "expected-artifact")?,
            record_ref(&fields[3], "actual-artifact")?
        ));
    }
    Err(KernelError::invalid("unsupported provenance artifact"))
}

struct TaggedShape<'a> {
    tag: &'a str,
    shape: &'a str,
}

fn tagged<'a>(
    value: &'a molten_preserves_core::model::PackedValue,
    expected: TaggedShape<'_>,
) -> Result<&'a molten_preserves_core::model::PackedValue> {
    crate::packed::fields(value, expected.tag, 1)
        .map(|fields| &fields[0])
        .ok_or_else(|| KernelError::invalid(format!("expected <{} {}>", expected.tag, expected.shape)))
}

fn record_string(value: &molten_preserves_core::model::PackedValue, tag: &str) -> Result<String> {
    let field = tagged(value, TaggedShape { tag, shape: "string" })?;
    field
        .as_str()
        .map(str::to_owned)
        .ok_or_else(|| KernelError::invalid(format!("{tag} must contain a string")))
}

fn record_ref(value: &molten_preserves_core::model::PackedValue, tag: &str) -> Result<String> {
    let value = record_string(value, tag)?;
    validate_ref(&value, molten_preserves_core::view::FieldLabel(tag))?;
    Ok(value)
}

fn tagged_items<'a>(
    value: &'a molten_preserves_core::model::PackedValue,
    tag: &str,
    max: usize,
) -> Result<&'a [molten_preserves_core::model::PackedValue]> {
    let field = tagged(value, TaggedShape { tag, shape: "sequence" })?;
    let items =
        crate::packed::items(field).ok_or_else(|| KernelError::invalid(format!("{tag} must contain a sequence")))?;
    ensure_ref_bound(RefBound {
        len: items.len(),
        max,
        context: tag,
    })?;
    Ok(items)
}

fn record_ref_sequence(value: &molten_preserves_core::model::PackedValue, tag: &str) -> Result<Vec<String>> {
    tagged_items(value, tag, crate::origin::MAX_PROVENANCE_REFS)?
        .iter()
        .map(|item| {
            let reference = item.as_str().ok_or_else(|| KernelError::invalid(format!("{tag} ref must be a string")))?;
            validate_ref(reference, molten_preserves_core::view::FieldLabel(tag))?;
            Ok(reference.to_owned())
        })
        .collect()
}

fn record_string_sequence(value: &molten_preserves_core::model::PackedValue, tag: &str) -> Result<Vec<String>> {
    tagged_items(value, tag, crate::origin::MAX_PROVENANCE_REFS)?
        .iter()
        .map(|item| {
            item.as_str()
                .map(str::to_owned)
                .ok_or_else(|| KernelError::invalid(format!("{tag} item must be a string")))
        })
        .collect()
}

fn record_build_params_sequence(
    value: &molten_preserves_core::model::PackedValue,
    tag: &str,
) -> Result<Vec<BuildParam>> {
    let params = tagged_items(value, tag, crate::origin::MAX_BUILD_PARAMS)?
        .iter()
        .map(|item| {
            let fields = crate::packed::fields(item, "build-param", 2)
                .ok_or_else(|| KernelError::invalid(format!("{tag} item must be <build-param key value>")))?;
            let key = fields[0]
                .as_str()
                .ok_or_else(|| KernelError::invalid(format!("{tag} build param key must be a string")))?;
            let value = fields[1]
                .as_str()
                .ok_or_else(|| KernelError::invalid(format!("{tag} build param value must be a string")))?;
            Ok(BuildParam {
                key: key.to_owned(),
                value: value.to_owned(),
            })
        })
        .collect::<Result<Vec<_>>>()?;
    validate_build_params(&params)?;
    debug_assert!(params.len() <= crate::origin::MAX_BUILD_PARAMS);
    debug_assert!(!tag.is_empty());
    Ok(params)
}

fn require_schema(
    value: &molten_preserves_core::model::PackedValue,
    expected: &str,
    context: molten_preserves_core::view::FieldLabel<'_>,
) -> Result<()> {
    let actual = value
        .as_str()
        .ok_or_else(|| KernelError::invalid(format!("{} schema must be a string", context.as_str())))?;
    if actual == expected {
        Ok(())
    } else {
        Err(KernelError::invalid(format!(
            "{} schema mismatch: expected {expected}, got {actual}",
            context.as_str()
        )))
    }
}
