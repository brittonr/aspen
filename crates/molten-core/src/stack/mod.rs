#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;
mod checks;
#[cfg(test)]
mod tests;

pub use checks::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[octet::sealed_enum]
pub enum StackEvidenceRole {
    Basalt,
    Ucan,
    Trellis,
    Octet,
    Valence,
    Cairn,
    Mantle,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StackEvidenceMember<'a> {
    pub role: StackEvidenceRole,
    pub schema: &'a str,
    pub artifact_ref: &'a str,
    pub verification_role: &'a str,
    pub non_claims: &'a [&'a str],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StackEvidenceEnvelope<'a> {
    pub members: &'a [StackEvidenceMember<'a>],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StackEvidenceSummary {
    pub member_count: usize,
    pub required_roles_present: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StackEvidenceIssue {
    MissingRole(StackEvidenceRole),
    DuplicateRole(StackEvidenceRole),
    MalformedArtifactRef(StackEvidenceRole),
    UnsupportedSchema(StackEvidenceRole),
    MissingVerificationRole(StackEvidenceRole),
    MissingEvidenceOnlyNonClaim(StackEvidenceRole),
    OverbroadClaim(StackEvidenceRole),
}

// r[impl molten.evidence.valence_stack_adapter.contract]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ValenceStackAdapterRow<'a> {
    pub molten_role: StackEvidenceRole,
    pub molten_schema: &'a str,
    pub valence_role: &'a str,
    pub valence_schema: &'a str,
    pub verification_role: &'a str,
    pub required_non_claim: &'a str,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValenceStackAdapterReport {
    pub member_count: usize,
    pub mapped_rows: Vec<ValenceStackAdapterReportRow>,
    pub supported_claim: &'static str,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValenceStackAdapterReportRow {
    pub molten_role: StackEvidenceRole,
    pub molten_schema: String,
    pub valence_role: String,
    pub valence_schema: String,
    pub artifact_ref: String,
    pub verification_role: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ValenceStackAdapterIssue {
    StackEvidence(StackEvidenceIssue),
    MissingValenceRow(StackEvidenceRole),
    DuplicateValenceRow(StackEvidenceRole),
    MoltenSchemaMismatch(StackEvidenceRole),
    ValenceRoleMismatch(StackEvidenceRole),
    ValenceSchemaMismatch(StackEvidenceRole),
    VerificationRoleMismatch(StackEvidenceRole),
    MissingValenceNonClaim(StackEvidenceRole),
    ValenceAuthorityOverclaim(StackEvidenceRole),
}

const REQUIRED_ROLES: [StackEvidenceRole; REQUIRED_ROLE_COUNT] = [
    StackEvidenceRole::Basalt,
    StackEvidenceRole::Ucan,
    StackEvidenceRole::Trellis,
    StackEvidenceRole::Octet,
    StackEvidenceRole::Valence,
    StackEvidenceRole::Cairn,
    StackEvidenceRole::Mantle,
];
const REQUIRED_ROLE_COUNT: usize = 7;
const STACK_SCHEMA_PREFIX: &str = "molten.stack-evidence.";
const STACK_SCHEMA_SUFFIX: &str = ".v1";
const STACK_MEMBER_SCHEMA: &str = "molten.stack-evidence.member.v1";
const EVIDENCE_ONLY_NON_CLAIM: &str = "evidence-only";
const OVERBROAD_AUTHORITY_CLAIM: &str = "grants authority";
// r[impl molten.evidence.valence_stack_adapter.docs]
const VALENCE_ADAPTER_SUPPORTED_CLAIM: &str =
    "role/schema/ref compatibility and evidence-only non-claim conformance only";
const VALENCE_ADAPTER_NON_CLAIM: &str = "evidence-only: Molten/Valence stack adapter proves role/schema/ref compatibility only; does not grant runtime authority, release authority, transport trust, storage trust, UCAN authority, or permission to bypass subsystem gates";

const VALENCE_ROLE_BASALT: &str = "valence.stack.role.basalt-policy";
const VALENCE_ROLE_UCAN: &str = "valence.stack.role.ucan-capability";
const VALENCE_ROLE_TRELLIS: &str = "valence.stack.role.trellis-proof";
const VALENCE_ROLE_OCTET: &str = "valence.stack.role.octet-source-gate";
const VALENCE_ROLE_VALENCE: &str = "valence.stack.role.valence-identity";
const VALENCE_ROLE_CAIRN: &str = "valence.stack.role.cairn-lifecycle";
const VALENCE_ROLE_MANTLE: &str = "valence.stack.role.mantle-release";

const VALENCE_SCHEMA_BASALT: &str = "valence.stack-provenance.basalt-policy.v1";
const VALENCE_SCHEMA_UCAN: &str = "valence.stack-provenance.ucan-capability.v1";
const VALENCE_SCHEMA_TRELLIS: &str = "valence.stack-provenance.trellis-proof.v1";
const VALENCE_SCHEMA_OCTET: &str = "valence.stack-provenance.octet-source-gate.v1";
const VALENCE_SCHEMA_VALENCE: &str = "valence.stack-provenance.valence-identity.v1";
const VALENCE_SCHEMA_CAIRN: &str = "valence.stack-provenance.cairn-lifecycle.v1";
const VALENCE_SCHEMA_MANTLE: &str = "valence.stack-provenance.mantle-release.v1";

const VERIFICATION_ROLE_BASALT: &str = "policy-preflight-evidence";
const VERIFICATION_ROLE_UCAN: &str = "capability-admission-evidence";
const VERIFICATION_ROLE_TRELLIS: &str = "proof-reference-evidence";
const VERIFICATION_ROLE_OCTET: &str = "source-gate-evidence";
const VERIFICATION_ROLE_VALENCE: &str = "identity-linkage-evidence";
const VERIFICATION_ROLE_CAIRN: &str = "lifecycle-gate-evidence";
const VERIFICATION_ROLE_MANTLE: &str = "release-bundle-evidence";

const DEFAULT_VALENCE_STACK_ADAPTER_ROWS: [ValenceStackAdapterRow<'static>; REQUIRED_ROLE_COUNT] = [
    ValenceStackAdapterRow {
        molten_role: StackEvidenceRole::Basalt,
        molten_schema: STACK_MEMBER_SCHEMA,
        valence_role: VALENCE_ROLE_BASALT,
        valence_schema: VALENCE_SCHEMA_BASALT,
        verification_role: VERIFICATION_ROLE_BASALT,
        required_non_claim: VALENCE_ADAPTER_NON_CLAIM,
    },
    ValenceStackAdapterRow {
        molten_role: StackEvidenceRole::Ucan,
        molten_schema: STACK_MEMBER_SCHEMA,
        valence_role: VALENCE_ROLE_UCAN,
        valence_schema: VALENCE_SCHEMA_UCAN,
        verification_role: VERIFICATION_ROLE_UCAN,
        required_non_claim: VALENCE_ADAPTER_NON_CLAIM,
    },
    ValenceStackAdapterRow {
        molten_role: StackEvidenceRole::Trellis,
        molten_schema: STACK_MEMBER_SCHEMA,
        valence_role: VALENCE_ROLE_TRELLIS,
        valence_schema: VALENCE_SCHEMA_TRELLIS,
        verification_role: VERIFICATION_ROLE_TRELLIS,
        required_non_claim: VALENCE_ADAPTER_NON_CLAIM,
    },
    ValenceStackAdapterRow {
        molten_role: StackEvidenceRole::Octet,
        molten_schema: STACK_MEMBER_SCHEMA,
        valence_role: VALENCE_ROLE_OCTET,
        valence_schema: VALENCE_SCHEMA_OCTET,
        verification_role: VERIFICATION_ROLE_OCTET,
        required_non_claim: VALENCE_ADAPTER_NON_CLAIM,
    },
    ValenceStackAdapterRow {
        molten_role: StackEvidenceRole::Valence,
        molten_schema: STACK_MEMBER_SCHEMA,
        valence_role: VALENCE_ROLE_VALENCE,
        valence_schema: VALENCE_SCHEMA_VALENCE,
        verification_role: VERIFICATION_ROLE_VALENCE,
        required_non_claim: VALENCE_ADAPTER_NON_CLAIM,
    },
    ValenceStackAdapterRow {
        molten_role: StackEvidenceRole::Cairn,
        molten_schema: STACK_MEMBER_SCHEMA,
        valence_role: VALENCE_ROLE_CAIRN,
        valence_schema: VALENCE_SCHEMA_CAIRN,
        verification_role: VERIFICATION_ROLE_CAIRN,
        required_non_claim: VALENCE_ADAPTER_NON_CLAIM,
    },
    ValenceStackAdapterRow {
        molten_role: StackEvidenceRole::Mantle,
        molten_schema: STACK_MEMBER_SCHEMA,
        valence_role: VALENCE_ROLE_MANTLE,
        valence_schema: VALENCE_SCHEMA_MANTLE,
        verification_role: VERIFICATION_ROLE_MANTLE,
        required_non_claim: VALENCE_ADAPTER_NON_CLAIM,
    },
];

const fn expected_adapter_row(role: StackEvidenceRole) -> &'static ValenceStackAdapterRow<'static> {
    match role {
        StackEvidenceRole::Basalt => &DEFAULT_VALENCE_STACK_ADAPTER_ROWS[0],
        StackEvidenceRole::Ucan => &DEFAULT_VALENCE_STACK_ADAPTER_ROWS[1],
        StackEvidenceRole::Trellis => &DEFAULT_VALENCE_STACK_ADAPTER_ROWS[2],
        StackEvidenceRole::Octet => &DEFAULT_VALENCE_STACK_ADAPTER_ROWS[3],
        StackEvidenceRole::Valence => &DEFAULT_VALENCE_STACK_ADAPTER_ROWS[4],
        StackEvidenceRole::Cairn => &DEFAULT_VALENCE_STACK_ADAPTER_ROWS[5],
        StackEvidenceRole::Mantle => &DEFAULT_VALENCE_STACK_ADAPTER_ROWS[6],
    }
}

fn expected_valence_role(role: StackEvidenceRole) -> &'static str {
    expected_adapter_row(role).valence_role
}

fn expected_valence_schema(role: StackEvidenceRole) -> &'static str {
    expected_adapter_row(role).valence_schema
}

fn expected_verification_role(role: StackEvidenceRole) -> &'static str {
    expected_adapter_row(role).verification_role
}

fn valid_blake3_ref(value: &str) -> bool {
    crate::shared::is_canonical_blake3_ref(value)
}

fn supported_stack_schema(schema: &str) -> bool {
    schema.starts_with(STACK_SCHEMA_PREFIX) && schema.ends_with(STACK_SCHEMA_SUFFIX)
}
