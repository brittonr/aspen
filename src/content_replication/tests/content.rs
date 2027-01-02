#![cfg(unix)]

use std::os::fd::AsRawFd;

use molten_core::content_replication::*;
use molten_core::content_store_adapter::*;

use super::super::*;
use super::support::*;
use crate::content_store_adapter::*;

const CONTENT_CHUNK_COUNT: usize = 1;
const CONTENT_OPERATION_LIMIT: usize = 4;
const CONTENT_EVENT_LIMIT: usize = 16;
const CONTENT_DEADLINE_TICKS: u64 = 64;
const CONTENT_RETRY_LIMIT: u32 = 4;
const CONTENT_BYTES_VALUE: u8 = b'x';

pub struct SimulatedStore {
    profile: ContentAdapterProfile,
    descriptor: ContentManifestDescriptor,
    chunks: std::collections::BTreeMap<String, Vec<u8>>,
    inventory: Inventory,
    fault: Option<Fault>,
    events: Events,
}

impl SimulatedStore {
    pub fn new(manifest: &Manifest, events: &Events, fault: Option<Fault>) -> crate::failures::Result<Self> {
        let bytes = fixture_bytes()?;
        let chunk_size_bytes = usize::try_from(CONTENT_BYTES)
            .map_err(|_| crate::failures::Failure::invalid_harness("content fixture size exceeds usize"))?;
        let chunk_ref = crate::blocks::hash_chunk(&bytes, chunk_size_bytes);
        let descriptor = descriptor(manifest, chunk_ref.clone());
        let profile = profile(manifest, ContentAdapterClass::DeterministicSimulation)?;
        Ok(Self {
            profile,
            descriptor,
            chunks: std::collections::BTreeMap::from([(chunk_ref, bytes)]),
            inventory: Inventory {
                replicas: vec![source_replica(manifest)],
            },
            fault,
            events: events.clone(),
        })
    }
}

impl ContentPort for SimulatedStore {
    fn inventory(&mut self, _manifest: &Manifest) -> crate::failures::Result<Inventory> {
        self.events.borrow_mut().push("simulated-inventory");
        Ok(self.inventory.clone())
    }

    fn verify(
        &mut self,
        action: &Action,
        _envelope: &TransferEnvelope,
    ) -> crate::failures::Result<VerificationObservation> {
        self.events.borrow_mut().push("simulated-content");
        let command = command(&self.profile, &self.descriptor, action)?;
        let execution = execute_simulated_stream(SimulatedStreamInput {
            profile: &self.profile,
            manifest: &self.descriptor,
            command: &command,
            generation: GENERATION,
            retained: None,
            chunks: &self.chunks,
            fault: self.fault,
        })?;
        if !content_is_available(&self.descriptor, &execution.state.artifact) {
            return Err(crate::failures::Failure::invalid_harness(
                "simulated replication content did not become verified",
            ));
        }
        verification(action, &self.descriptor, digest('1'))
    }

    fn cleanup(&mut self, _action: &Action, _admission: &CleanupObservation) -> crate::failures::Result<String> {
        Err(crate::failures::Failure::invalid_harness("simulation conformance does not execute cleanup"))
    }
}

pub struct LocalStore {
    _temp: cap_tempfile::TempDir,
    root: crate::blocks::CapabilityChunkRoot,
    profile: ContentAdapterProfile,
    descriptor: ContentManifestDescriptor,
    bytes: Vec<u8>,
    inventory: Inventory,
    events: Events,
}

impl LocalStore {
    pub fn new(manifest: &mut Manifest, events: &Events) -> crate::failures::Result<Self> {
        let temp = cap_tempfile::tempdir(cap_tempfile::ambient_authority()).map_err(crate::failures::Failure::from)?;
        let descriptor_path = std::path::PathBuf::from(format!("/proc/self/fd/{}", temp.as_raw_fd()));
        let host_path = std::fs::read_link(descriptor_path).map_err(crate::failures::Failure::from)?;
        let root = crate::blocks::CapabilityChunkRoot::open(&host_path)?;
        let bytes = fixture_bytes()?;
        let stored = crate::blocks::put_bytes_with_root(&root, "replication-fixture", &bytes, CONTENT_BYTES)?;
        let stored_manifest = crate::blocks::read_manifest_with_root(&root, &stored.manifest_ref)?;
        let descriptor = manifest_descriptor(&stored_manifest);
        manifest.contents[0].manifest_ref = descriptor.manifest_ref.clone();
        let profile = profile(manifest, ContentAdapterClass::CapabilityLocal)?;
        debug_assert!(!bytes.is_empty());
        debug_assert!(!descriptor.manifest_ref.is_empty());
        Ok(Self {
            _temp: temp,
            root,
            profile,
            descriptor,
            bytes,
            inventory: Inventory {
                replicas: vec![source_replica(manifest)],
            },
            events: events.clone(),
        })
    }
}

