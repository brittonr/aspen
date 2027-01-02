//! Wasmtime 49 async execution and zero-adapter offline replay runtime for
//! `molten.wasm.component.fabric.v1` Mantle components.
// r[impl molten.wasm_component.admitted_fabric_effect_world]
// r[impl molten.system_extension.fabric_component_execution]

/// Live component execution input carrying a verified Mantle artifact and active host session.
pub struct LiveTurnInput<'a> {
    pub source: super::admission::ArtifactSource<'a>,
    pub tier: molten_wasm_policy_core::fabric::budget::Tier,
    pub input_bytes: &'a [u8],
    pub session: super::adapter::HostSession,
}

/// Zero-adapter offline replay input carrying a verified Mantle artifact and persisted effect log.
pub struct OfflineReplayInput<'a> {
    pub source: super::admission::ArtifactSource<'a>,
    pub tier: molten_wasm_policy_core::fabric::budget::Tier,
    pub input_bytes: &'a [u8],
    pub replay_session: super::replay::OfflineSession,
}

/// Verified canonical component output and execution accounting returned by a Fabric turn.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TurnOutput {
    pub component_ref: String,
    pub output_bytes: Vec<u8>,
    pub output_ref: String,
    pub fuel_remaining: u64,
    pub is_session_poisoned: bool,
}

/// Operated Wasmtime 49 engine hosting `molten.wasm.component.fabric.v1` components.
pub struct Executor {
    profile: molten_wasm_policy_core::fabric::profile::Runtime,
    engine: wasmtime::Engine,
}

impl Executor {
    pub fn build(
        profile: molten_wasm_policy_core::fabric::profile::Runtime,
    ) -> molten_wasm_policy_core::fabric::Result<Self> {
        let engine = super::profile::build_wasmtime_engine(&profile)?;
        Ok(Self { profile, engine })
    }

    pub const fn profile(&self) -> &molten_wasm_policy_core::fabric::profile::Runtime {
        &self.profile
    }

    /// Executes one live `molten.wasm.component.fabric.v1` component turn with fuel, epoch,
    /// memory, and independent host-future cancellation bounds.
    pub async fn execute_live(&self, input: LiveTurnInput<'_>) -> molten_wasm_policy_core::fabric::Result<TurnOutput> {
        let limits = input.tier.limits();
        limits.validate()?;
        let admitted = super::admission::admit_artifact(&self.profile, input.source)?;
        if admitted.memory_bytes > limits.max_memory_bytes {
            return Err(molten_wasm_policy_core::fabric::Denial::new(
                molten_wasm_policy_core::fabric::DenialClass::MemoryBudgetExceeded,
                "component static memory exceeds selected tier memory budget",
            ));
        }
        let _input_ref = molten_wasm_policy_core::fabric::session::replay::validate_canonical_output(
            input.input_bytes,
            limits.max_single_hostcall_bytes,
        )?;
        let default_timeout_ms = limits.host_future_deadline_ms;
        let state = super::linker::StoreState {
            limits: build_store_limits(&self.profile, limits)?,
            mode: super::linker::ExecutionMode::Live {
                session: input.session,
                next_sequence: 0,
                default_timeout_ms,
            },
            last_denial: None,
        };
        let bytes = source_bytes(input.source)?;
        self.run_component(admitted, bytes, input.input_bytes, limits, state).await
    }

