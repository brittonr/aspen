//! Claim subject selectors, authority claims, claim admission, downstream use, and peer
//! diagnostics. A claim is evidence only: it never grants authority until an exact subsystem gate
//! consumes a matching admitted claim.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
mod breadth;
mod decisions;
mod findings;
mod records;
mod types;

pub use breadth::CheckOutcome;
pub use breadth::is_broad_selector;
pub use breadth::selector_checks;
pub use breadth::status;
pub use decisions::admission_names_kind;
pub use decisions::admit;
pub use decisions::decide_use;
pub use decisions::grant_request;
pub use decisions::peer_diagnostic;
pub use decisions::readback_summary;
pub use records::subject_selector_value;
pub use records::value;
pub use types::Admission;
pub use types::AdmissionInput;
pub use types::PeerDiagnostic;
pub use types::PeerDiagnosticInput;
pub use types::RequestInput;
pub use types::Statement;
pub use types::SubjectSelector;
pub use types::UseDecision;
pub use types::UseInput;

pub const CLAIM_SELECTOR_SCHEMA: &str = "molten.claim-authority.subject-selector.v1";
pub const AUTHORITY_CLAIM_SCHEMA: &str = "molten.claim-authority.claim.v1";
pub const CLAIM_ADMISSION_SCHEMA: &str = "molten.claim-authority.admission.v1";
pub const CLAIM_USE_SCHEMA: &str = "molten.claim-authority.use-decision.v1";
pub const CLAIM_ATTEST_ABILITY: &str = "claim:attest";
pub const CLAIM_TOKEN_KIND: &str = "external-claim-authority";
pub const DECISION_PASS: &str = "pass";
pub const DECISION_DENY: &str = "deny";
pub const SELECTOR_EXACT_REF: &str = "exact-ref";
pub const SELECTOR_REF_PREFIX: &str = "ref-prefix";
pub const SELECTOR_ARTIFACT_CLASS: &str = "artifact-class";
pub const SELECTOR_NAMESPACE: &str = "namespace";
pub const SELECTOR_SCHEMA_ID: &str = "schema-id";
pub const SELECTOR_RELEASE_CHANNEL: &str = "release-channel";
pub const SELECTOR_CLUSTER_ID: &str = "cluster-id";
pub const SELECTOR_POLICY_DEFINED: &str = "policy-defined";
/// Selector kinds that name more than one exact subject.
pub const BROAD_SELECTOR_KINDS: &[&str] = &[
    SELECTOR_REF_PREFIX,
    SELECTOR_NAMESPACE,
    SELECTOR_ARTIFACT_CLASS,
    SELECTOR_SCHEMA_ID,
    SELECTOR_RELEASE_CHANNEL,
    SELECTOR_CLUSTER_ID,
    SELECTOR_POLICY_DEFINED,
];
pub const EVIDENCE_ONLY_CAVEAT: &str = "claim authority evidence is evidence-only until the exact subsystem gate consumes a matching admitted claim and still does not grant unrelated authority, provenance, source-gate, retention, execution, release, deployment, transport, or policy trust";
pub const MAX_REFS: usize = 128;
pub const MAX_DIAGNOSTICS: usize = 512;
pub const MAX_CAVEATS: usize = 128;
