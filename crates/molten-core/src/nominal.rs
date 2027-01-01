//! Nominal reference domains for admitted authority and artifact values.
//!
//! Constructors validate category syntax only. They do not grant authority.
//!
//! r[impl molten.authority.nominal_references.types]
//! r[impl molten.authority.nominal_references.validation]
//! r[impl molten.authority.nominal_references.compile_time]
//! r[impl molten.authority.nominal_references.authority_tests]

#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;
const MAX_ENTITY_REF_BYTES: usize = 256;
const BLAKE3_PREFIX: &str = "blake3:";
const BLAKE3_HEX_BYTES: usize = 64;

pub trait ReferenceDomain {
    const NAME: &'static str;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReferenceError {
    Empty {
        domain: &'static str,
    },
    TooLong {
        domain: &'static str,
        actual: usize,
        maximum: usize,
    },
    InvalidSpelling {
        domain: &'static str,
    },
    UnsupportedAlgorithm {
        domain: &'static str,
    },
    WrongDigestLength {
        domain: &'static str,
        actual: usize,
        expected: usize,
    },
    UnknownRole {
        role: String,
    },
}

#[derive(Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct EntityRef<D: ReferenceDomain> {
    value: String,
    marker: core::marker::PhantomData<D>,
}

impl<D: ReferenceDomain> Clone for EntityRef<D> {
    fn clone(&self) -> Self {
        Self {
            value: self.value.clone(),
            marker: core::marker::PhantomData,
        }
    }
}

impl<D: ReferenceDomain> EntityRef<D> {
    pub fn new(value: impl Into<String>) -> Result<Self, ReferenceError> {
        let value = value.into();
        checks::validate_entity::<D>(&value)?;
        Ok(Self {
            value,
            marker: core::marker::PhantomData,
        })
    }

    pub fn as_str(&self) -> &str {
        &self.value
    }

    pub const fn domain(&self) -> &'static str {
        D::NAME
    }

    pub fn into_string(self) -> String {
        self.value
    }
}

#[derive(Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CanonicalRef<D: ReferenceDomain> {
    value: String,
    marker: core::marker::PhantomData<D>,
}

impl<D: ReferenceDomain> Clone for CanonicalRef<D> {
    fn clone(&self) -> Self {
        Self {
            value: self.value.clone(),
            marker: core::marker::PhantomData,
        }
    }
}

impl<D: ReferenceDomain> CanonicalRef<D> {
    pub fn new(value: impl Into<String>) -> Result<Self, ReferenceError> {
        let value = value.into();
        checks::validate_canonical::<D>(&value)?;
        Ok(Self {
            value,
            marker: core::marker::PhantomData,
        })
    }

    pub fn as_str(&self) -> &str {
        &self.value
    }

    pub const fn domain(&self) -> &'static str {
        D::NAME
    }

    pub fn into_string(self) -> String {
        self.value
    }
}

mod domains;
pub use domains::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum ReferenceRole {
    Principal,
    Node,
    Actor,
    Service,
    Session,
    AuthorityContext,
    Delegation,
    Revocation,
    Key,
    Policy,
    Resource,
    Evidence,
    Artifact,
    Operation,
    Receipt,
}

impl ReferenceRole {
    pub fn parse(value: &str) -> Result<Self, ReferenceError> {
        match value {
            "principal" => Ok(Self::Principal),
            "node" => Ok(Self::Node),
            "actor" => Ok(Self::Actor),
            "service" => Ok(Self::Service),
            "session" => Ok(Self::Session),
            "authority-context" => Ok(Self::AuthorityContext),
            "delegation" => Ok(Self::Delegation),
            "revocation" => Ok(Self::Revocation),
            "key" => Ok(Self::Key),
            "policy" => Ok(Self::Policy),
            "resource" => Ok(Self::Resource),
            "evidence" => Ok(Self::Evidence),
            "artifact" => Ok(Self::Artifact),
            "operation" => Ok(Self::Operation),
            "receipt" => Ok(Self::Receipt),
            _ => Err(ReferenceError::UnknownRole {
                role: value.to_string(),
            }),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AdmittedReference {
    Principal(PrincipalRef),
    Node(PageRef),
    Actor(ActorRef),
    Service(ServiceRef),
    Session(SessionRef),
    AuthorityContext(AuthorityContextRef),
    Delegation(DelegationRef),
    Revocation(RevocationRef),
    Key(KeyRef),
    Policy(PolicyRef),
    Resource(ResourceRef),
    Evidence(EvidenceRef),
    Artifact(ArtifactRef),
    Operation(OperationRef),
    Receipt(ReceiptRef),
}

pub fn admit_reference(role: ReferenceRole, value: &str) -> Result<AdmittedReference, ReferenceError> {
    let admitted = match role {
        ReferenceRole::Principal => AdmittedReference::Principal(PrincipalRef::new(value)?),
        ReferenceRole::Node => AdmittedReference::Node(PageRef::new(value)?),
        ReferenceRole::Actor => AdmittedReference::Actor(ActorRef::new(value)?),
        ReferenceRole::Service => AdmittedReference::Service(ServiceRef::new(value)?),
        ReferenceRole::Session => AdmittedReference::Session(SessionRef::new(value)?),
        ReferenceRole::AuthorityContext => AdmittedReference::AuthorityContext(AuthorityContextRef::new(value)?),
        ReferenceRole::Delegation => AdmittedReference::Delegation(DelegationRef::new(value)?),
        ReferenceRole::Revocation => AdmittedReference::Revocation(RevocationRef::new(value)?),
        ReferenceRole::Key => AdmittedReference::Key(KeyRef::new(value)?),
        ReferenceRole::Policy => AdmittedReference::Policy(PolicyRef::new(value)?),
        ReferenceRole::Resource => AdmittedReference::Resource(ResourceRef::new(value)?),
        ReferenceRole::Evidence => AdmittedReference::Evidence(EvidenceRef::new(value)?),
        ReferenceRole::Artifact => AdmittedReference::Artifact(ArtifactRef::new(value)?),
        ReferenceRole::Operation => AdmittedReference::Operation(OperationRef::new(value)?),
        ReferenceRole::Receipt => AdmittedReference::Receipt(ReceiptRef::new(value)?),
    };
    Ok(admitted)
}

mod checks;
mod sets;
#[cfg(test)]
mod tests;

pub use checks::*;
pub use sets::*;
