#![cfg_attr(molten_nightly, feature(register_tool))]
#![cfg_attr(molten_nightly, register_tool(tigerstyle))]

#[cfg(test)]
extern crate alloc;

mod bounded;

pub mod addressable_actor;

pub use molten_actions as actions;
pub use molten_runtime_support::ast_grep_runtime_authority_core;
#[path = "chunk/store.rs"]
pub mod blocks;
pub use molten_capabilities_shell as capabilities_core;
pub use molten_runtime_support::burnin;
pub mod capability_qualification;
pub mod cells {
    pub use molten_cells::*;

    struct BlocksCellChunkStore;

    impl molten_cells::CellChunkStore for BlocksCellChunkStore {
        fn put_bytes(
            &self,
            chunk_root: &std::path::Path,
            object_kind: &str,
            bytes: &[u8],
            chunk_size: u64,
        ) -> crate::failures::Result<molten_cells::CellChunkPut> {
            let put = crate::blocks::put_bytes(chunk_root, object_kind, bytes, chunk_size)?;
            Ok(molten_cells::CellChunkPut {
                manifest_ref: put.manifest_ref,
                receipt_value: put.receipt_value,
            })
        }

        fn read_object(
            &self,
            chunk_root: &std::path::Path,
            manifest_ref: &str,
        ) -> crate::failures::Result<molten_cells::CellChunkRead> {
            let read = crate::blocks::read_object(chunk_root, manifest_ref)?;
            Ok(molten_cells::CellChunkRead { bytes: read.bytes })
        }
    }

    pub fn put_value(
        root: &std::path::Path,
        input: &molten_cells::PutInput,
    ) -> crate::failures::Result<molten_cells::Put> {
        molten_cells::put_value_with_chunk_store(root, input, &BlocksCellChunkStore)
    }

    pub fn get_value(
        root: &std::path::Path,
        namespace: &str,
        key: &str,
        expected_schema_ref: Option<&str>,
        admission: &molten_cells::Admission,
    ) -> crate::failures::Result<molten_cells::Get> {
        molten_cells::get_value_with_chunk_store(
            root,
            namespace,
            key,
            expected_schema_ref,
            admission,
            &BlocksCellChunkStore,
        )
    }

    pub fn get_value_with_schema_compatibility(
        input: molten_cells::SchemaCompatibilityGetInput<'_>,
    ) -> crate::failures::Result<molten_cells::Get> {
        molten_cells::get_value_with_schema_compatibility_and_chunk_store(input, &BlocksCellChunkStore)
    }

    pub fn get_value_with_migration(
        input: molten_cells::MigrationGetInput<'_>,
    ) -> crate::failures::Result<molten_cells::Get> {
        molten_cells::get_value_with_migration_and_chunk_store(input, &BlocksCellChunkStore)
    }

    pub fn migrate_value(
        root: &std::path::Path,
        namespace: &str,
        key: &str,
        migration_recipe_value: &preserves::IOValue,
        admission: &molten_cells::Admission,
    ) -> crate::failures::Result<molten_cells::Migrate> {
        molten_cells::migrate_value_with_chunk_store(
            root,
            namespace,
            key,
            migration_recipe_value,
            admission,
            &BlocksCellChunkStore,
        )
    }

    pub fn verify_ref(
        root: &std::path::Path,
        storage_ref: &str,
        expected_schema_ref: Option<&str>,
    ) -> crate::failures::Result<molten_cells::Verify> {
        molten_cells::verify_ref_with_chunk_store(root, storage_ref, expected_schema_ref, &BlocksCellChunkStore)
    }

