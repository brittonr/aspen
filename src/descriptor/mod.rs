pub use molten_descriptor::*;

pub fn search_registry_by_fingerprint(
    registry_root: &std::path::Path,
    fingerprint: &str,
) -> crate::failures::Result<Vec<molten_descriptor::Identity>> {
    molten_descriptor::search_registry_by_fingerprint_with_chunk_store(
        registry_root,
        fingerprint,
        &crate::objects::BlocksArtifactChunkStore,
    )
}

#[cfg(test)]
mod tests {
    #[test]
    fn search_registry_by_fingerprint_reads_installed_schema_identities() {
        let root = tempfile::tempdir().expect("temp dir");
        let shape = crate::codec::parse_text(r#"<shape "string">"#).expect("shape");
        let test_ref = |label: &str| {
            crate::codec::canonical_hash(&crate::codec::record("descriptor-root-test-ref", vec![crate::codec::string(
                label,
            )]))
            .expect("test ref")
        };
        let schema_artifact = crate::objects::install_artifact(root.path(), &crate::objects::ArtifactInstallInput {
            kind: "schema".to_string(),
            payload: crate::codec::record("schema-source", vec![crate::codec::string("root-search")]),
            schema_refs: Vec::new(),
            dependency_refs: Vec::new(),
            effect_manifest_ref: None,
            policy_refs: vec![test_ref("policy")],
            evidence_refs: vec![test_ref("evidence")],
            installer_ref: test_ref("installer"),
            capability_refs: vec![test_ref("capability")],
        })
        .expect("install schema");
        let value = super::identity_value(&super::IdentityInput {
            mode: super::MODE_STRUCTURAL.to_string(),
            schema_ref: schema_artifact.artifact_ref,
            shape,
            brand_ref: None,
            metadata_refs: vec![test_ref("metadata")],
            policy_refs: vec![test_ref("policy")],
            evidence_refs: vec![test_ref("evidence")],
        })
        .expect("identity value");
        let identity = super::parse_identity(&value).expect("parse identity");
        let installed = crate::objects::install_artifact(root.path(), &crate::objects::ArtifactInstallInput {
            kind: "schema-identity".to_string(),
            payload: identity.value.clone(),
            schema_refs: vec![identity.schema_ref.clone()],
            dependency_refs: vec![identity.schema_ref.clone()],
            effect_manifest_ref: None,
            policy_refs: identity.policy_refs.clone(),
            evidence_refs: identity.evidence_refs.clone(),
            installer_ref: test_ref("installer"),
            capability_refs: vec![test_ref("capability")],
        })
        .expect("install identity");
        assert_eq!(installed.decision, "pass");
        let matches =
            super::search_registry_by_fingerprint(root.path(), &identity.structural_fingerprint).expect("search");
        assert_eq!(matches.len(), 1);
        assert_eq!(matches[0].identity_ref, identity.identity_ref);
    }
}