impl ContentPort for LocalStore {
    fn inventory(&mut self, _manifest: &Manifest) -> crate::failures::Result<Inventory> {
        self.events.borrow_mut().push("local-inventory");
        Ok(self.inventory.clone())
    }

    fn verify(
        &mut self,
        action: &Action,
        _envelope: &TransferEnvelope,
    ) -> crate::failures::Result<VerificationObservation> {
        self.events.borrow_mut().push("local-content");
        let command = command(&self.profile, &self.descriptor, action)?;
        let execution = execute_stream_get(&self.profile, &self.root, &command, GENERATION, None)?;
        let assembled = assemble_verified(&execution.manifest, &execution.state.artifact, &execution.verified_chunks)?;
        if assembled != self.bytes {
            return Err(crate::failures::Failure::invalid_harness("local replication content readback drifted"));
        }
        verification(action, &self.descriptor, digest('2'))
    }

    fn cleanup(&mut self, _action: &Action, _admission: &CleanupObservation) -> crate::failures::Result<String> {
        Err(crate::failures::Failure::invalid_harness("local conformance does not execute cleanup"))
    }
}

fn profile(manifest: &Manifest, class: ContentAdapterClass) -> crate::failures::Result<ContentAdapterProfile> {
    crate::content_store_adapter::profile(
        "content-replication-conformance-v1",
        manifest.content_profile_ref.clone(),
        class,
        ContentResourceBounds {
            max_total_bytes: CONTENT_BYTES,
            max_chunk_count: CONTENT_CHUNK_COUNT,
            max_chunk_bytes: CONTENT_BYTES,
            max_range_bytes: CONTENT_BYTES,
            max_concurrent_operations: CONTENT_OPERATION_LIMIT,
            max_queued_bytes: CONTENT_BYTES,
            max_memory_bytes: CONTENT_BYTES,
            max_deadline_ticks: CONTENT_DEADLINE_TICKS,
            max_retries: CONTENT_RETRY_LIMIT,
            max_events: CONTENT_EVENT_LIMIT,
            max_status_entries: CONTENT_EVENT_LIMIT,
        },
        vec![manifest.evidence_profile_ref.clone()],
    )
}

fn descriptor(manifest: &Manifest, chunk_ref: String) -> ContentManifestDescriptor {
    ContentManifestDescriptor {
        manifest_ref: manifest.contents[0].manifest_ref.clone(),
        total_length_bytes: CONTENT_BYTES,
        chunker: "fixed-v1".to_string(),
        chunk_size_bytes: CONTENT_BYTES,
        metadata_ref: digest('0'),
        policy_refs: vec![manifest.retention_policy_ref.clone()],
        evidence_refs: vec![manifest.evidence_profile_ref.clone()],
        chunks: vec![ContentChunkDescriptor {
            chunk_ref,
            length_bytes: CONTENT_BYTES,
            position: 0,
            transform: "identity".to_string(),
        }],
    }
}

fn command(
    profile: &ContentAdapterProfile,
    descriptor: &ContentManifestDescriptor,
    action: &Action,
) -> crate::failures::Result<ContentCommand> {
    crate::content_store_adapter::command(profile, CommandInput {
        operation_ref: action.operation_id.clone(),
        operation: ContentOperation::Get,
        manifest: descriptor,
        range: None,
        submitted_tick: 1,
        deadline_tick: CONTENT_DEADLINE_TICKS,
        retry_count: action.attempt.saturating_sub(1),
        cancelled: false,
        policy_refs: vec![digest('5')],
    })
}

fn verification(
    action: &Action,
    descriptor: &ContentManifestDescriptor,
    verification_ref: String,
) -> crate::failures::Result<VerificationObservation> {
    Ok(VerificationObservation {
        verification_ref,
        operation_id: action.operation_id.clone(),
        replica: Replica {
            content_ref: action.content_ref.clone(),
            peer_id: action.target_peer.clone(),
            fault_domain: action.fault_domain.clone(),
            generation: GENERATION,
            membership_epoch: MEMBERSHIP_EPOCH,
            placement_epoch: PLACEMENT_EPOCH,
            present: true,
            identity_verified: true,
            pinned: true,
            protected: action.preserve_protected_form,
            manifest_ref: descriptor.manifest_ref.clone(),
            cleanup_clearance_ref: None,
        },
        identity_verified: true,
        authorization_admitted: true,
    })
}

fn fixture_bytes() -> crate::failures::Result<Vec<u8>> {
    let length_bytes = usize::try_from(CONTENT_BYTES)
        .map_err(|_| crate::failures::Failure::invalid_harness("content fixture size exceeds usize"))?;
    Ok(vec![CONTENT_BYTES_VALUE; length_bytes])
}
