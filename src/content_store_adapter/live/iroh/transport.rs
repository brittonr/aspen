use molten_core::content_store_adapter::*;

use super::*;

#[derive(Debug, Clone)]
pub(super) struct ChunkLocator {
    pub(super) chunk_ref: String,
    pub(super) position: usize,
    pub(super) ticket: iroh_blobs::ticket::BlobTicket,
}

pub struct Identity<'a> {
    pub namespace: &'a crate::node_state::Scope,
    pub endpoint_id: &'a str,
    pub handle_ref: &'a str,
    pub backend_ref: &'a str,
}

pub struct Publication {
    router: iroh::protocol::Router,
    _store: std::sync::Arc<crate::blocks::PersistentBlobStore>,
    pub(super) manifest: ContentManifestDescriptor,
    pub(super) locators: Vec<ChunkLocator>,
    pub(super) backend_hint_ref: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteExecution {
    pub state: Artifact<ContentPartialState>,
    pub events: Vec<Artifact<ContentEvent>>,
    pub verified_chunks: Vec<VerifiedChunkPayload>,
    pub backend_hint_ref: String,
}

impl Publication {
    pub fn manifest(&self) -> &ContentManifestDescriptor {
        &self.manifest
    }

    pub fn backend_hint_ref(&self) -> &str {
        &self.backend_hint_ref
    }

    #[cfg(test)]
    pub(crate) fn invalidate_first_locator(&mut self) {
        if let Some(locator) = self.locators.first_mut() {
            locator.ticket = iroh_blobs::ticket::BlobTicket::new(
                locator.ticket.addr().clone(),
                iroh_blobs::Hash::new(b"missing-live-iroh-blob"),
                iroh_blobs::BlobFormat::Raw,
            );
        }
    }

    pub async fn shutdown(self) -> crate::failures::Result<()> {
        self.router.shutdown().await.map_err(|error| {
            crate::failures::Failure::invalid_harness(format!("live Iroh blob router shutdown failed: {error}"))
        })
    }
}

// r[impl molten.content_store.durable_iroh_blobs_streaming]
// r[impl molten.content_store_adapter.identity_boundary]
// r[impl molten.content_store_adapter.verify_before_available]
#[cfg_attr(
    any(feature = "profiler", feature = "profiler-disabled"),
    flux_profiler::timed("molten_iroh_publish_chunks")
)]
pub async fn publish_chunks(
    profile: &ContentAdapterProfile,
    root: &crate::blocks::CapabilityChunkRoot,
    manifest_ref: &str,
    identity: Identity<'_>,
) -> crate::failures::Result<Publication> {
    if profile.class != ContentAdapterClass::IrohBlobs {
        return Err(crate::failures::Failure::invalid_harness(
            "live Iroh publication requires iroh-blobs adapter profile",
        ));
    }
    let source_manifest = crate::blocks::read_manifest_with_root(root, manifest_ref)?;
    let manifest = manifest_descriptor(&source_manifest);
    let profile_issues = validate_content_profile(profile);
    if !profile_issues.is_empty() {
        return Err(crate::failures::Failure::invalid_harness(format!("live Iroh profile denied: {profile_issues:?}")));
    }
    let manifest_issues = validate_manifest_descriptor(&manifest);
    if !manifest_issues.is_empty() {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "live Iroh manifest denied: {manifest_issues:?}"
        )));
    }
    if manifest.total_length_bytes > profile.bounds.max_total_bytes
        || manifest.chunks.len() > profile.bounds.max_chunk_count
    {
        return Err(crate::failures::Failure::invalid_harness("live Iroh publication exceeds adapter bounds"));
    }
    let secret_key = crate::fabric_crypto_identity::load_transport_secret_for(
        identity.namespace,
        crate::fabric_crypto_identity::TransportSecretLookup {
            expected_endpoint_id: identity.endpoint_id,
            expected_handle_ref: identity.handle_ref,
            backend_ref: identity.backend_ref,
        },
    )?;
    let blob_root = crate::node_state::DirectoryRoot::from_dir(root.root().try_clone_dir()?).chunk_store()?;
    let max_blob_bytes = u64::try_from(crate::blocks::DEFAULT_MAX_BLOB_BYTES)
        .map_err(|_| crate::failures::Failure::invalid_harness("DEFAULT_MAX_BLOB_BYTES does not fit u64"))?;
    let store = std::sync::Arc::new(crate::blocks::PersistentBlobStore::from_root(blob_root, max_blob_bytes)?);
    let endpoint = iroh::Endpoint::builder(iroh::endpoint::presets::Minimal)
        .secret_key(secret_key)
        .relay_mode(iroh::RelayMode::Disabled)
        .bind()
        .await
        .map_err(super::check::error)?;
    let (locators, allowed_hashes) = publish_verified_locators(root, &source_manifest, &store, endpoint.addr())?;
    let handler = DurableBlobProtocolHandler::new(
        std::sync::Arc::clone(&store),
        ProviderAccessGate::scoped_hashes(allowed_hashes),
        BulkStreamPathPolicy::DirectOnly,
    );
    let router = iroh::protocol::Router::builder(endpoint).accept(iroh_blobs::ALPN, handler).spawn();
    let backend_hint_ref = backend_hint_ref(
        ContentAdapterClass::IrohBlobs,
        &format!("{}\0{}", identity.endpoint_id, identity.backend_ref),
    );
    debug_assert_eq!(locators.len(), manifest.chunks.len());
    debug_assert!(!backend_hint_ref.is_empty());
    Ok(Publication {
        router,
        _store: store,
        manifest,
        locators,
        backend_hint_ref,
    })
}

