//! Runtime envelopes: a sender, a subject and body value, and bounded refs and capabilities.
//!
//! Text rendering of the subject and body (the serde DTO) stays in the `molten` shell.

mod checked;

pub use checked::ActorId;
pub use checked::Capability;
pub use checked::EvidenceRef;
use molten_preserves_core::build::canonical_hash;
use molten_preserves_core::build::record;
use molten_preserves_core::build::refs_sequence;
use molten_preserves_core::build::string;
use molten_preserves_core::build::u64_value;
pub use molten_preserves_core::identity::ContentRef;
use molten_preserves_core::model::PackedValue;

use crate::error::DataspaceError;
use crate::error::Result;
use crate::value::RuntimeValue;

pub const ENVELOPE_VERSION: u16 = 1;
const MAX_REF_LIST_ITEMS: usize = 256;
const MAX_ACTOR_ID_BYTES: usize = 256;
const MAX_CAPABILITY_BYTES: usize = 512;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Envelope {
    pub version: u16,
    pub sender: ActorId,
    pub subject: RuntimeValue,
    pub body: RuntimeValue,
    pub blob_refs: Vec<ContentRef>,
    pub capabilities: Vec<Capability>,
    pub evidence_refs: Vec<EvidenceRef>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EnvelopeBoundary {
    pub envelope_ref: String,
    pub subject_ref: String,
    pub body_ref: String,
    pub blob_refs: Vec<ContentRef>,
    pub evidence_refs: Vec<EvidenceRef>,
}

pub struct EnvelopeInput {
    pub sender: ActorId,
    pub subject: RuntimeValue,
    pub body: RuntimeValue,
    pub blob_refs: Vec<ContentRef>,
    pub capabilities: Vec<Capability>,
    pub evidence_refs: Vec<EvidenceRef>,
}

impl Envelope {
    pub fn new(input: EnvelopeInput) -> Result<Self> {
        validate_ref_list_len("blob refs", input.blob_refs.len())?;
        validate_ref_list_len("capabilities", input.capabilities.len())?;
        validate_ref_list_len("evidence refs", input.evidence_refs.len())?;
        Ok(Self {
            version: ENVELOPE_VERSION,
            sender: input.sender,
            subject: input.subject,
            body: input.body,
            blob_refs: input.blob_refs,
            capabilities: input.capabilities,
            evidence_refs: input.evidence_refs,
        })
    }

    pub fn to_value(&self) -> PackedValue {
        record("runtime-envelope-v1", vec![
            u64_value(u64::from(self.version)),
            record("sender", vec![string(self.sender.as_str())]),
            record("subject", vec![self.subject.as_packed().clone()]),
            record("body", vec![self.body.as_packed().clone()]),
            labelled_refs("blob-refs", self.blob_refs.iter().map(ContentRef::as_str)),
            labelled_refs("capabilities", self.capabilities.iter().map(Capability::as_str)),
            labelled_refs("evidence-refs", self.evidence_refs.iter().map(EvidenceRef::as_str)),
        ])
    }

    pub fn canonical_bytes(&self) -> Vec<u8> {
        molten_preserves_core::writer::encode_canonical(&self.to_value())
    }

    pub fn canonical_hash(&self) -> String {
        canonical_hash(&self.to_value())
    }

    pub fn boundary(&self) -> EnvelopeBoundary {
        EnvelopeBoundary {
            envelope_ref: self.canonical_hash(),
            subject_ref: self.subject.value_ref().to_string(),
            body_ref: self.body.value_ref().to_string(),
            blob_refs: self.blob_refs.clone(),
            evidence_refs: self.evidence_refs.clone(),
        }
    }

    /// Revalidates every bounded field, not only list lengths: version, sender, each capability,
    /// and each blob and evidence ref must satisfy the same parsers as construction and
    /// deserialization.
    // r[impl molten.runtime_spine.admission_and_capability_hardening]
    pub fn validate_core(&self) -> Result<EnvelopeBoundary> {
        validate_version(self.version)?;
        validate_ref_list_len("blob refs", self.blob_refs.len())?;
        validate_ref_list_len("capabilities", self.capabilities.len())?;
        validate_ref_list_len("evidence refs", self.evidence_refs.len())?;
        ActorId::parse(self.sender.as_str())?;
        for capability in &self.capabilities {
            Capability::parse(capability.as_str())?;
        }
        for reference in &self.blob_refs {
            crate::error::validate_content_ref(reference.as_str())?;
        }
        for reference in &self.evidence_refs {
            EvidenceRef::parse(reference.as_str())?;
        }
        Ok(self.boundary())
    }
}

/// Admits only the current envelope version.
pub fn validate_version(version: u16) -> Result<()> {
    if version == ENVELOPE_VERSION {
        return Ok(());
    }
    Err(DataspaceError::Envelope(format!(
        "unsupported envelope version {version}, expected {ENVELOPE_VERSION}"
    )))
}

fn validate_nonempty_token(label: &str, value: &str, max_bytes: usize) -> Result<()> {
    if value.is_empty() {
        return Err(DataspaceError::Envelope(format!("{label} must not be empty")));
    }
    if value.len() > max_bytes {
        return Err(DataspaceError::Envelope(format!("{label} exceeds {max_bytes} bytes")));
    }
    Ok(())
}

fn validate_ref_list_len(label: &str, len: usize) -> Result<()> {
    if len > MAX_REF_LIST_ITEMS {
        return Err(DataspaceError::Envelope(format!("{label} exceeds {MAX_REF_LIST_ITEMS} items")));
    }
    Ok(())
}

/// `<{label} ["..." ...]>`.
fn labelled_refs<'a>(label: &str, refs: impl Iterator<Item = &'a str>) -> PackedValue {
    record(label, vec![refs_sequence(&refs.collect::<Vec<_>>())])
}

#[cfg(test)]
mod tests;
