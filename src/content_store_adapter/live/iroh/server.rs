//! Live handle-rooted durable `/iroh-bytes/4` provider node wrapper.

// r[impl molten.content_store.durable_iroh_blobs_streaming]

/// Configuration for starting a handle-rooted [`DurableBlobNode`].
pub struct DurableBlobNodeConfig {
    pub max_blob_bytes: usize,
    pub secret_key: iroh::SecretKey,
    pub access_gate: super::auth::ProviderAccessGate,
    pub path_policy: super::serve::BulkStreamPathPolicy,
}

/// Live handle-rooted durable `/iroh-bytes/4` provider node.
pub struct DurableBlobNode {
    router: iroh::protocol::Router,
    store: std::sync::Arc<crate::blocks::PersistentBlobStore>,
    handler: super::serve::DurableBlobProtocolHandler,
    endpoint_addr: iroh::EndpointAddr,
    endpoint_id: iroh::EndpointId,
}

impl DurableBlobNode {
    /// Start a provider node anchored strictly through a [`crate::node_state::DirectoryRoot`]
    /// (`NodeStateRoot`) open-directory capability handle.
    pub async fn start_from_node_state(
        node_state: &crate::node_state::DirectoryRoot,
        config: DurableBlobNodeConfig,
    ) -> crate::failures::Result<Self> {
        let chunk_root = node_state.chunk_store()?;
        Self::start_from_chunk_root(chunk_root, config).await
    }

    /// Start a provider node anchored strictly through a [`crate::blocks::CapabilityChunkRoot`]
    /// open-directory capability handle.
    pub async fn start_from_chunk_root(
        chunk_root: crate::blocks::CapabilityChunkRoot,
        config: DurableBlobNodeConfig,
    ) -> crate::failures::Result<Self> {
        let max_blob_bytes = u64::try_from(config.max_blob_bytes)
            .map_err(|_| crate::failures::Failure::invalid_harness("max_blob_bytes does not fit u64"))?;
        let store = std::sync::Arc::new(crate::blocks::PersistentBlobStore::from_root(chunk_root, max_blob_bytes)?);
        let endpoint = iroh::Endpoint::builder(iroh::endpoint::presets::Minimal)
            .secret_key(config.secret_key)
            .relay_mode(iroh::RelayMode::Disabled)
            .bind()
            .await
            .map_err(|error| {
                crate::failures::Failure::invalid_harness(format!("durable iroh-blobs endpoint bind failed: {error}"))
            })?;
        let endpoint_addr = endpoint.addr();
        let endpoint_id = endpoint.id();
        let handler = super::serve::DurableBlobProtocolHandler::new(
            std::sync::Arc::clone(&store),
            config.access_gate,
            config.path_policy,
        );
        let router = iroh::protocol::Router::builder(endpoint).accept(iroh_blobs::ALPN, handler.clone()).spawn();
        debug_assert_eq!(endpoint_addr.id, endpoint_id);
        debug_assert_eq!(store.max_blob_bytes(), max_blob_bytes);
        Ok(Self {
            router,
            store,
            handler,
            endpoint_addr,
            endpoint_id,
        })
    }

    /// Durably publish `bytes` into the capability-rooted blob store and return its verified ref.
    pub fn publish_blob(
        &self,
        expected_ref: Option<&str>,
        bytes: &[u8],
    ) -> crate::failures::Result<super::serve::DurableBlobRef> {
        let outcome = self.store.put_verified(expected_ref, bytes)?;
        Ok(super::serve::DurableBlobRef::from_put_outcome(&outcome))
    }

    /// Read back and BLAKE3-verify a blob through the open capability handle.
    pub fn read_verified_blob(&self, blob_ref: &str, expected_len: Option<u64>) -> crate::failures::Result<Vec<u8>> {
        self.store.get_verified(blob_ref, expected_len)
    }

    /// Check whether `blob_ref` is durably present and passes full BLAKE3 integrity verification.
    pub fn contains_verified_blob(&self, blob_ref: &str) -> crate::failures::Result<bool> {
        self.store.contains_verified(blob_ref)
    }

    #[must_use]
    pub fn store(&self) -> &std::sync::Arc<crate::blocks::PersistentBlobStore> {
        &self.store
    }

    #[must_use]
    pub fn endpoint_addr(&self) -> &iroh::EndpointAddr {
        &self.endpoint_addr
    }

    #[must_use]
    pub const fn endpoint_id(&self) -> iroh::EndpointId {
        self.endpoint_id
    }

    #[must_use]
    pub fn metrics(&self) -> &std::sync::Arc<super::serve::ProviderMetrics> {
        self.handler.metrics()
    }

    #[cfg(test)]
    pub fn set_fault(&self, fault: super::serve::ProviderFault) {
        self.handler.set_fault(fault);
    }

    /// Gracefully close the `/iroh-bytes/4` router and endpoint.
    pub async fn shutdown(self) -> crate::failures::Result<()> {
        self.router.shutdown().await.map_err(|error| {
            crate::failures::Failure::invalid_harness(format!("durable iroh-blobs router shutdown failed: {error}"))
        })
    }
}
