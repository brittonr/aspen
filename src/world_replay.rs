pub use molten_world_replay::*;

struct TestbedSealedReproBundleParser;

impl molten_world_replay::SealedReproBundleParser for TestbedSealedReproBundleParser {
    fn parse_repro_bundle(
        &self,
        bundle_value: &preserves::IOValue,
    ) -> crate::failures::Result<molten_world_replay::ParsedSealedReproBundle> {
        let bundle = crate::testbed::parse_repro_bundle(bundle_value)?;
        Ok(molten_world_replay::ParsedSealedReproBundle {
            kind: match bundle.kind {
                crate::testbed::ReproBundleKind::Report => molten_world_replay::SealedReproBundleKind::Report,
                crate::testbed::ReproBundleKind::Failure => molten_world_replay::SealedReproBundleKind::Failure,
            },
            bundle_ref: bundle.bundle_ref,
            loss_classification: bundle.loss_classification,
            private_bundle_profile_ref: bundle.private_bundle_profile_ref,
        })
    }
}

// r[impl molten.world_replay.capsule]
pub fn world_replay_sealed_reproduction_member(
    bundle_value: &preserves::IOValue,
) -> crate::failures::Result<(
    molten_core::world_replay::WorldReplayCapsuleMember,
    molten_world_replay::WorldReplayMemberPayload,
)> {
    molten_world_replay::world_replay_sealed_reproduction_member_with(bundle_value, &TestbedSealedReproBundleParser)
}

#[cfg(test)]
mod tests {
    use molten_core::world_replay::WorldReplayMemberCodec;

    const CHUNK_BYTES: u64 = 4;

    #[test]
    fn adapters_reuse_sealed_reproduction_and_content_manifest_boundaries() {
        // r[verify molten.world_replay.capsule]
        let suite = crate::codec::parse_text(
            r#"<harness-suite-v1 "molten.harness.suite.v1" "world-replay" 1
              <budget-v1 "molten.harness.budget.v1" <limits 8 2 32 65536>>
              <actor-registry-v1 "molten.harness.actor-registry.v1" [<actor "a" "native">]>
              <capabilities-v1 "molten.harness.capabilities.v1" [<grant "a" "assert" #f "ready">]>
              [<assert "a" "ready">]>"#,
        )
        .expect("suite");
        let run = crate::testbed::run_suite_value(&suite).expect("run suite");
        let bundle = crate::testbed::sealed_repro_bundle_value_with_command(&run.report_value, &["molten".to_string()])
            .expect("sealed bundle");
        let (bundle_member, bundle_payload) =
            super::world_replay_sealed_reproduction_member(&bundle).expect("world replay bundle member");
        assert_eq!(bundle_member.object_ref, bundle_payload.object_ref);
        assert_eq!(bundle_member.codec, WorldReplayMemberCodec::SealedReproductionBundleV1);

        let root = tempfile::tempdir().expect("temp dir");
        let put = crate::blocks::put_bytes(root.path(), "world-replay", b"abcdefgh", CHUNK_BYTES).expect("put");
        let manifest =
            crate::blocks::parse_manifest_value(&put.manifest_value, Some(&put.manifest_ref)).expect("manifest");
        let descriptor = crate::content_store_adapter::manifest_descriptor(&manifest);
        let manifest_bytes = crate::codec::canonical_bytes(&put.manifest_value).expect("manifest bytes");
        let (manifest_member, manifest_payload) =
            super::world_replay_content_manifest_member(&descriptor, &manifest_bytes).expect("manifest member");
        assert_eq!(manifest_member.object_ref, manifest_payload.object_ref);
        assert_eq!(manifest_member.codec, WorldReplayMemberCodec::ContentManifestV1);
    }
}
