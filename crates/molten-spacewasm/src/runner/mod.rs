mod exec;
mod state;
mod terminal;
#[cfg(test)]
mod tests;

#[derive(Clone, Copy)]
#[octet::sealed_enum]
pub(super) enum Phase {
    Allocate,
    Run,
    FreeInput,
    FreeOutput,
}

pub struct Start {
    pub plan: super::admission::Plan,
    pub binding: super::continuation::Binding,
    pub current: std::rc::Rc<dyn super::continuation::CurrentAdmission>,
    pub host: std::rc::Rc<dyn super::host::HostPort>,
    pub input: Vec<u8>,
    pub logical_turn: u64,
}

pub struct Engine {
    pub(super) machine: Option<super::vm::Machine>,
    pub(super) store: ::spacewasm::Store,
    pub(super) code: ::spacewasm::Vec<::spacewasm::Box<::spacewasm::TextPage>>,
    pub(super) shared: std::rc::Rc<super::host::Shared>,
    pub(super) plan: super::admission::Plan,
    pub(super) binding: super::continuation::Binding,
    pub(super) binding_ref: String,
    pub(super) phase: Phase,
    pub(super) input: Vec<u8>,
    pub(super) output: super::receipt::Output,
    pub(super) input_ptr: u32,
    pub(super) output_ptr: u32,
    pub(super) fuel: u64,
    pub(super) created: u64,
    pub(super) last_turn: u64,
    pub(super) terminal: bool,
    pub(super) events: Vec<super::receipt::Event>,
    pub(super) budget: super::allocation::Budget,
}

fn validate_start_binding(bytes: &[u8], start: &Start) -> Result<String, super::continuation::Failure> {
    start.plan.profile.validate().map_err(super::continuation::Failure::Denied)?;
    let binding_ref = start.binding.identity().map_err(super::continuation::Failure::Harness)?;
    let limits = &start.plan.profile.limits;
    if start.input.len() as u64 > limits.input_bytes {
        return Err(super::continuation::Failure::Memory);
    }
    let input = molten_preserves_shell::parse_canonical_bytes(&start.input)
        .map_err(|_| super::continuation::Failure::InvalidOutput)?;
    let input_ref = molten_preserves_shell::canonical_hash(&input)
        .map_err(|e| super::continuation::Failure::Harness(e.to_string()))?;
    let is_plan_refs_match = start.binding.artifact == start.plan.artifact_ref
        && start.binding.profile == start.plan.profile_ref
        && start.binding.authority == start.plan.authority_ref;
    let is_plan_actor_match = start.binding.resource == start.plan.resource_ref
        && start.binding.actor == start.plan.actor
        && start.binding.generation == start.plan.generation;
    let is_input_match = input_ref == start.plan.input_ref() && start.binding.input == input_ref;
    if !is_plan_refs_match || !is_plan_actor_match || !is_input_match {
        return Err(super::continuation::Failure::Denied("execution binding mismatch".into()));
    }
    if start.current.current().map_err(super::continuation::Failure::Denied)? != start.binding {
        return Err(super::continuation::Failure::Denied("execution binding mismatch".into()));
    }
    super::inspection::inspect(bytes, &start.plan.profile).map_err(super::continuation::Failure::Denied)?;
    if molten_preserves_shell::content_ref_from_bytes(bytes) != start.plan.artifact_ref {
        return Err(super::continuation::Failure::Denied("artifact changed after admission".into()));
    }
    debug_assert_eq!(start.binding.artifact, start.plan.artifact_ref);
    debug_assert!(!binding_ref.is_empty());
    Ok(binding_ref)
}

fn compile_streamed_module(
    bytes: &[u8],
    memory_pages: u32,
    ir_bytes: u64,
    store: &mut ::spacewasm::Store,
) -> Result<::spacewasm::Vec<::spacewasm::Box<::spacewasm::TextPage>>, super::continuation::Failure> {
    let mut builder = ::spacewasm::CodeBuilder::<128>::new();
    let memory_bytes = u64::from(memory_pages)
        .checked_mul(65536)
        .ok_or_else(|| super::continuation::Failure::Allocation("guest-memory-limit-overflow".into()))?;
    let allocator = ::spacewasm::Rc::new(super::allocation::GuestAllocator::new(memory_bytes))
        .map_err(|e| super::continuation::Failure::Allocation(format!("{e:?}")))?
        .into_wasm_memory_allocator();
    let mut stream = super::stream::BorrowedStream::new(bytes, 1024)
        .map_err(|e| super::continuation::Failure::Allocation(format!("{e:?}")))?;
    let module = ::spacewasm::Module::new::<128, 128, 1024>(
        "molten-pilot",
        &mut stream,
        store,
        &mut builder,
        allocator,
        ::spacewasm::CompilerOptions {
            allow_memory_grow: false,
        },
    )
    .map_err(super::vm::decode_failure)?;
    let (code, _) = builder.finish().map_err(|e| super::continuation::Failure::Allocation(format!("{e:?}")))?;
    if (code.len() as u64).saturating_mul(512) > ir_bytes {
        return Err(super::continuation::Failure::Denied("IR bound".into()));
    }
    store.push_module(module);
    drop(stream);
    debug_assert!((code.len() as u64).saturating_mul(512) <= ir_bytes);
    debug_assert!(!store.modules().is_empty());
    Ok(code)
}