    /// Replays a `molten.wasm.component.fabric.v1` component turn offline with zero live adapters
    /// and zero authority grants, halting at the exact first divergence.
    pub async fn execute_offline_replay(
        &self,
        input: OfflineReplayInput<'_>,
    ) -> molten_wasm_policy_core::fabric::Result<TurnOutput> {
        let limits = input.tier.limits();
        limits.validate()?;
        let env = input.replay_session.environment();
        if env.live_adapter_count != 0 || env.authority_grant_count != 0 {
            return Err(molten_wasm_policy_core::fabric::Denial::new(
                molten_wasm_policy_core::fabric::DenialClass::ReplayEnvironmentUnsafe,
                "offline replay requires 0 live adapters and 0 authority grants",
            ));
        }
        let admitted = super::admission::admit_artifact(&self.profile, input.source)?;
        let _input_ref = molten_wasm_policy_core::fabric::session::replay::validate_canonical_output(
            input.input_bytes,
            limits.max_single_hostcall_bytes,
        )?;
        let state = super::linker::StoreState {
            limits: build_store_limits(&self.profile, limits)?,
            mode: super::linker::ExecutionMode::OfflineReplay {
                replay: input.replay_session,
                next_sequence: 0,
            },
            last_denial: None,
        };
        let bytes = source_bytes(input.source)?;
        self.run_component(admitted, bytes, input.input_bytes, limits, state).await
    }

    async fn run_component(
        &self,
        admitted: super::admission::AdmittedArtifact,
        component_bytes: &[u8],
        input_bytes: &[u8],
        limits: molten_wasm_policy_core::fabric::budget::Limits,
        state: super::linker::StoreState,
    ) -> molten_wasm_policy_core::fabric::Result<TurnOutput> {
        let component = wasmtime::component::Component::new(&self.engine, component_bytes).map_err(|error| {
            molten_wasm_policy_core::fabric::Denial::new(
                molten_wasm_policy_core::fabric::DenialClass::InvalidImportSurface,
                format!("wasmtime 49 component compilation failed: {error}"),
            )
        })?;
        let mut linker = wasmtime::component::Linker::new(&self.engine);
        super::linker::bind_admitted_imports(&mut linker, &admitted.imports)?;
        let mut store = wasmtime::Store::new(&self.engine, state);
        store.limiter(|data| &mut data.limits);
        store.set_fuel(limits.max_fuel).map_err(|error| {
            molten_wasm_policy_core::fabric::Denial::new(
                molten_wasm_policy_core::fabric::DenialClass::InvalidBudget,
                format!("failed to set store fuel: {error}"),
            )
        })?;
        store.set_epoch_deadline(limits.epoch_deadline_ticks);
        let max_ticks = limits.epoch_deadline_ticks.saturating_add(16);
        let _epoch_guard = EpochTickerGuard::spawn(self.engine.clone(), EpochTickConfig {
            interval_ms: limits.epoch_tick_interval_ms,
            max_ticks,
        });
        let instance = linker.instantiate_async(&mut store, &component).await.map_err(|error| {
            molten_wasm_policy_core::fabric::Denial::new(
                molten_wasm_policy_core::fabric::DenialClass::InvalidImportSurface,
                format!("wasmtime 49 component instantiation failed: {error}"),
            )
        })?;
        let invoke = instance.get_typed_func::<(Vec<u8>,), (Result<Vec<u8>, String>,)>(&mut store, "invoke").map_err(
            |error| {
                molten_wasm_policy_core::fabric::Denial::new(
                    molten_wasm_policy_core::fabric::DenialClass::InvalidImportSurface,
                    format!("component missing canonical invoke export: {error}"),
                )
            },
        )?;
        let (guest_result,) = invoke
            .call_async(&mut store, (input_bytes.to_vec(),))
            .await
            .map_err(|error| classify_trap(&store, error))?;
        if let Some(denial) = store.data().last_denial.clone() {
            return Err(denial);
        }
        let output_bytes = guest_result.map_err(|guest_error| {
            molten_wasm_policy_core::fabric::Denial::new(
                molten_wasm_policy_core::fabric::DenialClass::InvalidImportSurface,
                format!("guest invoke returned explicit error: {guest_error}"),
            )
        })?;
        let output_ref = molten_wasm_policy_core::fabric::session::replay::validate_canonical_output(
            &output_bytes,
            self.profile.base_resources.max_result_bytes,
        )?;
        let is_session_poisoned = match &store.data().mode {
            super::linker::ExecutionMode::Live { session, .. } => session.is_poisoned(),
            super::linker::ExecutionMode::OfflineReplay { replay, .. } => {
                replay.verify_complete()?;
                false
            }
        };
        let fuel_remaining = store.get_fuel().unwrap_or(0);
        Ok(TurnOutput {
            component_ref: admitted.component_ref,
            output_bytes,
            output_ref,
            fuel_remaining,
            is_session_poisoned,
        })
    }
}

