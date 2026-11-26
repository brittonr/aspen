//! Nominal wire admission keeps every reference in its own domain.

use crate::delegation::nominal::*;

const HASH: &str = "blake3:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";

fn authority_wire() -> AuthorityWireDto {
    AuthorityWireDto {
        holder: "principal-a".to_string(),
        session: "session-a".to_string(),
        context: "context-a".to_string(),
        delegation: HASH.to_string(),
        revocation: HASH.to_string(),
        key: HASH.to_string(),
        policy: HASH.to_string(),
        resource: HASH.to_string(),
        evidence: HASH.to_string(),
    }
}

// r[verify molten.authority.nominal_references.octet.validation]
// r[verify molten.authority.nominal_references.wire_boundary.valid]
#[test]
fn authority_wire_roundtrip_preserves_exact_fields() {
    let wire = authority_wire();
    let core = admit_authority_wire(&wire).expect("admitted authority wire");
    assert_eq!(project_authority_wire(&core), wire);
}

// r[verify molten.authority.nominal_references.wire_boundary.valid]
#[test]
fn execution_wire_roundtrip_preserves_node_session_operation_and_resource() {
    let wire = ExecutionWireDto {
        node: "node-a".to_string(),
        actor: "actor-a".to_string(),
        service: "service-a".to_string(),
        session: "session-a".to_string(),
        operation: "operation-a".to_string(),
        resource: HASH.to_string(),
    };
    let core = admit_execution_wire(&wire).expect("admitted execution wire");
    assert_eq!(project_execution_wire(&core), wire);
}

// r[verify molten.authority.nominal_references.artifact_core.distinct]
#[test]
fn artifact_wire_roundtrip_preserves_equal_digest_bytes_under_distinct_roles() {
    let wire = ArtifactWireDto {
        artifact: HASH.to_string(),
        evidence: HASH.to_string(),
        operation: "operation-a".to_string(),
        receipt: HASH.to_string(),
    };
    let core = admit_artifact_wire(&wire).expect("admitted artifact wire");
    assert_eq!(core.artifact.domain(), "artifact");
    assert_eq!(core.evidence.domain(), "evidence");
    assert_eq!(project_artifact_wire(&core), wire);
}

// r[verify molten.authority.nominal_references.wire_boundary.invalid]
#[test]
fn cross_domain_wire_field_fails_before_core_use() {
    let mut wire = authority_wire();
    wire.evidence = "policy-a".to_string();
    assert!(matches!(
        admit_authority_wire(&wire),
        Err(ReferenceError::UnsupportedAlgorithm { domain: "evidence" })
    ));
}

// r[verify molten.authority.nominal_references.evidence_core.replay]
#[test]
fn historical_receipts_remain_evidence_only() {
    let wire = HistoricalWireDto {
        artifact: HASH.to_string(),
        evidence: HASH.to_string(),
        receipt: HASH.to_string(),
        current_authority: false,
    };
    let core = admit_historical_wire(&wire).expect("historical refs");
    assert!(historical_replay_is_evidence_only(&core));
}