fn publish_verified_locators(
    root: &crate::blocks::CapabilityChunkRoot,
    source_manifest: &crate::blocks::ChunkManifest,
    store: &crate::blocks::PersistentBlobStore,
    endpoint_addr: iroh::EndpointAddr,
) -> crate::failures::Result<(Vec<ChunkLocator>, std::collections::BTreeSet<iroh_blobs::Hash>)> {
    let manifest_chunk_size_bytes = usize::try_from(source_manifest.chunk_size_bytes)
        .map_err(|_| crate::failures::Failure::invalid_harness("live Iroh manifest chunk size does not fit usize"))?;
    let mut locators = Vec::with_capacity(source_manifest.chunks.len());
    let mut allowed_hashes = std::collections::BTreeSet::new();
    for (position, chunk) in source_manifest.chunks.iter().enumerate() {
        let bytes = crate::blocks::read_verified_chunk(root, chunk, manifest_chunk_size_bytes)?;
        let outcome = store.put_verified(None, &bytes)?;
        allowed_hashes.insert(outcome.iroh_hash);
        locators.push(ChunkLocator {
            chunk_ref: chunk.chunk_ref.clone(),
            position,
            ticket: iroh_blobs::ticket::BlobTicket::new(
                endpoint_addr.clone(),
                outcome.iroh_hash,
                iroh_blobs::BlobFormat::Raw,
            ),
        });
    }
    debug_assert_eq!(locators.len(), source_manifest.chunks.len());
    debug_assert!(allowed_hashes.len() <= locators.len());
    Ok((locators, allowed_hashes))
}

/// The profile, publication, command, generation, retained state, and timeout of one live Iroh
/// stream get.
#[derive(Clone, Copy)]
pub struct StreamGetInput<'a> {
    pub profile: &'a ContentAdapterProfile,
    pub publication: &'a Publication,
    pub command: &'a ContentCommand,
    pub generation: u64,
    pub retained: Option<&'a ContentPartialState>,
    pub timeout: std::time::Duration,
}