fn build_store_limits(
    profile: &molten_wasm_policy_core::fabric::profile::Runtime,
    limits: molten_wasm_policy_core::fabric::budget::Limits,
) -> molten_wasm_policy_core::fabric::Result<wasmtime::StoreLimits> {
    let mem_bytes = usize::try_from(limits.max_memory_bytes).map_err(|_| budget_denial("max_memory_bytes"))?;
    let table_elems =
        usize::try_from(profile.base_resources.max_table_elements).map_err(|_| budget_denial("max_table_elements"))?;
    let instances =
        usize::try_from(profile.base_resources.max_instances).map_err(|_| budget_denial("max_instances"))?;
    let tables = usize::try_from(profile.base_resources.max_tables).map_err(|_| budget_denial("max_tables"))?;
    let memories = usize::try_from(profile.base_resources.max_memories).map_err(|_| budget_denial("max_memories"))?;
    Ok(wasmtime::StoreLimitsBuilder::new()
        .memory_size(mem_bytes)
        .table_elements(table_elems)
        .instances(instances)
        .tables(tables)
        .memories(memories)
        .build())
}

fn source_bytes<'a>(source: super::admission::ArtifactSource<'a>) -> molten_wasm_policy_core::fabric::Result<&'a [u8]> {
    match source {
        super::admission::ArtifactSource::Mantle { component_bytes, .. } => Ok(component_bytes),
        super::admission::ArtifactSource::LooseBytes { component_bytes: _ } => {
            Err(molten_wasm_policy_core::fabric::Denial::new(
                molten_wasm_policy_core::fabric::DenialClass::InvalidEvidenceRef,
                "loose non-Mantle component bytes are denied",
            ))
        }
    }
}

fn classify_trap(
    store: &wasmtime::Store<super::linker::StoreState>,
    error: wasmtime::Error,
) -> molten_wasm_policy_core::fabric::Denial {
    if let Some(denial) = store.data().last_denial.clone() {
        return denial;
    }
    if store.get_fuel().ok() == Some(0) {
        return molten_wasm_policy_core::fabric::Denial::new(
            molten_wasm_policy_core::fabric::DenialClass::FuelExhausted,
            format!("guest exhausted fuel budget: {error}"),
        );
    }
    molten_wasm_policy_core::fabric::Denial::new(
        molten_wasm_policy_core::fabric::DenialClass::HostDeadlineExceeded,
        format!("guest execution trapped or exceeded deadline: {error}"),
    )
}

fn budget_denial(field: &str) -> molten_wasm_policy_core::fabric::Denial {
    molten_wasm_policy_core::fabric::Denial::new(
        molten_wasm_policy_core::fabric::DenialClass::InvalidBudget,
        format!("budget field {field} exceeds host platform range"),
    )
}

struct EpochTickConfig {
    interval_ms: u64,
    max_ticks: u64,
}

struct EpochTickerGuard {
    handle: tokio::task::JoinHandle<()>,
}

impl EpochTickerGuard {
    fn spawn(engine: wasmtime::Engine, config: EpochTickConfig) -> Self {
        let interval = std::time::Duration::from_millis(config.interval_ms.max(1));
        let handle = tokio::spawn(async move {
            let mut ticker = tokio::time::interval(interval);
            for _ in 0..config.max_ticks {
                ticker.tick().await;
                engine.increment_epoch();
            }
        });
        Self { handle }
    }
}

impl Drop for EpochTickerGuard {
    fn drop(&mut self) {
        self.handle.abort();
    }
}
