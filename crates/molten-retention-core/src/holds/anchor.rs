//! Retention pins: the records that keep an object alive, and the pin and unpin decisions.

use molten_preserves_core::model::*;

use crate::codec::reader::*;
use crate::codec::shapes::*;
use crate::guard::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
use crate::vocab::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PinInput {
    pub object_ref: String,
    pub object_kind: String,
    pub retention_class: String,
    pub source: String,
    pub reason: String,
    pub owner_ref: String,
    pub expiry_ref: Option<String>,
    pub policy_refs: Vec<String>,
    pub evidence_refs: Vec<String>,
    pub has_authority: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pin {
    pub pin_ref: String,
    pub object_ref: String,
    pub object_kind: String,
    pub retention_class: String,
    pub source: String,
    pub reason: String,
    pub owner_ref: String,
    pub expiry_ref: Option<String>,
    pub policy_refs: Vec<String>,
    pub evidence_refs: Vec<String>,
    pub value: PackedValue,
}

/// A stored pin and the receipt the shell persists after it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PinOperation {
    pub pin: Pin,
    pub receipt: crate::holds::verdict::Receipt,
}

#[derive(Debug, Clone, Copy)]
pub struct UnpinInput<'a> {
    pub pin_ref: &'a str,
    pub requester_ref: &'a str,
    pub policy_refs: &'a [String],
    pub evidence_refs: &'a [String],
    pub has_authority: bool,
}

/// The unpin decision before the index is read: the shell removes `removable_pin_ref` (when
/// present) and then asks [`finish_unpin`] for the receipt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unpinning {
    pub removable_pin_ref: Option<String>,
    pub decision: String,
    pub object_ref: String,
    pub object_kind: String,
    pub retention_class: String,
    pub diagnostics: Vec<String>,
}

type StoreResult<T, S> = crate::failure::Result<T, crate::failure::PortError<<S as crate::port::Store>::Error>>;

// r[impl molten.resources.no_std_retention_and_resources_kernels]
pub fn pin_value(input: &PinInput) -> crate::failure::Result<PackedValue> {
    validate_pin_input(input)?;
    debug_assert!(!input.policy_refs.is_empty());
    debug_assert!(!input.object_ref.is_empty());
    Ok(molten_preserves_core::build::record("retention-pin-v1", vec![
        molten_preserves_core::build::string(molten_preserves_core::schema::RETENTION_PIN_SCHEMA),
        object_value(crate::codec::shapes::ObjectIdentity {
            object_ref: &input.object_ref,
            object_kind: &input.object_kind,
        }),
        tagged_text(molten_preserves_core::view::FieldLabel("class"), &input.retention_class),
        tagged_text(molten_preserves_core::view::FieldLabel("source"), &input.source),
        tagged_text(molten_preserves_core::view::FieldLabel("reason"), &input.reason),
        tagged_text(molten_preserves_core::view::FieldLabel("owner"), &input.owner_ref),
        tagged_optional_ref("expiry", input.expiry_ref.as_deref()),
        tagged_texts("policy", &input.policy_refs),
        tagged_texts("evidence", &input.evidence_refs),
        crate::codec::shapes::checks_value(&[
            ("object-ref-bound", "pass"),
            ("pin-source-bound", "pass"),
            ("authority-bound", pass_or_deny(input.has_authority)),
            ("mutable-name-not-gc-proof", "pass"),
        ]),
    ]))
}