// r[impl molten.content_store_adapter.verify_before_available]
fn begin_stream(input: StreamGetInput<'_>) -> crate::failures::Result<ContentPartialState> {
    if input.profile.class != ContentAdapterClass::IrohBlobs {
        return Err(crate::failures::Failure::invalid_harness("live Iroh get requires iroh-blobs adapter profile"));
    }
    let preflight = preflight_content_operation(
        input.profile,
        &input.publication.manifest,
        input.command,
        molten_core::content_store_adapter::ContentBacklog {
            active_operations: 0,
            queued_bytes: 0,
        },
    );
    if preflight.terminal != ContentTerminal::Accepted || !preflight.issues.is_empty() {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "live Iroh preflight denied: {:?}",
            preflight.issues
        )));
    }
    debug_assert_eq!(preflight.terminal, ContentTerminal::Accepted);
    debug_assert!(preflight.issues.is_empty());
    begin_partial_state(input.profile, &input.publication.manifest, input.command, input.generation, input.retained)
        .map_err(|issues| {
            crate::failures::Failure::invalid_harness(format!("live Iroh partial state denied: {issues:?}"))
        })
}

// r[impl molten.content_store_adapter.live_sim_conformance]
#[cfg_attr(
    any(feature = "profiler", feature = "profiler-disabled"),
    flux_profiler::timed("molten_iroh_stream_get")
)]
pub async fn fetch_stream(input: StreamGetInput<'_>) -> crate::failures::Result<RemoteExecution> {
    let StreamGetInput {
        profile,
        publication,
        command,
        ..
    } = input;
    let mut state = begin_stream(input)?;
    let client = iroh::Endpoint::builder(iroh::endpoint::presets::Minimal)
        .relay_mode(iroh::RelayMode::Disabled)
        .bind()
        .await
        .map_err(super::check::error)?;
    let resume_position = state.verified_chunk_refs.len();
    // Every remaining locator adds exactly one event and at most one verified chunk.
    let remaining_locators = publication.locators.len().saturating_sub(resume_position);
    let mut events = Vec::with_capacity(remaining_locators);
    let mut verified_chunks = Vec::with_capacity(remaining_locators);
    for locator in publication.locators.iter().skip(resume_position) {
        let verified = match super::check::verify_located_chunk(&client, input, locator, &state).await? {
            Ok(verified) => verified,
            Err((failure, chunk_ref)) => {
                state = classify_content_failure(profile, &state, failure, UNACKNOWLEDGED_PUT)
                    .map_err(super::check::transition_error)?;
                events.push(super::check::terminal_event(profile, command, &publication.manifest, &state, chunk_ref)?);
                client.close().await;
                return super::check::finish_execution(profile, publication, state, events, verified_chunks);
            }
        };
        state = verified.next_state;
        events.push(bind_event(
            profile,
            &event(EventInput {
                command,
                sequence: verified.observation.sequence,
                terminal: state.terminal,
                chunk_ref: Some(verified.descriptor.chunk_ref.clone()),
                observed_bytes: verified.observation.observed_length_bytes,
                failure: None,
                evidence_refs: &publication.manifest.evidence_refs,
            }),
        )?);
        verified_chunks.push(VerifiedChunkPayload {
            chunk_ref: verified.descriptor.chunk_ref.clone(),
            position: verified.descriptor.position,
            bytes: verified.bytes,
        });
    }
    client.close().await;
    if !content_is_available(&publication.manifest, &state) {
        return Err(crate::failures::Failure::invalid_harness("live Iroh transfer ended before full verification"));
    }
    debug_assert!(content_is_available(&publication.manifest, &state));
    debug_assert_eq!(events.len(), verified_chunks.len());
    super::check::finish_execution(profile, publication, state, events, verified_chunks)
}

/// A located chunk that was fetched, measured, and admitted into the next partial state.
pub(super) struct VerifiedChunk<'a> {
    pub(super) descriptor: &'a ContentChunkDescriptor,
    pub(super) bytes: Vec<u8>,
    pub(super) observation: ContentChunkObservation,
    pub(super) next_state: ContentPartialState,
}

/// Why a located chunk could not be verified, with the chunk ref when the failure is tied to the
/// chunk.
pub(super) type ChunkFailure = (ContentFailure, Option<String>);
