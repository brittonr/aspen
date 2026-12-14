//! Envelope shell: the envelope lives in the `no_std` dataspace kernel; this module keeps its
//! serde DTO, whose subject and body travel as Preserves text.

pub use molten_dataspace_core::carrier::ActorId;
pub use molten_dataspace_core::carrier::Capability;
pub use molten_dataspace_core::carrier::ContentRef;
pub use molten_dataspace_core::carrier::Envelope;
pub use molten_dataspace_core::carrier::EnvelopeBoundary;
pub use molten_dataspace_core::carrier::EnvelopeInput;
pub use molten_dataspace_core::carrier::EvidenceRef;

type MoltenError = molten_node_host::error::Failure;
type Result<T> = molten_node_host::error::Result<T>;
type RailContentRef = molten_preserves_shell::ContentRef;

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct EnvelopeDto {
    pub version: u16,
    pub sender: ActorId,
    pub subject_preserves: String,
    pub body_preserves: String,
    pub blob_refs: Vec<RailContentRef>,
    pub capabilities: Vec<Capability>,
    pub evidence_refs: Vec<EvidenceRef>,
}

/// Envelope conversions through the text DTO.
pub trait EnvelopeTextBridge: Sized {
    fn from_dto(dto: EnvelopeDto) -> Result<Self>;
    fn to_dto(&self) -> Result<EnvelopeDto>;
}

fn kernel_ref(reference: &RailContentRef) -> Result<ContentRef> {
    ContentRef::parse(reference.as_str()).map_err(|error| MoltenError::invalid_harness(error.to_string()))
}

impl EnvelopeTextBridge for Envelope {
    fn from_dto(dto: EnvelopeDto) -> Result<Self> {
        molten_dataspace_core::carrier::validate_version(dto.version)?;
        let subject = super::runtime_value(&molten_preserves_shell::parse_text(&dto.subject_preserves)?)?;
        let body = super::runtime_value(&molten_preserves_shell::parse_text(&dto.body_preserves)?)?;
        Ok(Self::new(EnvelopeInput {
            sender: dto.sender,
            subject,
            body,
            blob_refs: dto.blob_refs.iter().map(kernel_ref).collect::<Result<Vec<_>>>()?,
            capabilities: dto.capabilities,
            evidence_refs: dto.evidence_refs,
        })?)
    }

    fn to_dto(&self) -> Result<EnvelopeDto> {
        Ok(EnvelopeDto {
            version: self.version,
            sender: self.sender.clone(),
            subject_preserves: molten_preserves_shell::to_text(&super::runtime_value_iovalue(&self.subject)?)?,
            body_preserves: molten_preserves_shell::to_text(&super::runtime_value_iovalue(&self.body)?)?,
            blob_refs: self.blob_refs.iter().cloned().map(RailContentRef::from).collect(),
            capabilities: self.capabilities.clone(),
            evidence_refs: self.evidence_refs.clone(),
        })
    }
}

#[cfg(test)]
mod tests;