// r[impl molten.resources.no_std_retention_and_resources_kernels]
pub fn parse_pin(value: &PackedValue) -> crate::failure::Result<Pin> {
    let message = "expected <retention-pin-v1 ...>";
    let [
        schema,
        object,
        class,
        source,
        reason,
        owner,
        expiry,
        policy,
        evidence,
        checks,
    ] = expect_fields(value, molten_preserves_core::view::FieldLabel("retention-pin-v1"), 10, message)?
    else {
        return Err(crate::failure::KernelError::invalid_harness(message));
    };
    require_schema(
        schema,
        molten_preserves_core::schema::RETENTION_PIN_SCHEMA,
        molten_preserves_core::view::FieldLabel("retention pin schema"),
    )?;
    let (object_ref, object_kind) = parse_object_value(object)?;
    let retention_class = record_string(class, "class")?;
    let source = record_string(source, "source")?;
    let reason = record_string(reason, "reason")?;
    let owner_ref = record_ref(owner, "owner")?;
    let expiry_ref = record_optional_ref(expiry, "expiry")?;
    let policy_refs = record_ref_sequence(policy, "policy")?;
    let evidence_refs = record_ref_sequence(evidence, "evidence")?;
    let checks = parse_checks(checks)?;
    require_check(&checks, "object-ref-bound", molten_preserves_core::view::FieldLabel("retention pin"))?;
    require_check(&checks, "pin-source-bound", molten_preserves_core::view::FieldLabel("retention pin"))?;
    validate_class(&retention_class)?;
    validate_pin_source(&source)?;
    debug_assert!(!object_ref.is_empty());
    debug_assert!(!owner_ref.is_empty());
    Ok(Pin {
        pin_ref: molten_preserves_core::build::canonical_hash(value),
        object_ref,
        object_kind,
        retention_class,
        source,
        reason,
        owner_ref,
        expiry_ref,
        policy_refs,
        evidence_refs,
        value: value.clone(),
    })
}

/// The pin receipt, read against the index after the shell stored `pin` (built from `input`).
// r[impl molten.resources.no_std_retention_and_resources_kernels]
pub fn pin_operation<S: crate::port::Store + ?Sized>(
    store: &S,
    input: &PinInput,
    pin: Pin,
) -> StoreResult<PinOperation, S> {
    let index = crate::holds::reach::reference_index_for_object(store, &crate::holds::reach::IndexQuery {
        object_ref: &pin.object_ref,
        object_kind: &pin.object_kind,
        retained_refs: &[],
        remote_refs: &[],
        is_complete: true,
    })?;
    let diagnostics = if input.has_authority {
        Vec::new()
    } else {
        vec!["pin-authority-missing".to_string()]
    };
    let receipt = crate::holds::verdict::build_receipt(crate::holds::verdict::ReceiptBuildInput {
        decision: pass_or_deny(input.has_authority),
        action: ACTION_PIN,
        object_ref: &pin.object_ref,
        object_kind: &pin.object_kind,
        retention_class: &pin.retention_class,
        requester_ref: &pin.owner_ref,
        index_ref: &index.index_ref,
        pin_refs: core::slice::from_ref(&pin.pin_ref),
        retained_refs: &[],
        remote_refs: &[],
        policy_refs: &pin.policy_refs,
        evidence_refs: &pin.evidence_refs,
        tombstone_ref: None,
        diagnostics: &diagnostics,
    })?;
    debug_assert_eq!(receipt.action, ACTION_PIN);
    debug_assert_eq!(receipt.object_ref, pin.object_ref);
    Ok(PinOperation { pin, receipt })
}