impl Engine {
    // r[impl molten.spacewasm_core.execution]
    pub fn start(bytes: &[u8], start: Start) -> Result<Self, super::continuation::Failure> {
        let binding_ref = validate_start_binding(bytes, &start)?;
        let limits = &start.plan.profile.limits;
        let budget = super::allocation::Budget::enter(limits.allocation_bytes)
            .map_err(|e| super::continuation::Failure::Allocation(format!("{e:?}")))?;
        budget
            .limit_ir(limits.ir_bytes)
            .map_err(|_| super::continuation::Failure::Allocation("IR-allocation-bound".into()))?;
        let hostcall_bytes = usize::try_from(limits.hostcall_bytes)
            .map_err(|_| super::continuation::Failure::Allocation("hostcall-limit-overflow".into()))?;
        let shared = std::rc::Rc::new(super::host::Shared {
            binding: start.binding.clone(),
            current: start.current,
            port: start.host,
            max_hostcall_bytes: hostcall_bytes,
            calls: std::cell::RefCell::new(Vec::new()),
            failure: std::cell::RefCell::new(None),
            pending: std::cell::Cell::new(None),
        });
        let host = super::host::module(&start.plan.hostcalls, shared.clone())
            .map_err(super::continuation::Failure::Allocation)?;
        let mut store = ::spacewasm::Store::new(1, [host])
            .map_err(|e| super::continuation::Failure::Allocation(format!("{e:?}")))?;
        let code = compile_streamed_module(bytes, limits.memory_pages, limits.ir_bytes, &mut store)?;
        let stack_bytes = usize::try_from(limits.stack_bytes)
            .map_err(|_| super::continuation::Failure::Allocation("stack-limit-overflow".into()))?;
        let mut state = store
            .allocate(stack_bytes / 4)
            .map_err(|e| super::continuation::Failure::Allocation(format!("{e:?}")))?;
        let input_len = i32::try_from(start.input.len()).map_err(|_| super::continuation::Failure::Memory)?;
        super::vm::invoke(&mut state, "molten_alloc", &[::spacewasm::Value::I32(input_len)], stack_bytes)
            .map_err(super::continuation::Failure::Denied)?;
        let machine = Some(super::vm::Machine::capture(state));
        let mut engine = Self {
            machine,
            store,
            code,
            shared,
            plan: start.plan,
            binding: start.binding,
            binding_ref,
            phase: Phase::Allocate,
            input: start.input,
            output: super::receipt::Output::Absent,
            input_ptr: 0,
            output_ptr: 0,
            fuel: 0,
            created: start.logical_turn,
            last_turn: start.logical_turn,
            terminal: false,
            events: Vec::new(),
            budget,
        };
        engine.event(LifecycleEvent {
            phase: "instantiation",
            detail: "exact-streamed-module",
        });
        debug_assert!(engine.machine.is_some());
        debug_assert_eq!(engine.events.len(), 1);
        Ok(engine)
    }

    pub(super) fn event(&mut self, event: LifecycleEvent<'_>) {
        self.record_event(super::receipt::EventKind::Lifecycle {
            phase: event.phase,
            detail: event.detail.into(),
        });
    }

    pub(super) fn record_event(&mut self, kind: super::receipt::EventKind) {
        let usage = self.budget.usage();
        let linear_bytes = if self.store.modules().is_empty() {
            0
        } else {
            u64::from(self.store.get_memory(::spacewasm::ModuleRef(0)).size()).saturating_mul(65536)
        };
        let resource = super::receipt::Resource {
            interpreter_bytes: usage.allocated as u64,
            interpreter_peak: usage.peak as u64,
            ir_bytes: usage.ir_allocated as u64,
            ir_peak: usage.ir_peak as u64,
            stack_bytes: if self.machine.is_some() {
                self.plan.profile.limits.stack_bytes
            } else {
                0
            },
            linear_bytes,
            instruction_bound: self.fuel,
        };
        let next_sequence = self.events.len() as u64;
        self.events.push(super::receipt::Event {
            kind,
            binding: self.binding_ref.clone(),
            sequence: next_sequence,
            resource,
        });
        debug_assert_eq!(self.events.last().map(|event| event.sequence), Some(next_sequence));
        debug_assert!(!self.binding_ref.is_empty());
    }

    pub fn resume(&mut self, context: &super::continuation::ResumeContext) -> super::continuation::Progress {
        if self.terminal {
            return super::continuation::Progress::ProofFailed(super::continuation::Failure::Harness(
                "terminal-continuation-reused".into(),
            ));
        }
        if !self.admit_turn(context) {
            return self.terminate(Some(super::continuation::Failure::Denied("stale continuation".into())));
        }
        let result = self.segment(context.logical_turn);
        match result {
            Ok(progress) => progress,
            Err(error) => self.terminate(Some(error)),
        }
    }

    // r[impl molten.spacewasm_core.resume]
    pub(super) fn admit_turn(&mut self, context: &super::continuation::ResumeContext) -> bool {
        let turn = context.logical_turn;
        let is_out_of_window =
            turn < self.last_turn || turn.saturating_sub(self.created) > self.plan.profile.limits.retention_turns;
        if is_out_of_window {
            return false;
        }
        let is_bindings_match = context.current.current().as_ref() == Ok(&self.binding)
            && self.shared.current.current().as_ref() == Ok(&self.binding);
        if !is_bindings_match {
            return false;
        }
        self.last_turn = turn;
        true
    }

    pub fn cleanup(mut self) -> Vec<super::receipt::Event> {
        self.release_guest();
        self.event(LifecycleEvent {
            phase: "cleanup",
            detail: "remaining-controller-drop-scheduled",
        });
        std::mem::take(&mut self.events)
    }
}

pub(super) struct LifecycleEvent<'a> {
    pub(super) phase: &'static str,
    pub(super) detail: &'a str,
}
