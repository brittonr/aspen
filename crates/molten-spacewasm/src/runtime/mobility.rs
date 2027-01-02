//! Cross-ISA actor mobility snapshot capture and fail-closed restore for [`WasmtimeEffectHost`].

use crate::guest_sdk::EffectBackend;

/// Explicit snapshot restoration specification for [`WasmtimeEffectHost::restore_from_snapshot`].
#[derive(Clone, Copy, Debug)]
pub struct RestoreSpec<'a> {
    pub target_arch: super::PortableArch,
    pub wasm_bytes: &'a [u8],
    pub snapshot: &'a super::PortableActorSnapshotV1,
    pub allowed_capabilities: &'a [crate::guest_sdk::EffectCapability],
    pub limits: super::WasmtimeHostLimits,
}

impl<B: EffectBackend + 'static> super::WasmtimeEffectHost<B> {
    /// Captures an architecture-neutral [`PortableActorSnapshotV1`] sealed with BLAKE3 digests.
    pub fn snapshot(&mut self) -> Result<super::PortableActorSnapshotV1, super::WasmtimeHostError> {
        let memory = self
            .instance
            .get_memory(&mut self.store, "memory")
            .ok_or(super::WasmtimeHostError::MissingMemoryExport)?;
        let pages = u32::try_from(memory.size(&self.store))
            .map_err(|_| super::WasmtimeHostError::InvalidSnapshot("linear memory pages exceed u32".into()))?;
        if pages == 0 || pages > self.limits.max_memory_pages {
            return Err(super::WasmtimeHostError::MemoryPagesExceeded {
                observed: pages,
                max_pages: self.limits.max_memory_pages,
            });
        }
        let linear_memory = memory.data(&self.store).to_vec();
        let linear_memory_blake3 = molten_preserves_shell::content_ref_from_bytes(&linear_memory);

        let global_names: Vec<String> = self
            .module
            .exports()
            .filter_map(|exp| matches!(exp.ty(), wasmtime::ExternType::Global(_)).then(|| exp.name().to_string()))
            .collect();
        let mut globals_canonical = Vec::with_capacity(global_names.len());
        for name in global_names {
            if let Some(global) = self.instance.get_global(&mut self.store, &name) {
                let is_mutable = matches!(global.ty(&self.store).mutability(), wasmtime::Mutability::Var);
                let raw_val = global.get(&mut self.store);
                let value = super::CanonicalGlobalValue::from_wasmtime_val(raw_val)?;
                globals_canonical.push(super::CanonicalGlobalEntry {
                    name,
                    mutable: is_mutable,
                    value,
                });
            }
        }
        globals_canonical.sort_by(|a, b| a.name.cmp(&b.name));

        let mut snapshot = super::PortableActorSnapshotV1 {
            schema: super::PORTABLE_SNAPSHOT_SCHEMA_V1.to_string(),
            actor_id: self.actor_id.clone(),
            source_arch: self.host_arch,
            module_blake3: self.module_blake3.clone(),
            linear_memory_pages: pages,
            linear_memory,
            linear_memory_blake3,
            globals_canonical,
            committed_seq: self.committed_seq,
            idempotency_keys: self.idempotency_keys.clone(),
            snapshot_digest: String::new(),
        };
        snapshot.snapshot_digest = snapshot.compute_digest();
        snapshot.verify(Some(&self.module_blake3), self.limits.max_memory_pages)?;
        debug_assert_eq!(snapshot.linear_memory_pages, pages);
        debug_assert!(!snapshot.snapshot_digest.is_empty());
        Ok(snapshot)
    }

    /// Verifies `snapshot` fail-closed and restores it into a brand-new Wasmtime 49
    /// [`wasmtime::Engine`] and [`wasmtime::Store`] tagged with `target_arch`.
    pub fn restore_from_snapshot(spec: RestoreSpec<'_>, backend: B) -> Result<Self, super::WasmtimeHostError> {
        let RestoreSpec {
            target_arch,
            wasm_bytes,
            snapshot,
            allowed_capabilities,
            limits,
        } = spec;
        limits.validate()?;
        let module_blake3 = molten_preserves_shell::content_ref_from_bytes(wasm_bytes);
        snapshot.verify(Some(&module_blake3), limits.max_memory_pages)?;

        let mut host = Self::new(
            super::ActorInstanceSpec {
                actor_id: &snapshot.actor_id,
                host_arch: target_arch,
                wasm_bytes,
                allowed_capabilities,
                limits,
            },
            backend,
        )?;
        host.restore_linear_memory(snapshot)?;
        host.restore_globals(snapshot)?;
        host.committed_seq = snapshot.committed_seq;
        host.idempotency_keys = snapshot.idempotency_keys.clone();
        debug_assert_eq!(host.module_blake3, module_blake3);
        debug_assert_eq!(host.committed_seq, snapshot.committed_seq);
        Ok(host)
    }

    fn restore_linear_memory(
        &mut self,
        snapshot: &super::PortableActorSnapshotV1,
    ) -> Result<(), super::WasmtimeHostError> {
        let memory = self
            .instance
            .get_memory(&mut self.store, "memory")
            .ok_or(super::WasmtimeHostError::MissingMemoryExport)?;
        let current_pages = u32::try_from(memory.size(&self.store))
            .map_err(|_| super::WasmtimeHostError::InvalidSnapshot("instance pages exceed u32".into()))?;
        if current_pages > snapshot.linear_memory_pages {
            return Err(super::WasmtimeHostError::MemorySizeMismatch {
                instance_pages: current_pages,
                snapshot_pages: snapshot.linear_memory_pages,
            });
        }
        if current_pages < snapshot.linear_memory_pages {
            let delta = u64::from(snapshot.linear_memory_pages.saturating_sub(current_pages));
            memory
                .grow(&mut self.store, delta)
                .map_err(|e| super::WasmtimeHostError::MemoryOutOfBounds(e.to_string()))?;
        }
        let target_mem = memory.data_mut(&mut self.store);
        if target_mem.len() != snapshot.linear_memory.len() {
            return Err(super::WasmtimeHostError::InvalidSnapshot(format!(
                "restored linear memory size {} != snapshot size {}",
                target_mem.len(),
                snapshot.linear_memory.len()
            )));
        }
        target_mem.copy_from_slice(&snapshot.linear_memory);
        debug_assert_eq!(target_mem.len(), snapshot.linear_memory.len());
        debug_assert!(current_pages <= snapshot.linear_memory_pages);
        Ok(())
    }

    fn restore_globals(&mut self, snapshot: &super::PortableActorSnapshotV1) -> Result<(), super::WasmtimeHostError> {
        let exported_global_count =
            self.module.exports().filter(|exp| matches!(exp.ty(), wasmtime::ExternType::Global(_))).count();
        if snapshot.globals_canonical.len() != exported_global_count {
            return Err(super::WasmtimeHostError::GlobalRestoreFailed {
                name: "<exported-globals>".into(),
                detail: format!(
                    "snapshot global count {} != module exported global count {exported_global_count}",
                    snapshot.globals_canonical.len()
                ),
            });
        }

        for entry in &snapshot.globals_canonical {
            self.restore_single_global(entry)?;
        }
        Ok(())
    }

    fn restore_single_global(&mut self, entry: &super::CanonicalGlobalEntry) -> Result<(), super::WasmtimeHostError> {
        let Some(global) = self.instance.get_global(&mut self.store, &entry.name) else {
            return Err(super::WasmtimeHostError::GlobalRestoreFailed {
                name: entry.name.clone(),
                detail: "missing exported global in target module".into(),
            });
        };
        let is_target_mutable = matches!(global.ty(&self.store).mutability(), wasmtime::Mutability::Var);
        if is_target_mutable != entry.mutable {
            return Err(super::WasmtimeHostError::GlobalRestoreFailed {
                name: entry.name.clone(),
                detail: "mutability mismatch between snapshot and target module".into(),
            });
        }
        if entry.mutable {
            global.set(&mut self.store, entry.value.to_wasmtime_val()).map_err(|e| {
                super::WasmtimeHostError::GlobalRestoreFailed {
                    name: entry.name.clone(),
                    detail: e.to_string(),
                }
            })?;
        } else {
            let current_val = super::CanonicalGlobalValue::from_wasmtime_val(global.get(&mut self.store))?;
            if current_val != entry.value {
                return Err(super::WasmtimeHostError::GlobalRestoreFailed {
                    name: entry.name.clone(),
                    detail: "immutable global value mismatch".into(),
                });
            }
        }
        debug_assert_eq!(is_target_mutable, entry.mutable);
        debug_assert!(!entry.name.is_empty());
        Ok(())
    }
}
