use super::*;

pub(super) const IROH_ADOPTION_FIXTURE_SCHEMA: &str = "molten.testing.iroh-experiment-adoption-fixture.v1";
pub(super) const IROH_ADOPTION_REF_LABEL: &str = "iroh-adoption-fixture";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IrohExperimentAdoptionFixture {
    pub decision: String,
    pub locator_ref: String,
    pub traversal_receipt_ref: String,
    pub digest_receipt_ref: String,
    pub locator_denial_ref: String,
    pub diagnostics: Vec<String>,
    pub receipt_value: IoValue,
}

pub fn iroh_experiment_adoption_fixture() -> Result<IrohExperimentAdoptionFixture> {
    let subject_ref = adoption_fixture_ref("subject");
    let evidence_ref = adoption_fixture_ref("evidence");
    let peer = molten_core::federation::PeerHint {
        peer_ref: adoption_fixture_ref("peer"),
        signer_ref: adoption_fixture_ref("signer"),
        source: molten_core::federation::LocatorSource::Endpoint,
        observed_at: 1,
        expires_at: 10,
        available: true,
    };
    let locator = crate::federation_hints::observe_locator(crate::federation_hints::LocatorInput {
        peer: &peer,
        subject_ref: &subject_ref,
        now: 2,
        evidence_refs: std::slice::from_ref(&evidence_ref),
    })?;
    let locator_denial = crate::federation_hints::reject_locator_import(&locator)?;
    let traversal = adoption_traversal(AdoptionTraversalInput {
        subject_ref: &subject_ref,
        evidence_ref: &evidence_ref,
    })?;
    let digest = adoption_digest(std::slice::from_ref(&evidence_ref))?;
    let traversal_receipt_ref = molten_preserves_shell::canonical_hash(&traversal.receipt_value)?;
    let digest_receipt_ref = molten_preserves_shell::canonical_hash(&digest.receipt_value)?;
    let locator_denial_ref = molten_preserves_shell::canonical_hash(&locator_denial.value)?;
    let mut diagnostics = Vec::new();
    if locator.decision != "hint-only" {
        diagnostics.push("locator fixture did not remain hint-only".to_string());
    }
    if locator_denial.decision != DENY_DECISION {
        diagnostics.push("locator-only denial fixture did not deny".to_string());
    }
    if traversal.decision != PASS_DECISION {
        diagnostics.push("deterministic traversal fixture did not pass".to_string());
    }
    if digest.decision != PASS_DECISION {
        diagnostics.push("external digest fixture did not pass".to_string());
    }
    let decision = if diagnostics.is_empty() {
        PASS_DECISION
    } else {
        DENY_DECISION
    };
    let receipt_value = iroh_adoption_receipt_value(IrohAdoptionReceiptInput {
        decision,
        locator_ref: &locator.evidence_ref,
        locator_denial_ref: &locator_denial_ref,
        traversal_receipt_ref: &traversal_receipt_ref,
        digest_receipt_ref: &digest_receipt_ref,
        diagnostics: &diagnostics,
    });
    debug_assert!(!traversal_receipt_ref.is_empty());
    debug_assert!(!digest_receipt_ref.is_empty());
    Ok(IrohExperimentAdoptionFixture {
        decision: decision.to_string(),
        locator_ref: locator.evidence_ref,
        traversal_receipt_ref,
        digest_receipt_ref,
        locator_denial_ref,
        diagnostics,
        receipt_value,
    })
}

struct IrohAdoptionReceiptInput<'a> {
    decision: &'a str,
    locator_ref: &'a str,
    locator_denial_ref: &'a str,
    traversal_receipt_ref: &'a str,
    digest_receipt_ref: &'a str,
    diagnostics: &'a [String],
}

fn iroh_adoption_receipt_value(input: IrohAdoptionReceiptInput<'_>) -> IoValue {
    record("iroh-experiment-adoption-fixture-v1", vec![
        string(IROH_ADOPTION_FIXTURE_SCHEMA),
        record("decision", vec![string(input.decision)]),
        record("locator", vec![string(input.locator_ref)]),
        record("locator-denial", vec![string(input.locator_denial_ref)]),
        record("traversal", vec![string(input.traversal_receipt_ref)]),
        record("digest", vec![string(input.digest_receipt_ref)]),
        record("diagnostics", vec![molten_preserves_shell::sequence(
            input.diagnostics.iter().map(string).collect(),
        )]),
        record("checks", vec![molten_preserves_shell::sequence(vec![
            record("check", vec![string("locator-hint-only-denial-covered"), string("pass")]),
            record("check", vec![string("deterministic-traversal-covered"), string("pass")]),
            record("check", vec![string("remote-bytes-verified-before-admission"), string("pass")]),
        ])]),
    ])
}

pub(super) struct AdoptionTraversalInput<'a> {
    pub(super) subject_ref: &'a str,
    pub(super) evidence_ref: &'a str,
}

/// A one-root, metadata-only deterministic traversal of the adoption subject.
pub(super) fn adoption_traversal(input: AdoptionTraversalInput<'_>) -> Result<crate::remote_traversal::TraversalPlan> {
    let descriptor = crate::remote_traversal::TraversalDescriptor {
        traversal_kind: "artifact-closure".to_string(),
        root_refs: vec![input.subject_ref.to_string()],
        visited_refs: Vec::new(),
        order: "lexicographic".to_string(),
        filters: Vec::new(),
        inline_policy: "metadata-only".to_string(),
        resource_bound: 1,
        replay_bound: 1,
        policy_refs: vec![adoption_fixture_ref("policy")],
        evidence_refs: vec![input.evidence_ref.to_string()],
    };
    crate::remote_traversal::plan_traversal(&descriptor, &crate::remote_traversal::LocalInventorySummary {
        verified_refs: Vec::new(),
        chunk_refs: Vec::new(),
    })
}

/// The external CID digest mapping for the adoption bytes, verified against their content ref.
pub(super) fn adoption_digest(
    evidence_refs: &[String],
) -> Result<crate::remote_traversal::ExternalDigestMappingReceipt> {
    let bytes = b"iroh adoption bytes";
    let content_ref = molten_preserves_shell::content_ref_from_bytes(bytes);
    crate::remote_traversal::validate_external_digest_mapping(&crate::remote_traversal::ExternalDigestMappingInput {
        algorithm: "cid-sha2-256",
        external_digest: &crate::remote_traversal::external_digest_for("cid-sha2-256", bytes),
        bytes,
        expected_content_ref: &content_ref,
        evidence_refs,
    })
}

pub(super) fn adoption_fixture_ref(label: &str) -> String {
    molten_preserves_shell::content_ref_from_bytes(format!("{IROH_ADOPTION_REF_LABEL}:{label}").as_bytes())
}