    #[cfg(test)]
    mod tests {
        #[test]
        fn large_values_use_blocks_chunk_store_and_detect_chunk_tampering() {
            let root = tempfile::tempdir().expect("temp dir");
            let test_ref = |label: &str| {
                crate::codec::canonical_hash(&crate::codec::record("cells-root-test-ref", vec![crate::codec::string(
                    label,
                )]))
                .expect("test ref")
            };
            let large = "x".repeat(super::INLINE_VALUE_LIMIT + 128);
            let value = preserves::IOValue::new(large.clone());
            let put = super::put_value(root.path(), &super::PutInput {
                namespace: "large".to_string(),
                key: "payload".to_string(),
                schema_ref: None,
                value,
                producer_ref: test_ref("producer"),
                policy_refs: vec![test_ref("policy")],
                evidence_refs: vec![test_ref("evidence")],
                admission: super::Admission::local_fixture("large-root"),
            })
            .expect("put large");
            let parsed = super::parse_entry_ref_value(&put.typed_ref_value).expect("parse typed ref");
            let super::Payload::ContentRef { manifest_ref, .. } = &parsed.payload else {
                panic!("large typed storage value must use chunk manifest ref");
            };
            let chunks_dir = root.path().join("chunks");
            let manifest =
                crate::blocks::read_manifest(&chunks_dir, manifest_ref).expect("read typed storage chunk manifest");
            assert_eq!(manifest.object_kind, "typed-storage-value");
            let get = super::get_value(
                root.path(),
                "large",
                "payload",
                Some(&put.schema_ref),
                &super::Admission::local_fixture("large-root"),
            )
            .expect("get large");
            assert_eq!(get.value.as_string().expect("string").as_ref(), large);

            let chunk_hex = crate::codec::content_ref_hex(&manifest.chunks[0].chunk_ref).expect("chunk hex");
            std::fs::write(chunks_dir.join("chunks").join(format!("blake3_{chunk_hex}.bin")), b"tampered")
                .expect("tamper typed storage chunk");
            let error = super::get_value(
                root.path(),
                "large",
                "payload",
                Some(&put.schema_ref),
                &super::Admission::local_fixture("large-root"),
            )
            .expect_err("tampered chunk denies before typed storage load");
            let message = error.to_string();
            let is_integrity_boundary_mentioned = message.contains("chunk") || message.contains("hash");
            assert!(is_integrity_boundary_mentioned, "{message}");
        }
    }
}
pub use molten_evidence_cluster_shell::cluster;
pub mod cluster_harness;
pub use molten_preserves_shell as codec;
#[path = "collaborationscope/mod.rs"]
pub mod collaboration_scope;
pub use molten_compute_capacity as compute_capacity;
pub use molten_profile_config_core::config_portability_core;
pub mod content_replication;
pub mod content_store_adapter;
pub use molten_profile_config_core::context_profile_core;
#[path = "protocol/session.rs"]
pub mod conversation;
pub use molten_coordination_delivery as coordination_delivery;

impl molten_coordination_delivery::AdmittedManifestRef for crate::system_extension::AdmittedManifest {
    fn manifest(&self) -> &molten_core::system_extension::AdmittedSystemExtensionManifest {
        Self::manifest(self)
    }

    fn manifest_ref(&self) -> &str {
        Self::manifest_ref(self)
    }

