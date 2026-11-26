//! Carries a protocol message across the remote dataspace.
//!
//! This binding stays in the shell: the remote dataspace parses protocol messages it receives, so a
//! kernel-side caller of `remote_dataspace` would close a dependency cycle through a Redb and Iroh
//! shell.

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProtocolRemoteEnvelopeInput {
    pub from_peer: String,
    pub from_actor: String,
    pub to_peer: String,
    pub topic: String,
    pub message: preserves::IOValue,
    pub capability_refs: Vec<String>,
    pub evidence_refs: Vec<String>,
}

/// A remote envelope carrying a parsed protocol message, bound to the sender session when given.
/// The envelope carries the message value as given, after it parses as a protocol message.
pub fn protocol_message_remote_envelope_with_evidence(
    input: ProtocolRemoteEnvelopeInput,
    session: Option<&crate::remote_dataspace::SenderSessionView<'_>>,
) -> crate::error::Result<crate::remote_dataspace::EnvelopeBuild> {
    super::parse_protocol_message(&crate::preserves_rail::packed_from_iovalue(&input.message)?)?;
    crate::remote_dataspace::build_envelope_with_evidence(
        crate::remote_dataspace::EnvelopeInput {
            from_peer: input.from_peer,
            from_actor: input.from_actor,
            to_peer: input.to_peer,
            topic: input.topic,
            operation: crate::remote_dataspace::Operation::Message,
            payload: input.message,
            content_refs: Vec::new(),
            capability_refs: input.capability_refs,
            evidence_refs: input.evidence_refs,
        },
        session,
    )
}
