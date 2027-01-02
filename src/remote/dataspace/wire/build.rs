use super::super::*;

// Outbound envelope construction and reference-introduction rechecks.

#[octet::sealed_enum]
pub enum EnvelopeBuild {
    Built(Box<Envelope>),
    Denied {
        receipt_value: IoValue,
        diagnostics: Vec<String>,
    },
}

/// Build using the exact current receiver-owned view. Without a view only
/// reference-free messages (or introducing non-message operations) can build.
pub fn build_envelope(input: EnvelopeInput, session: Option<&SenderSessionView<'_>>) -> Result<Envelope> {
    match build_envelope_with_evidence(input, session)? {
        EnvelopeBuild::Built(envelope) => Ok(*envelope),
        EnvelopeBuild::Denied { receipt_value, .. } => Err(Failure::invalid_harness(format!(
            "remote envelope build denied: {}",
            crate::codec::to_text(&receipt_value)?
        ))),
    }
}

// r[impl molten.runtime_spine.reference_introduction_rule]
pub fn build_envelope_with_evidence(
    input: EnvelopeInput,
    session: Option<&SenderSessionView<'_>>,
) -> Result<EnvelopeBuild> {
    validate_name(&input.from_peer, FieldTag("from peer"))?;
    validate_name(&input.from_actor, FieldTag("from actor"))?;
    validate_name(&input.to_peer, FieldTag("to peer"))?;
    validate_name(&input.topic, FieldTag("topic"))?;
    validate_refs(&input.content_refs, "content ref")?;
    validate_refs(&input.capability_refs, "capability ref")?;
    validate_refs(&input.evidence_refs, "evidence ref")?;
    let diagnostics = outbound_reference_diagnostics(OutboundReferenceInput {
        from_peer: &input.from_peer,
        to_peer: &input.to_peer,
        topic: &input.topic,
        operation: input.operation,
        payload: &input.payload,
        content_refs: &input.content_refs,
        session,
    })?;
    if !diagnostics.is_empty() {
        let envelope_ref = canonical_hash(&envelope_value(&input)?)?;
        let receipt_value = outbound_denial_value(
            OutboundDenialTarget {
                from_peer: &input.from_peer,
                to_peer: &input.to_peer,
                topic: &input.topic,
                envelope_ref: &envelope_ref,
            },
            &diagnostics,
        );
        return Ok(EnvelopeBuild::Denied {
            receipt_value,
            diagnostics,
        });
    }
    let value = envelope_value(&input)?;
    let parsed = parse_envelope(&value)?;
    debug_assert!(diagnostics.is_empty());
    debug_assert!(!parsed.envelope_ref.is_empty());
    Ok(EnvelopeBuild::Built(Box::new(parsed)))
}

/// The routed message fields and live sender view an outbound reference check reads.
struct OutboundReferenceInput<'a> {
    from_peer: &'a str,
    to_peer: &'a str,
    topic: &'a str,
    operation: Operation,
    payload: &'a IoValue,
    content_refs: &'a [String],
    session: Option<&'a SenderSessionView<'a>>,
}

fn outbound_reference_diagnostics(input: OutboundReferenceInput<'_>) -> Result<Vec<String>> {
    let OutboundReferenceInput {
        from_peer,
        to_peer,
        topic,
        operation,
        payload,
        content_refs,
        session,
    } = input;
    let mut diagnostics = Vec::new();
    if operation == Operation::Message {
        let carried = message_references(payload, content_refs)?;
        let introduced = match session {
            Some(view) => match view.introduced_for(KeyParts {
                sender: from_peer,
                receiver: to_peer,
                topic,
            }) {
                Ok(introduced) => introduced,
                Err(error) => {
                    diagnostics.push(error.to_string());
                    IntroducedReferences::default()
                }
            },
            None => IntroducedReferences::default(),
        };
        diagnostics.extend(
            introduced
                .unknown(&carried)
                .into_iter()
                .map(|reference| format!("message carries unintroduced reference {reference}")),
        );
    }
    debug_assert!(!from_peer.is_empty());
    debug_assert!(!topic.is_empty());
    Ok(diagnostics)
}

struct OutboundDenialTarget<'a> {
    from_peer: &'a str,
    to_peer: &'a str,
    topic: &'a str,
    envelope_ref: &'a str,
}

fn outbound_denial_value(target: OutboundDenialTarget<'_>, diagnostics: &[String]) -> IoValue {
    record("remote-dataspace-envelope-build-denial-v1", vec![
        string("molten.remote-dataspace.envelope-build-denial.v1"),
        string("deny"),
        string(target.from_peer),
        string(target.to_peer),
        string(target.topic),
        string(target.envelope_ref),
        sequence(diagnostics.iter().map(string).collect()),
    ])
}

/// Recheck imported or previously built artifacts immediately before publication.
/// A successful earlier build is not a source-currentness or publication receipt.
pub fn outbound_envelope_denial(
    envelope: &Envelope,
    session: Option<&SenderSessionView<'_>>,
) -> Result<Option<IoValue>> {
    let parsed = parse_envelope(&envelope.value)?;
    let diagnostics = if parsed != *envelope {
        vec!["envelope fields differ from canonical wire value".to_owned()]
    } else {
        outbound_reference_diagnostics(OutboundReferenceInput {
            from_peer: &parsed.from_peer,
            to_peer: &parsed.to_peer,
            topic: &parsed.topic,
            operation: parsed.operation,
            payload: &parsed.payload,
            content_refs: &parsed.content_refs,
            session,
        })?
    };
    let denial = (!diagnostics.is_empty()).then(|| {
        outbound_denial_value(
            OutboundDenialTarget {
                from_peer: &parsed.from_peer,
                to_peer: &parsed.to_peer,
                topic: &parsed.topic,
                envelope_ref: &parsed.envelope_ref,
            },
            &diagnostics,
        )
    });
    debug_assert!(!parsed.envelope_ref.is_empty());
    debug_assert_eq!(denial.is_some(), !diagnostics.is_empty());
    Ok(denial)
}

pub(in super::super) fn require_outbound_envelope(
    envelope: &Envelope,
    session: Option<&SenderSessionView<'_>>,
) -> Result<()> {
    if let Some(receipt) = outbound_envelope_denial(envelope, session)? {
        return Err(Failure::invalid_harness(format!(
            "remote envelope publication denied: {}",
            crate::codec::to_text(&receipt)?
        )));
    }
    Ok(())
}

pub fn assert_envelope(input: AssertEnvelopeInput<'_>) -> Result<Envelope> {
    build_envelope(
        EnvelopeInput {
            from_peer: input.from_peer.to_owned(),
            from_actor: input.from_actor.to_owned(),
            to_peer: input.to_peer.to_owned(),
            topic: input.topic.to_owned(),
            operation: Operation::Assert,
            payload: input.payload,
            content_refs: Vec::new(),
            capability_refs: input.capability_refs,
            evidence_refs: input.evidence_refs,
        },
        None,
    )
}

/// Construct untrusted incoming wire data for receiver tests. Never a sender
/// admission path; deliberately absent from production builds.
#[cfg(test)]
pub(crate) fn incoming_envelope_fixture(input: EnvelopeInput) -> Result<Envelope> {
    parse_envelope(&envelope_value(&input)?)
}
