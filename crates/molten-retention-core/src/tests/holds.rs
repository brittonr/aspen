// r[verify molten.resources.no_std_retention_and_resources_kernels]

use molten_preserves_core::model::*;

use super::*;
use crate::failure::*;
use crate::holds::anchor::*;
use crate::holds::frame::*;
use crate::holds::judge::*;
use crate::holds::reach::*;
use crate::holds::standing::*;
use crate::holds::verdict::*;
use crate::port::*;
use crate::vocab::*;

mod boundary;
mod judgment;

const KIND: &str = "encrypted-ref";

fn pin_input(label: &str, has_authority: bool) -> PinInput {
    PinInput {
        object_ref: token(&format!("{label}-object")),
        object_kind: KIND.to_string(),
        retention_class: CLASS_PRIVATE_SECRET_REF.to_string(),
        source: SOURCE_SECRET_REDACTION.to_string(),
        reason: "private repro reveal pending".to_string(),
        owner_ref: token("owner"),
        expiry_ref: None,
        policy_refs: vec![token("policy")],
        evidence_refs: vec![token("evidence")],
        has_authority,
    }
}

fn stored_pin(store: &mut MemoryStore, input: &PinInput) -> Pin {
    let pin = parse_pin(&pin_value(input).expect("pin value")).expect("parse pin");
    store.insert(Directory::Pins, &pin.value);
    pin
}

fn query(object_ref: &str) -> IndexQuery<'_> {
    IndexQuery {
        object_ref,
        object_kind: KIND,
        retained_refs: &[],
        remote_refs: &[],
        is_complete: true,
    }
}

fn unpin_request<'a>(pin_ref: &'a str, refs: &'a [String], has_authority: bool) -> UnpinInput<'a> {
    UnpinInput {
        pin_ref,
        requester_ref: pin_ref,
        policy_refs: refs,
        evidence_refs: refs,
        has_authority,
    }
}

#[test]
fn class_profile_round_trips_and_names_missing_hooks() {
    let input = ClassProfileInput {
        class_name: CLASS_PRIVATE_SECRET_REF.to_string(),
        minimum_age_seconds: 0,
        maximum_age_seconds: Some(86_400),
        deletion_authority_ref: token("authority"),
        policy_refs: vec![token("policy")],
        has_secret_redaction_hook: false,
        has_remote_gc_plan: false,
        can_compact: true,
    };
    let value = class_profile_value(&input).expect("class value");
    let profile = parse_class_profile(&value).expect("parse class");
    assert_eq!(profile.profile_ref, molten_preserves_core::build::canonical_hash(&value));
    assert_eq!(profile.maximum_age_seconds, Some(86_400));
    assert_eq!(profile.diagnostics, ["private-secret-redaction-hook-missing", "remote-gc-plan-not-declared"]);
}

#[test]
fn class_profile_denies_inverted_age_window_and_missing_policy() {
    let mut input = ClassProfileInput {
        class_name: CLASS_DEBUG_TRACE.to_string(),
        minimum_age_seconds: 10,
        maximum_age_seconds: Some(5),
        deletion_authority_ref: token("authority"),
        policy_refs: vec![token("policy")],
        has_secret_redaction_hook: true,
        has_remote_gc_plan: true,
        can_compact: false,
    };
    let inverted = KernelError::invalid_harness("retention maximum age cannot be below minimum age");
    assert_eq!(class_profile_value(&input), Err(inverted));
    input.policy_refs.clear();
    let unbound = KernelError::invalid_harness("retention class profile requires policy refs");
    assert_eq!(class_profile_value(&input), Err(unbound));
}

#[test]
fn pin_operation_receipts_the_indexed_pin() {
    let mut store = MemoryStore::default();
    let input = pin_input("pinned", true);
    let pin = stored_pin(&mut store, &input);
    let operation = pin_operation(&store, &input, pin.clone()).expect("pin operation");
    let index = reference_index_for_object(&store, &query(&pin.object_ref)).expect("index");
    assert_eq!(index.pin_refs, std::slice::from_ref(&pin.pin_ref));
    assert_eq!(pins_for_object(&store, &pin.object_ref).expect("pins"), std::slice::from_ref(&pin));
    assert_eq!(operation.pin, pin);
    assert_eq!(operation.receipt.decision, "pass");
    assert_eq!(operation.receipt.action, ACTION_PIN);
    assert_eq!(operation.receipt.index_ref, index.index_ref);
    assert_eq!(operation.receipt.requester_ref, input.owner_ref);
    assert!(operation.receipt.diagnostics.is_empty());
}