/// Validates an unpin request and reads its pin; an unreadable pin denies as `pin-ref-not-found`.
// r[impl molten.resources.no_std_retention_and_resources_kernels]
pub fn begin_unpin<S: crate::port::Store + ?Sized>(store: &S, input: &UnpinInput<'_>) -> StoreResult<Unpinning, S> {
    require_ref(input.pin_ref, molten_preserves_core::view::FieldLabel("pin ref"))?;
    require_ref(input.requester_ref, molten_preserves_core::view::FieldLabel("requester ref"))?;
    validate_refs(input.policy_refs, "unpin policy ref")?;
    validate_refs(input.evidence_refs, "unpin evidence ref")?;
    let pin_result = crate::port::fetch(store, crate::port::Directory::Pins, input.pin_ref)
        .and_then(|value| parse_pin(&value).map_err(crate::failure::PortError::Kernel));
    let unpinning = match pin_result {
        Ok(pin) if input.has_authority => Unpinning {
            removable_pin_ref: Some(input.pin_ref.to_string()),
            decision: "pass".to_string(),
            object_ref: pin.object_ref,
            object_kind: pin.object_kind,
            retention_class: pin.retention_class,
            diagnostics: Vec::new(),
        },
        Ok(pin) => Unpinning {
            removable_pin_ref: None,
            decision: "deny".to_string(),
            object_ref: pin.object_ref,
            object_kind: pin.object_kind,
            retention_class: pin.retention_class,
            diagnostics: vec!["unpin-authority-missing".to_string()],
        },
        Err(_) => Unpinning {
            removable_pin_ref: None,
            decision: "deny".to_string(),
            object_ref: input.pin_ref.to_string(),
            object_kind: "unknown".to_string(),
            retention_class: CLASS_AUDIT_RECEIPT.to_string(),
            diagnostics: vec!["pin-ref-not-found".to_string()],
        },
    };
    debug_assert!(unpinning.removable_pin_ref.is_none() || input.has_authority);
    debug_assert!(unpinning.decision == "pass" || !unpinning.diagnostics.is_empty());
    Ok(unpinning)
}

/// The unpin receipt, read against the index after the shell removed the pin (when removable).
// r[impl molten.resources.no_std_retention_and_resources_kernels]
pub fn finish_unpin<S: crate::port::Store + ?Sized>(
    store: &S,
    input: &UnpinInput<'_>,
    unpinning: &Unpinning,
) -> StoreResult<crate::holds::verdict::Receipt, S> {
    let index = crate::holds::reach::reference_index_for_object(store, &crate::holds::reach::IndexQuery {
        object_ref: &unpinning.object_ref,
        object_kind: &unpinning.object_kind,
        retained_refs: &[],
        remote_refs: &[],
        is_complete: true,
    })?;
    let receipt = crate::holds::verdict::build_receipt(crate::holds::verdict::ReceiptBuildInput {
        decision: &unpinning.decision,
        action: ACTION_UNPIN,
        object_ref: &unpinning.object_ref,
        object_kind: &unpinning.object_kind,
        retention_class: &unpinning.retention_class,
        requester_ref: input.requester_ref,
        index_ref: &index.index_ref,
        pin_refs: &[input.pin_ref.to_string()],
        retained_refs: &[],
        remote_refs: &[],
        policy_refs: input.policy_refs,
        evidence_refs: input.evidence_refs,
        tombstone_ref: None,
        diagnostics: &unpinning.diagnostics,
    })?;
    debug_assert_eq!(receipt.action, ACTION_UNPIN);
    debug_assert_eq!(receipt.decision, unpinning.decision);
    Ok(receipt)
}

fn validate_pin_input(input: &PinInput) -> crate::failure::Result<()> {
    require_ref(&input.object_ref, molten_preserves_core::view::FieldLabel("retention pin object ref"))?;
    validate_name(&input.object_kind, molten_preserves_core::view::FieldLabel("retention pin object kind"))?;
    validate_class(&input.retention_class)?;
    validate_pin_source(&input.source)?;
    validate_name(&input.reason, molten_preserves_core::view::FieldLabel("retention pin reason"))?;
    require_ref(&input.owner_ref, molten_preserves_core::view::FieldLabel("retention pin owner ref"))?;
    require_optional_ref(input.expiry_ref.as_deref(), "retention pin expiry ref")?;
    validate_refs(&input.policy_refs, "retention pin policy ref")?;
    validate_refs(&input.evidence_refs, "retention pin evidence ref")?;
    if input.policy_refs.is_empty() {
        return Err(crate::failure::KernelError::invalid_harness("retention pin requires policy refs"));
    }
    Ok(())
}
