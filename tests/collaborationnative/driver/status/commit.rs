//! Read actual cached completion and freshly authorized proposal values after owner shutdown.

use preserves::ValueImpl;

pub(super) fn materialize(
    fixture: &crate::producer::Node,
    native: &molten::system_extension::GuestInstanceRecord,
    effect: &str,
) -> crate::producer::Result<(preserves::IOValue, preserves::IOValue)> {
    let mut effects = native.completed_operations.iter().filter(|operation| {
        operation.kind == molten::system_extension::GuestOperationKind::Effect && operation.parent_ref == effect
    });
    let completed = effects.next().ok_or("actual terminal effect missing")?;
    if effects.next().is_some()
        || completed.state != molten::system_extension::GuestOperationState::Terminal
        || !native.completed_operation_refs.contains(&completed.operation_ref)
    {
        return Err("the actual effect is duplicated, nonterminal or lacks consumed completion".into());
    }
    let terminal = completed.terminal_ref.as_deref().ok_or("actual effect output missing")?;
    let value = find_completion(fixture, native, EffectOutputRefs {
        effect,
        output: terminal,
    })?;
    let fields = molten::codec::simple_record_fields(&value, "system-extension-effect-completion-v2", 11)?;
    let output = inline(&molten::codec::value_to_iovalue(&fields[9]), terminal)?;
    debug_assert!(!terminal.is_empty());
    debug_assert!(value.is_record());
    Ok((output, value))
}

#[derive(Clone, Copy)]
pub(in crate::driver) struct EffectOutputRefs<'a> {
    pub(in crate::driver) effect: &'a str,
    pub(in crate::driver) output: &'a str,
}

pub(in crate::driver) fn find_completion(
    fixture: &crate::producer::Node,
    native: &molten::system_extension::GuestInstanceRecord,
    refs: EffectOutputRefs<'_>,
) -> crate::producer::Result<preserves::IOValue> {
    let values = fixture
        .root
        .ledger()?
        .open_subdir(&molten::node_state::RelativePath::parse(&fixture.runtime.callback_namespace)?)?
        .open_subdir(&molten::node_state::RelativePath::parse("values")?)?;
    let entries = values.list_entries()?;
    if entries.len() > 1024 {
        return Err("actual callback cache exceeds the fixture observation bound".into());
    }
    let mut found = None;
    for entry in entries {
        // Only regular immutable values are candidates. Failed publication may leave a blocked leaf;
        // this observer neither follows it nor treats the surrounding cache as an integrity proof.
        if entry.kind != molten::node_state::EntryKind::RegularFile {
            continue;
        }
        let Some(digest) = entry.name.strip_suffix(".preserves") else {
            continue;
        };
        let reference = format!("blake3:{digest}");
        molten::codec::validate_content_ref(&reference)?;
        let bytes = values.read(&entry.path, molten::collaboration_scope::MAX_RECORD_BYTES)?;
        if molten::codec::content_ref_from_bytes(&bytes) != reference {
            return Err("actual cached value identity mismatched its immutable address".into());
        }
        // Callback values are opaque bytes; only canonical records can be completion candidates.
        let Ok(value) = molten::codec::parse_canonical_bytes(&bytes) else {
            continue;
        };
        if matches_completion(&value, native, refs)? && found.replace(value).is_some() {
            return Err("native effect has multiple matching cached completions".into());
        }
    }
    let value = found.ok_or("actual cached completion for the terminal native effect is absent")?;
    debug_assert!(value.is_record());
    debug_assert!(!refs.output.is_empty());
    Ok(value)
}