#[test]
fn pin_without_authority_is_denied() {
    let mut store = MemoryStore::default();
    let input = pin_input("unauthorized", false);
    let pin = stored_pin(&mut store, &input);
    let operation = pin_operation(&store, &input, pin).expect("pin operation");
    assert_eq!(operation.receipt.decision, "deny");
    assert_eq!(operation.receipt.diagnostics, ["pin-authority-missing"]);
}

#[test]
fn pin_value_denies_missing_policy_and_unknown_source() {
    let mut input = pin_input("unbound", true);
    input.source = "hunch".to_string();
    assert_eq!(pin_value(&input), Err(KernelError::invalid_harness("unsupported retention pin source hunch")));
    input.source = SOURCE_OPERATOR_HOLD.to_string();
    input.policy_refs.clear();
    assert_eq!(pin_value(&input), Err(KernelError::invalid_harness("retention pin requires policy refs")));
}

#[test]
fn unpin_with_authority_releases_the_pin() {
    let mut store = MemoryStore::default();
    let pin = stored_pin(&mut store, &pin_input("released", true));
    let refs = vec![token("policy")];
    let request = unpin_request(&pin.pin_ref, &refs, true);
    let unpinning = begin_unpin(&store, &request).expect("begin unpin");
    assert_eq!(unpinning.removable_pin_ref.as_deref(), Some(pin.pin_ref.as_str()));
    assert_eq!(unpinning.decision, "pass");
    store.remove(Directory::Pins, &pin.pin_ref);
    let receipt = finish_unpin(&store, &request, &unpinning).expect("finish unpin");
    let index = reference_index_for_object(&store, &query(&pin.object_ref)).expect("index");
    assert!(index.pin_refs.is_empty());
    assert_eq!(receipt.index_ref, index.index_ref);
    assert_eq!(receipt.action, ACTION_UNPIN);
    assert_eq!(receipt.pin_refs, std::slice::from_ref(&pin.pin_ref));
    assert_eq!(receipt.decision, "pass");
}

#[test]
fn unpin_without_authority_keeps_the_pin() {
    let mut store = MemoryStore::default();
    let pin = stored_pin(&mut store, &pin_input("kept", true));
    let refs = vec![token("policy")];
    let unpinning = begin_unpin(&store, &unpin_request(&pin.pin_ref, &refs, false)).expect("begin unpin");
    assert_eq!(unpinning.removable_pin_ref, None);
    assert_eq!(unpinning.decision, "deny");
    assert_eq!(unpinning.diagnostics, ["unpin-authority-missing"]);
    assert_eq!(unpinning.object_ref, pin.object_ref);
}

#[test]
fn unpin_of_an_unknown_pin_denies_as_not_found() {
    let store = MemoryStore::default();
    let missing = token("missing-pin");
    let refs = Vec::new();
    let request = unpin_request(&missing, &refs, true);
    let unpinning = begin_unpin(&store, &request).expect("begin unpin");
    assert_eq!(unpinning, Unpinning {
        removable_pin_ref: None,
        decision: "deny".to_string(),
        object_ref: missing.clone(),
        object_kind: "unknown".to_string(),
        retention_class: CLASS_AUDIT_RECEIPT.to_string(),
        diagnostics: vec!["pin-ref-not-found".to_string()],
    });
    let receipt = finish_unpin(&store, &request, &unpinning).expect("finish unpin");
    assert_eq!(receipt.object_ref, missing);
    assert_eq!(receipt.diagnostics, ["pin-ref-not-found"]);
}

#[test]
fn unpin_denies_a_malformed_requester() {
    let store = MemoryStore::default();
    let pin_ref = token("pin");
    let request = UnpinInput {
        requester_ref: "bad",
        ..unpin_request(&pin_ref, &[], true)
    };
    let error = begin_unpin(&store, &request).expect_err("malformed requester");
    assert_eq!(
        error.to_string(),
        "invalid harness artifact: requester ref must be a canonical content ref: invalid harness artifact: content ref must start with blake3:, got bad"
    );
}