    fn required_port_binding_refs(&self) -> std::collections::BTreeSet<&str> {
        self.required_port_bindings().iter().map(|binding| binding.binding_ref.as_str()).collect()
    }
}
#[path = "node/identity.rs"]
pub mod credential;
#[path = "retention/mod.rs"]
pub mod custody;
#[path = "node/daemon.rs"]
pub mod daemon_core;
pub use molten_authority_shell as delegation;
pub use molten_dag_sync as dag_sync;
pub use molten_dedupe as dedupe;
pub mod descriptor {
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
                crate::codec::canonical_hash(&crate::codec::record("descriptor-root-test-ref", vec![
                    crate::codec::string(label),
                ]))
                .expect("test ref")
            };
            let schema_artifact =
                crate::objects::install_artifact(root.path(), &crate::objects::ArtifactInstallInput {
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
}
pub use molten_distributed_multinode_core::distributed_core;
pub use molten_evidence_cluster_shell::drift_core;
pub mod edgeway;
pub use molten_profile_config_core::effective_config_core;
pub mod engine {
    pub use molten_engine_shell::*;

    pub fn run_vat_replay_fixture() -> crate::failures::Result<VatReplayFixture> {
        let generic_pass = crate::playback::verify_fixture_value(crate::playback::ReplayFixtureVariant::Baseline)?;
        let generic_deny =
            crate::playback::verify_fixture_value(crate::playback::ReplayFixtureVariant::ChangedEffectResponse)?;
        run_vat_replay_fixture_with_generic_receipts(
            generic_pass.value,
            generic_deny.value,
            generic_deny.first_divergence,
        )
    }

    #[cfg(test)]
    mod tests {
        // r[verify molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
        #[test]
        fn vat_replay_fixture_ref_matches_pre_extraction_capture() {
            let replay = super::run_vat_replay_fixture().expect("replay fixture");
            assert_eq!(replay.fixture_ref, "blake3:43213e5023106e79fb5073705d1370b6a8bdbf416425e345d47d61ba2e427bbf");
            assert_eq!(replay.receipts.len(), 6);
            let rendered = crate::codec::to_text(&replay.value).expect("render replay fixture");
            assert!(rendered.contains("vat-replay-receipt-v1"));
            assert!(rendered.contains("deterministic-replay-verify-v1"));
            assert!(rendered.contains("deterministic-first-divergence-v1"));
            assert!(rendered.contains("evidence-only-debugging-surface"));
            assert!(rendered.contains("deterministic-replay-identical-trace-and-state"));
            assert!(rendered.contains("first-divergence-input"));
            assert!(rendered.contains("first-divergence-effect-response"));
            assert!(rendered.contains("first-divergence-effect-request"));
            assert!(rendered.contains("first-divergence-policy-decision"));
            assert!(rendered.contains("first-divergence-state-hash"));
            assert!(rendered.contains("logical-clock-response-stable"));
            assert!(rendered.contains("seeded-random-response-stable"));
            assert!(rendered.contains("replay-profile-denies-real-external-effects"));
        }
    }
}
#[cfg(feature = "executable-extents")]
pub use molten_executable_extent as executable_extent;
pub mod extension;
pub use molten_transport_fabric::fabric;
pub mod fabric_consistency;
pub use molten_fabric_crypto_identity as fabric_crypto_identity;
pub mod fabric_durability {
    pub use molten_fabric_durability::*;

    impl<E: crate::system_extension::SystemExtensionExecutor> molten_fabric_durability::DurabilityHostDescriptor
        for crate::system_extension::Dispatcher<E>
    {
        fn service_id(&self) -> &str {
            &self.manifest().manifest().service_id
        }

        fn generation(&self) -> u64 {
            self.state().generation.get()
        }

        fn bound_port_profile(&self, key: &crate::fabric::FabricPortKey) -> Option<String> {
            self.manifest().binding_for(key).map(|binding| binding.binding.implementation_profile.clone())
        }
    }

    impl<A: molten_fabric_durability::DurableCommandShell> crate::system_extension::FabricEffectPort
        for molten_fabric_durability::RegisteredDurableEffectPort<A>
    {
        fn route(
            &mut self,
            binding: &crate::fabric::CanonicalPortBinding,
            effect: &crate::system_extension::TypedEffectRequest,
        ) -> crate::fabric::FabricPortResult<crate::system_extension::PortEffectOutput> {
            let output = self.route_effect(binding, effect)?;
            Ok(crate::system_extension::PortEffectOutput {
                output_schema_ref: output.output_schema_ref,
                output_ref: output.output_ref,
                materialized_output: None,
            })
        }
    }
}
pub use molten_fabric_execution as fabric_execution;
pub mod fabric_membership {
    pub use molten_fabric_membership::*;

    impl<E: crate::system_extension::SystemExtensionExecutor> molten_fabric_membership::MembershipHostDescriptor
        for crate::system_extension::Dispatcher<E>
    {
        fn service_id(&self) -> &str {
            &self.manifest().manifest().service_id
        }

        fn generation(&self) -> u64 {
            self.state().generation.get()
        }

        fn bound_port_profile(&self, key: &crate::fabric::FabricPortKey) -> Option<String> {
            self.manifest().binding_for(key).map(|binding| binding.binding.implementation_profile.clone())
        }
    }
}
pub mod fabric_observability;
pub mod fabric_simulation;
pub mod fabric_time {
    pub use molten_fabric_time::*;

    impl<E: crate::system_extension::SystemExtensionExecutor> molten_fabric_time::TimeHostDescriptor
        for crate::system_extension::Dispatcher<E>
    {
        fn service_id(&self) -> &str {
            &self.manifest().manifest().service_id
        }

        fn generation(&self) -> u64 {
            self.state().generation.get()
        }

        fn max_timers(&self) -> u64 {
            self.manifest().manifest().resources.max_timers
        }

        fn max_runnables(&self) -> u64 {
            self.manifest().manifest().resources.max_queued_events
        }

        fn max_concurrency(&self) -> u64 {
            self.manifest().manifest().resources.max_concurrent_callbacks
        }

        fn max_entropy_request_bytes(&self) -> u64 {
            self.manifest().manifest().resources.max_inflight_bytes
        }

        fn capability_refs(&self) -> &[String] {
            &self.manifest().manifest().capability_refs
        }

        fn bound_port_profile(&self, key: &crate::fabric::FabricPortKey) -> Option<String> {
            self.manifest().binding_for(key).map(|binding| binding.binding.implementation_profile.clone())
        }
    }

    #[cfg(test)]
    pub(crate) mod tests {
        pub(crate) fn live_profile() -> super::Profile {
            super::admit_profile(&super::TimeProfileDescriptor {
                schema: super::FABRIC_TIME_PROFILE_SCHEMA.to_string(),
                profile_id: "test-live".to_string(),
                profile_ref: "blake3:bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb".to_string(),
                kind: super::TimeProfileKind::Live,
                supported_domains: super::REQUIRED_TIME_DOMAINS.to_vec(),
                max_duration_ticks: 128,
                max_uncertainty_ticks: 128,
                max_timers: 128,
                max_runnables: 128,
                max_entropy_request_bytes: 128,
                max_entropy_total_bytes: 1_024,
                max_scheduler_concurrency: 4,
                max_scheduler_queue_depth: 8,
                fairness_bound_turns: None,
                scheduler_policy: super::SchedulerPolicy {
                    ordering: super::SchedulerOrdering::Fifo,
                    replay: super::SchedulerReplayPolicy::RecordedChoiceRequired,
                    overload: super::SchedulerOverloadPolicy::Reject,
                },
                evidence_mode: super::TimeEvidenceMode::Aggregate,
                non_claims: super::REQUIRED_TIME_NON_CLAIMS.to_vec(),
            })
            .expect("live profile")
        }
    }
}
pub mod fabric_transport {
    pub use molten_fabric_transport::*;

    impl<E: crate::system_extension::SystemExtensionExecutor> molten_fabric_transport::TransportHostDescriptor
        for crate::system_extension::Dispatcher<E>
    {
        fn service_id(&self) -> &str {
            &self.manifest().manifest().service_id
        }

        fn generation(&self) -> u64 {
            self.state().generation.get()
        }

        fn bound_port_profile(&self, key: &crate::fabric::FabricPortKey) -> Option<String> {
            self.manifest().binding_for(key).map(|binding| binding.binding.implementation_profile.clone())
        }
    }

    impl<A: molten_fabric_transport::TransportCommandShell> crate::system_extension::FabricEffectPort
        for molten_fabric_transport::RegisteredTransportEffectPort<A>
    {
        fn route(
            &mut self,
            binding: &crate::fabric::CanonicalPortBinding,
            effect: &crate::system_extension::TypedEffectRequest,
        ) -> crate::fabric::FabricPortResult<crate::system_extension::PortEffectOutput> {
            let output = self.route_effect(binding, effect)?;
            Ok(crate::system_extension::PortEffectOutput {
                output_schema_ref: output.output_schema_ref,
                output_ref: output.output_ref,
                materialized_output: None,
            })
        }
    }

    impl crate::system_extension::FabricEffectPort for molten_fabric_transport::Registered {
        fn route(
            &mut self,
            binding: &crate::fabric::CanonicalPortBinding,
            effect: &crate::system_extension::TypedEffectRequest,
        ) -> crate::fabric::FabricPortResult<crate::system_extension::PortEffectOutput> {
            let output = self.route_effect(binding, effect)?;
            Ok(crate::system_extension::PortEffectOutput {
                output_schema_ref: output.output_schema_ref,
                output_ref: output.output_ref,
                materialized_output: None,
            })
        }
    }
}
pub mod failures;
pub use molten_service_hardening_shell::hardening_core;
pub mod inventory;
pub mod inventory_api;
#[path = "ledger/mod.rs"]
pub mod journal;
#[path = "node/runtime.rs"]
pub mod kernel;
pub use molten_launch_peering::launch;
#[path = "evidence/chain.rs"]
pub mod lineage;
pub use molten_evidence_cluster_shell::live_binding_adoption;
pub use molten_runtime_policy_shell::lineage_meta;
pub mod live_reliability;
pub use molten_local_materialization::local_store;
#[path = "nixos/vm.rs"]
pub mod machine;
pub use molten_local_materialization::materialization;
pub mod memo;
#[path = "federation/mod.rs"]
pub mod mesh;
#[path = "remote/dataspace.rs"]
pub mod meshspace;
#[path = "upgrades/mod.rs"]
pub mod migrations;
pub use molten_distributed_multinode_core::multinode_core;
pub mod narratives;
#[path = "node/nativesystemextension.rs"]
pub mod nativehostnode;
#[path = "iroh/exchange.rs"]
pub mod netlink;
pub use molten_protocol_cluster_core::node_service_fsm_core;
pub use molten_runtime_policy_shell::node_profile_config_core;
#[path = "node/servicehost/mod.rs"]
pub mod node_service_host;
#[path = "node/servicehosting/mod.rs"]
pub mod node_service_hosting;
pub mod node_state;
pub mod objects {
    pub use molten_artifacts::*;

    pub(crate) struct BlocksArtifactChunkStore;

    impl molten_artifacts::ArtifactChunkStore for BlocksArtifactChunkStore {
        fn put_bytes_with_root(
            &self,
            chunk_root: &crate::local_store::ChunkStoreRoot,
            object_kind: &str,
            bytes: &[u8],
            chunk_size: u64,
        ) -> crate::failures::Result<molten_artifacts::ArtifactChunkPut> {
            let put = crate::blocks::put_bytes_with_root(chunk_root, object_kind, bytes, chunk_size)?;
            Ok(molten_artifacts::ArtifactChunkPut {
                manifest_ref: put.manifest_ref,
                receipt_value: put.receipt_value,
            })
        }

        fn read_object_with_root(
            &self,
            chunk_root: &crate::local_store::ChunkStoreRoot,
            manifest_ref: &str,
        ) -> crate::failures::Result<molten_artifacts::ArtifactChunkRead> {
            let read = crate::blocks::read_object_with_root(chunk_root, manifest_ref)?;
            Ok(molten_artifacts::ArtifactChunkRead { bytes: read.bytes })
        }
    }

    pub fn install_artifact(
        root: &std::path::Path,
        input: &molten_artifacts::ArtifactInstallInput,
    ) -> crate::failures::Result<molten_artifacts::ArtifactInstall> {
        molten_artifacts::install_artifact_with_chunk_store(root, input, &BlocksArtifactChunkStore)
    }

    pub fn install_artifact_with_root(
        root: &molten_artifacts::CapabilityArtifactRoot,
        input: &molten_artifacts::ArtifactInstallInput,
    ) -> crate::failures::Result<molten_artifacts::ArtifactInstall> {
        molten_artifacts::install_artifact_with_root_and_chunk_store(root, input, &BlocksArtifactChunkStore)
    }

    pub fn read_payload(root: &std::path::Path, artifact_ref: &str) -> crate::failures::Result<preserves::IOValue> {
        molten_artifacts::read_payload_with_chunk_store(root, artifact_ref, &BlocksArtifactChunkStore)
    }

    pub fn read_payload_with_root(
        root: &molten_artifacts::CapabilityArtifactRoot,
        artifact_ref: &str,
    ) -> crate::failures::Result<preserves::IOValue> {
        molten_artifacts::read_payload_with_root_and_chunk_store(root, artifact_ref, &BlocksArtifactChunkStore)
    }

    pub fn install_release_snapshot(
        root: &std::path::Path,
        input: &molten_artifacts::ReleaseSnapshotInstallInput,
    ) -> crate::failures::Result<molten_artifacts::ReleaseSnapshotInstall> {
        molten_artifacts::install_release_snapshot_with_chunk_store(root, input, &BlocksArtifactChunkStore)
    }

    pub fn install_release_snapshot_with_root(
        root: &molten_artifacts::CapabilityArtifactRoot,
        input: &molten_artifacts::ReleaseSnapshotInstallInput,
    ) -> crate::failures::Result<molten_artifacts::ReleaseSnapshotInstall> {
        molten_artifacts::install_release_snapshot_with_root_and_chunk_store(root, input, &BlocksArtifactChunkStore)
    }

    pub fn verify_release_snapshot(
        root: &std::path::Path,
        input: &molten_artifacts::ReleaseSnapshotVerifyInput,
    ) -> crate::failures::Result<molten_artifacts::ReleaseSnapshotVerifyReceipt> {
        molten_artifacts::verify_release_snapshot_with_chunk_store(root, input, &BlocksArtifactChunkStore)
    }

    pub fn verify_release_snapshot_with_root(
        root: &molten_artifacts::CapabilityArtifactRoot,
        input: &molten_artifacts::ReleaseSnapshotVerifyInput,
    ) -> crate::failures::Result<molten_artifacts::ReleaseSnapshotVerifyReceipt> {
        molten_artifacts::verify_release_snapshot_with_root_and_chunk_store(root, input, &BlocksArtifactChunkStore)
    }

    pub fn set_release_channel(
        root: &std::path::Path,
        input: &molten_artifacts::ReleaseChannelUpdateInput,
    ) -> crate::failures::Result<molten_artifacts::ReleaseChannelUpdate> {
        molten_artifacts::set_release_channel_with_chunk_store(root, input, &BlocksArtifactChunkStore)
    }

    pub fn set_release_channel_with_root(
        root: &molten_artifacts::CapabilityArtifactRoot,
        input: &molten_artifacts::ReleaseChannelUpdateInput,
    ) -> crate::failures::Result<molten_artifacts::ReleaseChannelUpdate> {
        molten_artifacts::set_release_channel_with_root_and_chunk_store(root, input, &BlocksArtifactChunkStore)
    }

    #[cfg(test)]
    mod tests {
        fn test_ref(label: &str) -> String {
            crate::codec::canonical_hash(&crate::codec::record("artifact-root-test-ref", vec![crate::codec::string(
                label,
            )]))
            .expect("test ref")
        }

        #[test]
        fn large_payload_uses_blocks_chunk_store() {
            let dir = tempfile::tempdir().expect("temp dir");
            let large = preserves::IOValue::new("x".repeat(molten_artifacts::INLINE_PAYLOAD_LIMIT + 512));
            let installed = super::install_artifact(dir.path(), &molten_artifacts::ArtifactInstallInput {
                kind: "doc".to_string(),
                payload: large.clone(),
                schema_refs: vec![test_ref("schema")],
                dependency_refs: Vec::new(),
                effect_manifest_ref: None,
                policy_refs: vec![test_ref("policy")],
                evidence_refs: vec![test_ref("evidence")],
                installer_ref: test_ref("installer"),
                capability_refs: vec![test_ref("capability")],
            })
            .expect("install large artifact");
            let manifest_ref = match &installed.artifact.payload {
                molten_artifacts::ArtifactPayloadRef::ContentRef { manifest_ref, .. } => manifest_ref.clone(),
                molten_artifacts::ArtifactPayloadRef::Inline { .. } => panic!("expected content-ref payload"),
            };
            assert_eq!(super::read_payload(dir.path(), &installed.artifact_ref).expect("read large payload"), large);
            let artifact_root = molten_artifacts::open_capability_artifact_root(dir.path()).expect("artifact root");
            let chunk_root =
                crate::local_store::ChunkStoreRoot::open_artifact_chunks(&artifact_root).expect("artifact chunk root");
            let raw = crate::blocks::read_object_with_root(&chunk_root, &manifest_ref).expect("read chunk object");
            assert_eq!(crate::codec::parse_canonical_bytes(&raw.bytes).expect("parse chunk payload"), large);
        }

        #[test]
        fn release_snapshot_caveat_is_searchable_in_inventory() {
            let dir = tempfile::tempdir().expect("temp dir");
            let base = super::install_artifact(dir.path(), &molten_artifacts::ArtifactInstallInput {
                kind: "schema".to_string(),
                payload: crate::codec::record("payload", vec![crate::codec::string("release-base")]),
                schema_refs: vec![test_ref("schema-base")],
                dependency_refs: Vec::new(),
                effect_manifest_ref: None,
                policy_refs: vec![test_ref("policy-base")],
                evidence_refs: vec![test_ref("evidence-base")],
                installer_ref: test_ref("installer-base"),
                capability_refs: vec![test_ref("capability-base")],
            })
            .expect("base artifact");
            let app = super::install_artifact(dir.path(), &molten_artifacts::ArtifactInstallInput {
                kind: "steel".to_string(),
                payload: crate::codec::record("payload", vec![crate::codec::string("release-app")]),
                schema_refs: vec![test_ref("schema-app")],
                dependency_refs: vec![base.artifact_ref.clone()],
                effect_manifest_ref: None,
                policy_refs: vec![test_ref("policy-app")],
                evidence_refs: vec![test_ref("evidence-app")],
                installer_ref: test_ref("installer-app"),
                capability_refs: vec![test_ref("capability-app")],
            })
            .expect("app artifact");
            let installed =
                super::install_release_snapshot(dir.path(), &molten_artifacts::ReleaseSnapshotInstallInput {
                    snapshot: molten_artifacts::ReleaseSnapshotDraftInput {
                        namespace_scope: "internal/pilot".to_string(),
                        snapshot_id: "snapshot-2026-07-09".to_string(),
                        artifact_refs: vec![base.artifact_ref, app.artifact_ref],
                        artifact_set_ref: Some(test_ref("artifact-set-snapshot")),
                        doc_refs: vec![test_ref("doc-snapshot")],
                        transcript_refs: vec![test_ref("transcript-snapshot")],
                        expected_receipt_refs: vec![test_ref("receipt-snapshot")],
                        policy_refs: vec![test_ref("policy-snapshot")],
                        provenance_refs: vec![test_ref("provenance-snapshot")],
                        source_gate_refs: vec![test_ref("source-gate-snapshot")],
                        resource_refs: vec![test_ref("resource-snapshot")],
                        compatibility_refs: vec![test_ref("compatibility-snapshot")],
                        migration_refs: vec![test_ref("migration-snapshot")],
                        upgrade_session_refs: vec![test_ref("upgrade-snapshot")],
                        rollback_refs: vec![test_ref("rollback-snapshot")],
                        cutover_refs: vec![test_ref("cutover-snapshot")],
                        caveats: vec!["pilot-scope".to_string(), "redaction: internal-only".to_string()],
                        non_claims: vec!["channel names do not grant authority, deployment, or execution".to_string()],
                        redaction_profile_ref: Some(test_ref("redaction-snapshot")),
                        signature_refs: vec![test_ref("signature-snapshot")],
                        stale_evidence_refs: Vec::new(),
                    },
                    installer_ref: test_ref("release-installer"),
                    capability_refs: vec![test_ref("release-install-capability")],
                })
                .expect("install release snapshot");
            let verified = super::verify_release_snapshot(dir.path(), &molten_artifacts::ReleaseSnapshotVerifyInput {
                snapshot_ref: installed.artifact_ref.clone(),
                required_caveats: vec!["pilot-scope".to_string()],
            })
            .expect("verify release snapshot");
            assert_eq!(verified.decision, "pass");
            let catalog = crate::inventory::search(dir.path(), None, &crate::inventory::SearchInput {
                root_refs: Vec::new(),
                include_dependencies: true,
                include_dependents: true,
                filters: vec![crate::inventory::Filter::Text(
                    "release-snapshot-caveat:pilot-scope".to_string(),
                )],
                visibility: crate::inventory::VisibilityInput::default(),
            })
            .expect("catalog release snapshot caveat search");
            assert_eq!(catalog.items.len(), 1);
        }
    }
}
#[path = "coordination/mod.rs"]
pub mod orchestration;
pub use molten_launch_peering::peering;
pub use molten_phases_shell::phases;
#[path = "operator/dogfood.rs"]
pub mod pilot;
pub use molten_profile_config_core::pilot_readiness;
pub mod playback {
    pub use molten_playback::*;

    struct BlocksPlaybackChunkStore;

    impl molten_playback::PlaybackChunkStore for BlocksPlaybackChunkStore {
        fn put_bytes(
            &self,
            chunk_root: &std::path::Path,
            object_kind: &str,
            bytes: &[u8],
            chunk_size: u64,
        ) -> crate::failures::Result<molten_playback::PlaybackChunkPut> {
            let put = crate::blocks::put_bytes(chunk_root, object_kind, bytes, chunk_size)?;
            Ok(molten_playback::PlaybackChunkPut {
                manifest_ref: put.manifest_ref,
            })
        }

        fn range_read(
            &self,
            chunk_root: &std::path::Path,
            manifest_ref: &str,
            offset: u64,
            length: u64,
        ) -> crate::failures::Result<molten_playback::PlaybackChunkRangeRead> {
            let read = crate::blocks::range_read(chunk_root, manifest_ref, offset, length)?;
            Ok(molten_playback::PlaybackChunkRangeRead {
                bytes: read.bytes,
                receipt_value: read.receipt_value,
            })
        }
    }

    pub fn replay_snapshot_manifest_bundle(
        chunk_root: &std::path::Path,
        variant: molten_playback::ReplayFixtureVariant,
    ) -> crate::failures::Result<molten_playback::ReplaySnapshotManifestBundle> {
        molten_playback::replay_snapshot_manifest_bundle_with(chunk_root, variant, &BlocksPlaybackChunkStore)
    }

    #[cfg(test)]
    mod tests {
        #[test]
        fn replay_snapshot_manifest_bundle_uses_blocks_chunk_store() {
            let dir = tempfile::tempdir().expect("temp dir");
            let bundle = super::replay_snapshot_manifest_bundle(
                dir.path(),
                molten_playback::ReplayFixtureVariant::ChangedEffectResponse,
            )
            .expect("snapshot manifest bundle");
            assert!(bundle.bundle_ref.starts_with("blake3:"));
            assert!(bundle.effect_log_manifest_ref.starts_with("blake3:"));
            let first_divergence_manifest_ref =
                bundle.first_divergence_manifest_ref.as_ref().expect("first divergence manifest ref");
            assert!(first_divergence_manifest_ref.starts_with("blake3:"));
            let effect_log_read =
                crate::blocks::read_object(dir.path(), &bundle.effect_log_manifest_ref).expect("read effect log");
            assert!(crate::codec::parse_canonical_bytes(&effect_log_read.bytes).is_ok());
            let range =
                crate::blocks::range_read(dir.path(), first_divergence_manifest_ref, 0, 16).expect("partial range");
            assert_eq!(range.bytes.len(), 16);
        }
    }
}
pub use molten_evidence_cluster_shell::proofs;
pub use molten_octet as octet;
pub use molten_phases_shell::proof_trace_core;
pub use molten_profile_config_core::profiling;
pub use molten_prolly_map as prolly_map;
pub use molten_protocol_cluster_core::propagation_core;
pub mod quality {
    pub use molten_octet::*;

    struct JournalArtifactLedger;

    impl molten_octet::OctetArtifactLedger for JournalArtifactLedger {
        fn import_artifact(
            &self,
            ledger_root: &std::path::Path,
            value: &preserves::IOValue,
        ) -> crate::failures::Result<String> {
            Ok(crate::journal::import_artifact(ledger_root, value)?.artifact_ref)
        }
    }

    pub fn import_octet_artifacts_to_ledger(
        input: &molten_octet::OctetArtifactLedgerInput,
    ) -> crate::failures::Result<molten_octet::OctetArtifactLedgerImport> {
        molten_octet::import_octet_artifacts_to_ledger_with(input, &JournalArtifactLedger)
    }
}
pub use molten_profile_config_core::release_profile_core;
pub use molten_protocol_cluster_core::raft_membership_core;
pub use molten_protocol_cluster_core::sans_io_protocol_core;
pub use molten_protocol_cluster_core::schema_identity_core_pilot;
pub use molten_runtime_policy_shell::quorum;
pub use molten_runtime_policy_shell::remediator;
pub use molten_runtime_support::supplies;
pub use molten_service_hardening_shell::registry;
#[cfg(feature = "spacewasm-pilot")]
pub use molten_spacewasm as spacewasm;
pub mod system_extension;
#[path = "harness/mod.rs"]
pub mod testbed;
pub use molten_evidence_cluster_shell::trace_core;
#[path = "rewrites/mod.rs"]
pub mod transforms;
pub use molten_transport_fabric::transport;
pub mod vault;
pub use molten_vault_shell as vault_authority;
pub mod wasm_component;
#[path = "wasm/performance/mod.rs"]
pub mod wasm_performance;
pub use molten_runtime_policy_shell::watchdog;
pub use molten_service_hardening_shell::worker_core;
#[path = "job/dag.rs"]
pub mod workload;
pub use molten_world_commit_merge::world_commit;
pub use molten_world_ops::world_branch_authority;
pub use molten_world_verification::world_benchmark;
pub mod world_distribution;
pub use molten_world_commit_merge::world_merge;
pub use molten_world_head as world_head;
pub use molten_world_ops::world_operator;
pub use molten_world_promotion as world_promotion;
pub use molten_world_verification::world_faults;
pub mod world_replay {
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
            let bundle =
                crate::testbed::sealed_repro_bundle_value_with_command(&run.report_value, &["molten".to_string()])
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
}
pub use molten_evidence_proof_core::mantle_coord;
pub use molten_evidence_proof_core::rising_tide;
#[cfg(feature = "doltlite-oracle")]
pub use molten_world_ops::world_state_oracle;
pub use molten_world_snapshot as world_snapshot;
pub use molten_world_witness as world_witness;

#[cfg(test)]
#[path = "lineage_meta/tests/evaluation.rs"]
mod lineage_meta_tests;
#[cfg(test)]
#[path = "node_profile_config_core/tests.rs"]
mod node_profile_config_core_tests;
#[cfg(test)]
mod quorum_tests;
#[cfg(test)]
#[path = "service/records_tests.rs"]
mod registry_tests;
#[cfg(test)]
mod remediator_tests;
#[cfg(test)]
#[path = "test/support.rs"]
pub(crate) mod test_support;
#[cfg(test)]
mod watchdog_tests;
// Loopback port claims for the library's tests: Linux abstract Unix sockets and the kernel's
// ephemeral range. Mounted here, not in `test_support`, which the integration test crates share.
#[cfg(all(test, target_os = "linux"))]
pub(crate) mod test_loopback;

pub mod core_api {
    pub use molten_core::*;
}

pub mod prelude {
    pub use crate::Failure;
    pub use crate::Result;
    pub use crate::core_api::prelude::*;
}

pub use crate::failures::Failure;
pub use crate::failures::Result;

pub fn greeting() -> &'static str {
    "hello from molten"
}

#[cfg(test)]
mod tests {
    #[test]
    fn greeting_mentions_project_name() {
        assert!(super::greeting().contains("molten"));
    }
}
