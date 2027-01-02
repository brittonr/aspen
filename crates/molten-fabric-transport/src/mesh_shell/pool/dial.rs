//! Pooled QUIC connection acquisition, eviction, and reuse for [`IrohPeerMesh`].

// r[impl molten.fabric_transport.pooled_multiplexed_mesh]

use super::*;

impl IrohPeerMesh {
    /// Returns the live QUIC connection cached for `peer_id` at the active generation, if any.
    pub async fn cached_connection_for(&self, peer_id: iroh::EndpointId) -> Option<iroh::endpoint::Connection> {
        let mesh_id = MeshEndpointId::new(&format!("iroh:{peer_id}")).ok()?;
        let generation = self.policy.active_generation().ok()?;
        let key = PoolConnectionKey {
            endpoint_id: mesh_id,
            alpn: MeshAlpn::mesh_pool_v2(),
            generation,
        };
        self.inner.lock().await.connections.get(&key).cloned()
    }

    pub(super) async fn acquire_or_dial(
        &self,
        target: &PeerTargetAddr,
        now_ms: MeshTickMs,
    ) -> Result<(PoolConnectionKey, iroh::endpoint::Connection, bool), FrameError> {
        let peer_id = target.endpoint_id();
        let mesh_id = MeshEndpointId::new(&format!("iroh:{peer_id}")).map_err(FrameError::Pool)?;
        let generation = self.policy.active_generation()?;
        let key = PoolConnectionKey {
            endpoint_id: mesh_id,
            alpn: MeshAlpn::mesh_pool_v2(),
            generation,
        };
        if let Some(reused) = self.try_reuse_cached(&key, now_ms).await? {
            return Ok((key, reused, true));
        }
        let connection = self.connect_fresh(target, peer_id).await?;
        self.handshakes_completed.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let mut guard = self.inner.lock().await;
        let outcome = acquire_pooled_connection(&guard.pool_state, &PoolAcquireRequest {
            key: key.clone(),
            now_ms,
        })
        .map_err(FrameError::Pool)?;
        if let ConnectionDisposition::OpenedAfterEviction { evicted_key } = &outcome.disposition
            && let Some(evicted_conn) = guard.connections.remove(evicted_key)
        {
            evicted_conn.close(iroh::endpoint::VarInt::from_u32(hub::POOL_CLOSE_CODE), b"capacity-evicted");
        }
        guard.pool_state = outcome.next_state;
        guard.connections.insert(key.clone(), connection.clone());
        debug_assert_eq!(connection.remote_id(), peer_id);
        debug_assert!(guard.connections.contains_key(&key));
        Ok((key, connection, false))
    }

    async fn try_reuse_cached(
        &self,
        key: &PoolConnectionKey,
        now_ms: MeshTickMs,
    ) -> Result<Option<iroh::endpoint::Connection>, FrameError> {
        let mut guard = self.inner.lock().await;
        if let Some(conn) = guard.connections.get(key).cloned()
            && conn.close_reason().is_none()
        {
            let outcome = acquire_pooled_connection(&guard.pool_state, &PoolAcquireRequest {
                key: key.clone(),
                now_ms,
            })
            .map_err(FrameError::Pool)?;
            guard.pool_state = outcome.next_state;
            self.pool_hits.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            debug_assert!(conn.close_reason().is_none());
            debug_assert!(guard.connections.contains_key(key));
            return Ok(Some(conn));
        }
        if let Some(dead) = guard.connections.remove(key) {
            dead.close(iroh::endpoint::VarInt::from_u32(hub::POOL_CLOSE_CODE), b"stale-closed");
            guard.pool_state.connections.remove(key);
        }
        Ok(None)
    }

    async fn connect_fresh(
        &self,
        target: &PeerTargetAddr,
        peer_id: iroh::EndpointId,
    ) -> Result<iroh::endpoint::Connection, FrameError> {
        let connection = tokio::time::timeout(self.config.connect_timeout, async {
            match target {
                PeerTargetAddr::Explicit(addr) => {
                    self.endpoint.connect(addr.clone(), MESH_POOL_V2_ALPN.as_bytes()).await
                }
                PeerTargetAddr::ResolveById(id) => self.endpoint.connect(*id, MESH_POOL_V2_ALPN.as_bytes()).await,
            }
        })
        .await
        .map_err(|_| FrameError::Timeout("connect"))?
        .map_err(|err| FrameError::TransportIo(err.to_string()))?;
        if connection.remote_id() != peer_id {
            connection.close(iroh::endpoint::VarInt::from_u32(1), b"remote-id-mismatch");
            return Err(FrameError::Relay(MeshRelayIssue::RemoteEndpointIdMismatch));
        }
        Ok(connection)
    }
}