fn matches_completion(
    value: &preserves::IOValue,
    native: &molten::system_extension::GuestInstanceRecord,
    refs: EffectOutputRefs<'_>,
) -> crate::producer::Result<bool> {
    let EffectOutputRefs { effect, output } = refs;
    let Some(fields) = value.collect_simple_record("system-extension-effect-completion-v2", Some(11)) else {
        return Ok(false);
    };
    if molten::codec::record_string_field(&fields[5], molten::codec::RecordField {
        record: "request-ref",
        field: "completion request",
    })? != effect
        || molten::codec::record_string_field(&fields[8], molten::codec::RecordField {
            record: "output-ref",
            field: "completion output",
        })? != output
    {
        return Ok(false);
    }
    if molten::codec::required_string_field(&fields[0], "completion schema")?
        != molten::system_extension::SYSTEM_EXTENSION_EFFECT_COMPLETION_SCHEMA
    {
        return Err("actual cached completion schema differs".into());
    }
    let binding = molten::codec::record_string_field(&fields[2], molten::codec::RecordField {
        record: "binding-ref",
        field: "completion binding",
    })?;
    let generation = fields[6].collect_simple_record("generation", Some(1)).ok_or("completion generation")?;
    let generation = crate::driver::operations::wire::number(&generation[0])?;
    let operation_ref = molten_core::system_extension::guest_identity_ref(&[
        "native-effect-operation-v2",
        effect,
        &binding,
        &generation.to_string(),
    ]);
    if !native.completed_operations.iter().any(|operation| {
        operation.kind == molten::system_extension::GuestOperationKind::Effect
            && operation.operation_ref == operation_ref
            && operation.parent_ref == effect
            && operation.generation.get() == generation
            && operation.terminal_ref.as_deref() == Some(output)
            && operation.state == molten::system_extension::GuestOperationState::Terminal
    }) {
        return Ok(false);
    }
    let receipt = molten::codec::record_string_field(&fields[1], molten::codec::RecordField {
        record: "callback-receipt-ref",
        field: "request callback",
    })?;
    if !native.completed_operations.iter().any(|operation| {
        operation.kind == molten::system_extension::GuestOperationKind::Ingress
            && operation.parent_ref == effect
            && operation.terminal_ref.as_deref() == Some(receipt.as_str())
            && operation.state == molten::system_extension::GuestOperationState::Terminal
    }) {
        return Err("actual completion does not link the exact native Request callback".into());
    }
    debug_assert!(!operation_ref.is_empty());
    debug_assert!(!receipt.is_empty());
    Ok(true)
}

pub(in crate::driver) fn inline(
    value: &preserves::IOValue,
    output_ref: &str,
) -> crate::producer::Result<preserves::IOValue> {
    let fields = molten::codec::simple_record_fields(value, "output-value", 1)?;
    let optional = molten::codec::value_to_iovalue(&fields[0]);
    let fields = molten::codec::simple_record_fields(&optional, "some", 1)?;
    let materialized = molten::codec::value_to_iovalue(&fields[0]);
    let fields = molten::codec::simple_record_fields(&materialized, "native-callback-value-v2", 2)?;
    if molten::codec::required_string_field(&fields[0], "inline output ref")? != output_ref {
        return Err("inline completion output reference differs from native terminal output".into());
    }
    let values = molten::codec::required_sequence_field(&fields[1], "inline output bytes")?;
    if u64::try_from(values.len())? > molten::collaboration_scope::MAX_RECORD_BYTES {
        return Err("inline provider output exceeds the admitted bound".into());
    }
    let bytes = values
        .as_slice()
        .iter()
        .map(|value| Ok(u8::try_from(crate::driver::operations::wire::number(value)?)?))
        .collect::<crate::producer::Result<Vec<_>>>()?;
    if molten::codec::content_ref_from_bytes(&bytes) != output_ref {
        return Err("inline provider output bytes differ from the native terminal identity".into());
    }
    debug_assert_eq!(molten::codec::content_ref_from_bytes(&bytes), output_ref);
    debug_assert!(
        u64::try_from(bytes.len()).is_ok_and(|length| length <= molten::collaboration_scope::MAX_RECORD_BYTES)
    );
    Ok(molten::codec::parse_canonical_bytes(&bytes)?)
}

fn cached(fixture: &crate::producer::Node, reference: &str) -> crate::producer::Result<preserves::IOValue> {
    let namespace = fixture
        .root
        .ledger()?
        .open_subdir(&molten::node_state::RelativePath::parse(&fixture.runtime.callback_namespace)?)?;
    let mut values = molten::system_extension::CapabilityCallbackValuePort::new(namespace)?;
    let value = molten::system_extension::NativeCallbackValuePort::materialize(
        &mut values,
        reference,
        molten::collaboration_scope::MAX_RECORD_BYTES,
    )
    .map_err(|error| format!("actual cached value unavailable: {error:?}"))?;
    Ok(molten::codec::parse_canonical_bytes(&value.bytes)?)
}

