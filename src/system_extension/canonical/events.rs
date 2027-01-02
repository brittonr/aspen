pub(crate) struct CallbackEventInput<'a> {
    pub(crate) callback: super::CallbackKind,
    pub(crate) generation: u64,
    pub(crate) sequence: u64,
    pub(crate) payload_ref: Option<&'a str>,
    pub(crate) logical_tick: u64,
    pub(crate) deadline_tick: u64,
}

pub(crate) fn callback_event_value(input: CallbackEventInput<'_>) -> preserves::IOValue {
    let CallbackEventInput {
        callback,
        generation,
        sequence,
        payload_ref,
        logical_tick,
        deadline_tick,
    } = input;
    crate::codec::record("system-extension-callback-event-v1", vec![
        crate::codec::string(super::SYSTEM_EXTENSION_CALLBACK_SCHEMA),
        super::inspect::field("callback", crate::codec::string(callback.as_str())),
        super::inspect::field("generation", crate::codec::u64_value(generation)),
        super::inspect::field("sequence", crate::codec::u64_value(sequence)),
        super::inspect::field("payload-ref", super::inspect::optional_string(payload_ref)),
        super::inspect::field("logical-tick", crate::codec::u64_value(logical_tick)),
        super::inspect::field("deadline-tick", crate::codec::u64_value(deadline_tick)),
    ])
}

impl super::CallbackReceipt {
    /// The bounded diagnostic code this receipt recorded for a failed dispatch.
    ///
    /// A redacted denial names the branch only; the decision and its code are the receipt's own
    /// admitted fields, so a failed activation can report which check refused it.
    pub fn diagnostic(&self) -> Option<String> {
        use preserves::ValueImpl as _;
        const FIELDS: usize = 16;
        let fields = self.value.collect_simple_record("system-extension-callback-receipt-v1", Some(FIELDS))?;
        fields.iter().find_map(|field| diagnostic_field_value(&field))?
    }
}

fn diagnostic_field_value(field: &preserves::Value<preserves::IOValue>) -> Option<Option<String>> {
    use preserves::ValueImpl as _;
    let record = field.collect_simple_record("diagnostic", Some(1))?;
    let value = record.iter().next()?;
    let diagnostic = value
        .collect_simple_record("some", Some(1))
        .and_then(|some| some.iter().next().and_then(|item| item.as_string().map(|text| text.to_string())));
    Some(diagnostic)
}

pub(super) fn execution_binding_value(
    input: &super::catalog::CallbackReceiptInput<'_>,
    output_refs: &[String],
    effect_refs: &[String],
) -> preserves::IOValue {
    crate::codec::record("system-extension-execution-binding-v1", vec![
        crate::codec::string(super::SYSTEM_EXTENSION_EXECUTION_BINDING_SCHEMA),
        super::inspect::field("manifest-ref", crate::codec::string(input.manifest_ref)),
        super::inspect::field("execution-profile", crate::codec::string(input.execution_profile.as_str())),
        super::inspect::field("callback", crate::codec::string(input.invocation.callback.as_str())),
        super::inspect::field("generation", crate::codec::u64_value(input.invocation.generation.get())),
        super::inspect::field("sequence", crate::codec::u64_value(input.invocation.sequence)),
        super::inspect::field("event-ref", crate::codec::string(&input.invocation.event_ref)),
        super::inspect::field("decision", crate::codec::string(input.decision.as_str())),
        super::inspect::field("output-refs", super::inspect::strings_value(output_refs.iter().map(String::as_str))),
        super::inspect::field("effect-refs", super::inspect::strings_value(effect_refs.iter().map(String::as_str))),
        super::inspect::checks_value(&[
            "executor-invoked",
            "profile-matched",
            "generation-matched",
            "outcome-validated-before-effect-release",
        ]),
    ])
}
