//! Ergonomic typed capability handles for `aspen:fabric@1.0.0`.
// r[impl molten.wasm_component.official_aspen_sdk]

use crate::bridge::FabricHost;
use crate::wire::PreservesCodec;

/// Guest turn context exposing typed capability handles for all six `aspen:fabric@1.0.0`
/// interfaces.
pub struct ActorContext<'a> {
    host: &'a mut dyn FabricHost,
}

impl<'a> ActorContext<'a> {
    #[must_use]
    pub fn new(host: &'a mut dyn FabricHost) -> Self {
        Self { host }
    }

    #[must_use]
    pub fn fence(&self) -> crate::fault::ExecutionFence {
        self.host.fence()
    }

    #[must_use]
    pub fn dataspace(&mut self) -> DataspaceHandle<'_> {
        DataspaceHandle { host: self.host }
    }

    #[must_use]
    pub fn actor(&mut self) -> ActorHandle<'_> {
        ActorHandle { host: self.host }
    }

    #[must_use]
    pub fn state(&mut self) -> StateStore<'_> {
        StateStore { host: self.host }
    }

    #[must_use]
    pub fn blob(&mut self) -> BlobHandle<'_> {
        BlobHandle { host: self.host }
    }

    #[must_use]
    pub fn clock(&mut self) -> ClockHandle<'_> {
        ClockHandle { host: self.host }
    }

    #[must_use]
    pub fn telemetry(&mut self) -> TelemetryHandle<'_> {
        TelemetryHandle { host: self.host }
    }
}

/// Typed handle for `aspen:fabric/dataspace@1.0.0`.
pub struct DataspaceHandle<'a> {
    host: &'a mut dyn FabricHost,
}

impl DataspaceHandle<'_> {
    /// Assert a typed canonical Preserves fact and return its validated `ContentRef`.
    pub fn assert_fact<T: PreservesCodec>(
        &mut self,
        assertion: &T,
    ) -> Result<molten_preserves_core::identity::ContentRef, crate::fault::ClientError> {
        let bytes = assertion.to_canonical_bytes();
        self.assert_raw(&bytes)
    }

    /// Assert already-canonical packed Preserves bytes and return the host `ContentRef`.
    pub fn assert_raw(
        &mut self,
        canonical_bytes: &[u8],
    ) -> Result<molten_preserves_core::identity::ContentRef, crate::fault::ClientError> {
        let raw_ref = self.host.dataspace_assert_fact(canonical_bytes)?;
        molten_preserves_core::identity::ContentRef::parse(&raw_ref)
            .map_err(crate::fault::ClientError::InvalidContentRef)
    }

    /// Retract a previously asserted fact by `ContentRef`.
    pub fn retract_fact(
        &mut self,
        assertion_ref: &molten_preserves_core::identity::ContentRef,
    ) -> Result<(), crate::fault::ClientError> {
        self.host.dataspace_retract_fact(assertion_ref.as_str())?;
        Ok(())
    }

    /// Query matching canonical facts up to `max_matches` (clamped to `MAX_QUERY_MATCHES`).
    pub fn query_facts<P: PreservesCodec, R: PreservesCodec>(
        &mut self,
        pattern: &P,
        max_matches: u32,
    ) -> Result<alloc::vec::Vec<R>, crate::fault::ClientError> {
        let bounded = max_matches.min(crate::bridge::MAX_QUERY_MATCHES);
        let pattern_bytes = pattern.to_canonical_bytes();
        let raw_matches = self.host.dataspace_query_facts(&pattern_bytes, bounded)?;
        let mut decoded = alloc::vec::Vec::with_capacity(raw_matches.len());
        for raw in raw_matches {
            decoded.push(R::from_canonical_bytes(&raw)?);
        }
        Ok(decoded)
    }
}

/// Typed handle for `aspen:fabric/actor@1.0.0`.
pub struct ActorHandle<'a> {
    host: &'a mut dyn FabricHost,
}

impl ActorHandle<'_> {
    /// Send a one-way canonical message to `target` and return the envelope `ContentRef`.
    pub fn send<T: PreservesCodec>(
        &mut self,
        target: &str,
        message: &T,
    ) -> Result<molten_preserves_core::identity::ContentRef, crate::fault::ClientError> {
        let bytes = message.to_canonical_bytes();
        let raw_ref = self.host.actor_send(target, &bytes)?;
        molten_preserves_core::identity::ContentRef::parse(&raw_ref)
            .map_err(crate::fault::ClientError::InvalidContentRef)
    }

    /// Invoke `target` with a finite `timeout_ms` deadline and decode its canonical reply.
    pub fn call<Req: PreservesCodec, Resp: PreservesCodec>(
        &mut self,
        target: &str,
        request: &Req,
        timeout_ms: u64,
    ) -> Result<Resp, crate::fault::ClientError> {
        let bytes = request.to_canonical_bytes();
        let reply_bytes = self.host.actor_call(target, &bytes, timeout_ms)?;
        Resp::from_canonical_bytes(&reply_bytes).map_err(crate::fault::ClientError::Codec)
    }

    /// Return the caller's canonical actor identifier.
    pub fn self_id(&mut self) -> Result<alloc::string::String, crate::fault::ClientError> {
        self.host.actor_self_id().map_err(crate::fault::ClientError::Host)
    }
}