pub(in crate::driver) fn require(
    fixture: &crate::producer::Node,
    intent: &crate::driver::operations::Intent,
    committed: &preserves::IOValue,
    state: &molten::collaboration_scope::State,
) -> crate::producer::Result<preserves::IOValue> {
    let fields = molten::codec::simple_record_fields(committed, "collaboration-committed-command-v1", 8)?;
    for (index, expected) in [
        (0, intent.prepared.effect_ref.as_str()),
        (2, intent.prepared.request.reference.as_str()),
    ] {
        if molten::codec::required_string_field(&fields[index], "committed command identity")? != expected {
            return Err("actual committed command differs from the intended request".into());
        }
    }
    let proposal = require_proposal(fixture, intent, &crate::driver::operations::wire::text(&fields[1])?)?;
    let state_ref = molten::collaboration_scope::validated_state_ref(state)?;
    if molten::codec::required_string_field(&fields[5], "committed state")? != state_ref.as_str()
        || molten::codec::canonical_hash(&molten::codec::value_to_iovalue(&fields[4]))?
            != molten::codec::required_string_field(&fields[3], "application receipt")?
    {
        return Err("committed result differs from the actual durable application".into());
    }
    let position = molten::codec::value_to_iovalue(&fields[6]);
    let position = molten::codec::simple_record_fields(&position, "collaboration-live-commit-position-v1", 7)?;
    let index = crate::driver::operations::wire::number(&position[2])?;
    let has_valid_indexes = index > 0
        && crate::driver::operations::wire::number(&position[3])? >= index
        && crate::driver::operations::wire::number(&position[4])? >= index;
    let is_group_position_match = state.currentness.committed_index >= index
        && crate::driver::operations::wire::text(&position[0])? == fixture.runtime.replica.group_binding_ref
        && crate::driver::operations::wire::number(&position[1])? == fixture.runtime.group.service_generation;
    if !has_valid_indexes || !is_group_position_match {
        return Err("the actual Raft position does not establish this applied command".into());
    }
    for field in [5, 6] {
        molten::codec::validate_content_ref(&crate::driver::operations::wire::text(&position[field])?)?;
    }
    debug_assert!(index > 0);
    debug_assert!(proposal.is_record());
    Ok(proposal)
}

pub(in crate::driver) fn require_proposal(
    fixture: &crate::producer::Node,
    intent: &crate::driver::operations::Intent,
    reference: &str,
) -> crate::producer::Result<preserves::IOValue> {
    let value = cached(fixture, reference)?;
    let fields = molten::codec::simple_record_fields(&value, "collaboration-command-v1", 2)?;
    let request = molten::collaboration_scope::parse_mutation_request(&molten::codec::value_to_iovalue(&fields[0]))?;
    if request != intent.prepared.request {
        return Err("freshly authorized proposal substituted the exact intended mutation".into());
    }
    let decisions = molten::codec::required_sequence_field(&fields[1], "actual scope decisions")?;
    if decisions.len() != 1 {
        return Err("actual create proposal must carry the one required scope policy decision".into());
    }
    let decision = molten::collaboration_scope::parse_decision(&molten::codec::value_to_iovalue(&decisions[0]))?;
    let is_request_subject_match =
        decision.is_allowed && decision.request == request.reference && decision.subject == request.actor;
    let is_policy_scope_match = decision.currentness == request.currentness
        && decision.policy == molten::collaboration_scope::policy_ref(crate::driver::setup::SCOPE_POLICY)?
        && decision.ability == molten::collaboration_scope::Ability::Create;
    if !is_request_subject_match || !is_policy_scope_match {
        return Err("actual proposal lacks its exact allowed current create-scope decision".into());
    }
    debug_assert!(decision.is_allowed);
    debug_assert_eq!(request, intent.prepared.request);
    Ok(value)
}
