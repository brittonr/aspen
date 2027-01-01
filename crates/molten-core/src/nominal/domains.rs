use super::*;

macro_rules! domains {
    ($(($marker:ident, $alias:ident, $name:literal, $family:ident)),+ $(,)?) => {
        $(
            #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
            pub enum $marker {}
            impl ReferenceDomain for $marker {
                const NAME: &'static str = $name;
            }
            pub type $alias = $family<$marker>;
        )+
    };
}

mod entity_domains {
    use super::*;
    domains!(
        (PrincipalDomain, PrincipalRef, "principal", EntityRef),
        (NodeDomain, PageRef, "node", EntityRef),
        (ActorDomain, ActorRef, "actor", EntityRef),
        (ServiceDomain, ServiceRef, "service", EntityRef),
        (SessionDomain, SessionRef, "session", EntityRef),
    );
}

mod authority_domains {
    use super::*;
    domains!(
        (AuthorityContextDomain, AuthorityContextRef, "authority-context", EntityRef),
        (DelegationDomain, DelegationRef, "delegation", CanonicalRef),
        (RevocationDomain, RevocationRef, "revocation", CanonicalRef),
        (KeyDomain, KeyRef, "key", CanonicalRef),
        (PolicyDomain, PolicyRef, "policy", CanonicalRef),
    );
}

mod evidence_domains {
    use super::*;
    domains!(
        (ResourceDomain, ResourceRef, "resource", CanonicalRef),
        (EvidenceDomain, EvidenceRef, "evidence", CanonicalRef),
        (ArtifactDomain, ArtifactRef, "artifact", CanonicalRef),
        (OperationDomain, OperationRef, "operation", EntityRef),
        (ReceiptDomain, ReceiptRef, "receipt", CanonicalRef),
    );
}

pub use authority_domains::*;
pub use entity_domains::*;
pub use evidence_domains::*;