/// Typed handle for `aspen:fabric/state@1.0.0`.
pub struct StateStore<'a> {
    host: &'a mut dyn FabricHost,
}

impl StateStore<'_> {
    /// Read a typed canonical value by key, returning `Ok(None)` when absent.
    pub fn get<T: PreservesCodec>(&mut self, key: &str) -> Result<Option<T>, crate::fault::ClientError> {
        let Some(bytes) = self.host.state_get(key)? else {
            return Ok(None);
        };
        T::from_canonical_bytes(&bytes).map(Some).map_err(crate::fault::ClientError::Codec)
    }

    /// Write a typed canonical value by key and return the updated state `ContentRef`.
    pub fn put<T: PreservesCodec>(
        &mut self,
        key: &str,
        value: &T,
    ) -> Result<molten_preserves_core::identity::ContentRef, crate::fault::ClientError> {
        let bytes = value.to_canonical_bytes();
        let raw_ref = self.host.state_put(key, &bytes)?;
        molten_preserves_core::identity::ContentRef::parse(&raw_ref)
            .map_err(crate::fault::ClientError::InvalidContentRef)
    }

    /// Delete `key`, returning `true` if a prior entry was removed.
    pub fn delete(&mut self, key: &str) -> Result<bool, crate::fault::ClientError> {
        self.host.state_delete(key).map_err(crate::fault::ClientError::Host)
    }

    /// Return the canonical BLAKE3 root reference of the current state checkpoint.
    pub fn checkpoint_root(
        &mut self,
    ) -> Result<molten_preserves_core::identity::ContentRef, crate::fault::ClientError> {
        let raw_ref = self.host.state_checkpoint_root()?;
        molten_preserves_core::identity::ContentRef::parse(&raw_ref)
            .map_err(crate::fault::ClientError::InvalidContentRef)
    }
}

/// Typed handle for `aspen:fabric/blob@1.0.0`.
pub struct BlobHandle<'a> {
    host: &'a mut dyn FabricHost,
}

impl BlobHandle<'_> {
    /// Fetch immutable blob bytes by `ContentRef`.
    pub fn get(
        &mut self,
        object_ref: &molten_preserves_core::identity::ContentRef,
    ) -> Result<alloc::vec::Vec<u8>, crate::fault::ClientError> {
        self.host.blob_get(object_ref.as_str()).map_err(crate::fault::ClientError::Host)
    }

    /// Store immutable blob bytes and return their validated `ContentRef`.
    pub fn put(
        &mut self,
        bytes: &[u8],
    ) -> Result<molten_preserves_core::identity::ContentRef, crate::fault::ClientError> {
        let raw_ref = self.host.blob_put(bytes)?;
        molten_preserves_core::identity::ContentRef::parse(&raw_ref)
            .map_err(crate::fault::ClientError::InvalidContentRef)
    }

    /// Check whether the durable blob store holds `object_ref`.
    pub fn has(
        &mut self,
        object_ref: &molten_preserves_core::identity::ContentRef,
    ) -> Result<bool, crate::fault::ClientError> {
        self.host.blob_has(object_ref.as_str()).map_err(crate::fault::ClientError::Host)
    }
}

/// Typed handle for `aspen:fabric/time@1.0.0`.
pub struct ClockHandle<'a> {
    host: &'a mut dyn FabricHost,
}

impl ClockHandle<'_> {
    /// Return the current deterministic logical timestamp in milliseconds.
    pub fn logical_now(&mut self) -> Result<u64, crate::fault::ClientError> {
        self.host.time_logical_now().map_err(crate::fault::ClientError::Host)
    }

    /// Schedule a deterministic logical timer firing after `delay_ms` with a canonical payload.
    pub fn schedule_timer<T: PreservesCodec>(
        &mut self,
        delay_ms: u64,
        payload: &T,
    ) -> Result<molten_preserves_core::identity::ContentRef, crate::fault::ClientError> {
        let bytes = payload.to_canonical_bytes();
        let raw_ref = self.host.time_schedule_timer(delay_ms, &bytes)?;
        molten_preserves_core::identity::ContentRef::parse(&raw_ref)
            .map_err(crate::fault::ClientError::InvalidContentRef)
    }

    /// Cancel a previously scheduled timer by `ContentRef`.
    pub fn cancel_timer(
        &mut self,
        timer_ref: &molten_preserves_core::identity::ContentRef,
    ) -> Result<bool, crate::fault::ClientError> {
        self.host.time_cancel_timer(timer_ref.as_str()).map_err(crate::fault::ClientError::Host)
    }
}

/// Typed handle for `aspen:fabric/telemetry@1.0.0`.
pub struct TelemetryHandle<'a> {
    host: &'a mut dyn FabricHost,
}

impl TelemetryHandle<'_> {
    /// Emit a bounded, diagnostic-only telemetry event with canonical Preserves attributes.
    pub fn emit<T: PreservesCodec>(
        &mut self,
        event_name: &str,
        attributes: &T,
    ) -> Result<(), crate::fault::ClientError> {
        let bytes = attributes.to_canonical_bytes();
        self.host.telemetry_emit(event_name, &bytes)?;
        Ok(())
    }
}
