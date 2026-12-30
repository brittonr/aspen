mod state;
mod terminal;
#[cfg(test)]
mod tests;

#[derive(Clone, Copy)]
enum Phase {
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
    machine: Option<super::machine::Machine>,
    store: ::spacewasm::Store,
    code: ::spacewasm::Vec<::spacewasm::Box<::spacewasm::TextPage>>,
    shared: std::rc::Rc<super::host::Shared>,
    plan: super::admission::Plan,
    binding: super::continuation::Binding,
    binding_ref: String,
    phase: Phase,
    input: Vec<u8>,
    output: super::receipt::Output,
    input_ptr: u32,
    output_ptr: u32,
    fuel: u64,
    created: u64,
    last_turn: u64,
    terminal: bool,
    events: Vec<super::receipt::Event>,
    budget: super::allocation::Budget,
}

impl Engine {
    // r[impl molten.spacewasm_core.execution]
    pub fn start(bytes: &[u8], start: Start) -> Result<Self, super::continuation::Failure> {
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
        if start.binding.artifact != start.plan.artifact_ref
            || start.binding.profile != start.plan.profile_ref
            || start.binding.authority != start.plan.authority_ref
            || start.binding.resource != start.plan.resource_ref
            || start.binding.actor != start.plan.actor
            || start.binding.generation != start.plan.generation
            || input_ref != start.plan.input_ref()
            || start.binding.input != input_ref
            || start.current.current().map_err(super::continuation::Failure::Denied)? != start.binding
        {
            return Err(super::continuation::Failure::Denied("execution binding mismatch".into()));
        }
        super::inspection::inspect(bytes, &start.plan.profile).map_err(super::continuation::Failure::Denied)?;
        if molten_preserves_shell::content_ref_from_bytes(bytes) != start.plan.artifact_ref {
            return Err(super::continuation::Failure::Denied("artifact changed after admission".into()));
        }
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
            limit: hostcall_bytes,
            calls: std::cell::RefCell::new(Vec::new()),
            failure: std::cell::RefCell::new(None),
            pending: std::cell::Cell::new(None),
        });
        let host = super::host::module(&start.plan.hostcalls, shared.clone())
            .map_err(super::continuation::Failure::Allocation)?;
        let mut store = ::spacewasm::Store::new(1, [host])
            .map_err(|e| super::continuation::Failure::Allocation(format!("{e:?}")))?;
        let mut builder = ::spacewasm::CodeBuilder::<128>::new();
        let memory_bytes = u64::from(limits.memory_pages)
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
            &mut store,
            &mut builder,
            allocator,
            ::spacewasm::CompilerOptions {
                allow_memory_grow: false,
            },
        )
        .map_err(super::machine::decode_failure)?;
        let (code, _) = builder.finish().map_err(|e| super::continuation::Failure::Allocation(format!("{e:?}")))?;
        if code.len() as u64 * 512 > limits.ir_bytes {
            return Err(super::continuation::Failure::Denied("IR bound".into()));
        }
        store.push_module(module);
        let stack_bytes = usize::try_from(limits.stack_bytes)
            .map_err(|_| super::continuation::Failure::Allocation("stack-limit-overflow".into()))?;
        let mut state = store
            .allocate(stack_bytes / 4)
            .map_err(|e| super::continuation::Failure::Allocation(format!("{e:?}")))?;
        super::machine::invoke(
            &mut state,
            "molten_alloc",
            &[::spacewasm::Value::I32(start.input.len() as i32)],
            stack_bytes,
        )
        .map_err(super::continuation::Failure::Denied)?;
        let machine = Some(super::machine::Machine::capture(state));
        drop(stream);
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
        engine.event("instantiation", "exact-streamed-module");
        Ok(engine)
    }

    fn event(&mut self, phase: &'static str, detail: &str) {
        self.record_event(super::receipt::EventKind::Lifecycle {
            phase,
            detail: detail.into(),
        });
    }

    fn record_event(&mut self, kind: super::receipt::EventKind) {
        let usage = self.budget.usage();
        let linear_bytes = if self.store.modules().is_empty() {
            0
        } else {
            u64::from(self.store.get_memory(::spacewasm::ModuleRef(0)).size()) * 65536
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
        self.events.push(super::receipt::Event {
            kind,
            binding: self.binding_ref.clone(),
            sequence: self.events.len() as u64,
            resource,
        });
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
    fn admit_turn(&mut self, context: &super::continuation::ResumeContext) -> bool {
        let turn = context.logical_turn;
        // `last_turn` starts at creation and only advances after admission.
        if turn < self.last_turn
            || turn - self.created > self.plan.profile.limits.retention_turns
            || context.current.current().as_ref() != Ok(&self.binding)
            || self.shared.current.current().as_ref() != Ok(&self.binding)
        {
            return false;
        }
        self.last_turn = turn;
        true
    }

    pub fn cleanup(mut self) -> Vec<super::receipt::Event> {
        self.release_guest();
        self.event("cleanup", "remaining-controller-drop-scheduled");
        std::mem::take(&mut self.events)
    }
}

impl Engine {
    // r[impl molten.spacewasm_core.resources]
    fn segment(&mut self, logical_turn: u64) -> Result<super::continuation::Progress, super::continuation::Failure> {
        let limits = &self.plan.profile.limits;
        let plan =
            super::continuation::SegmentPlan::new(logical_turn, limits.segment_fuel, limits.total_fuel, self.fuel)?;
        self.check_retention()?;
        let machine =
            self.machine.take().ok_or_else(|| super::continuation::Failure::Harness("missing state".into()))?;
        let mut state = machine.restore(&mut self.store);
        let (result, consumed) = run_segment(&self.code, &mut state, &self.shared, plan.grant());
        let value = state.result;
        self.machine = Some(super::machine::Machine::capture(state));
        let end = match &result {
            ::spacewasm::InterpreterResult::Finished => super::continuation::SegmentEnd::Finished,
            ::spacewasm::InterpreterResult::OutOfFuel => super::continuation::SegmentEnd::OutOfFuel,
            ::spacewasm::InterpreterResult::Pause => super::continuation::SegmentEnd::HostPause,
            ::spacewasm::InterpreterResult::Trap(_) => super::continuation::SegmentEnd::Trap,
            ::spacewasm::InterpreterResult::ReaderError(_) => super::continuation::SegmentEnd::HarnessFailure,
        };
        let observation = plan.observe(consumed, end)?;
        self.fuel = observation.post_spent();
        self.record_event(super::receipt::EventKind::Segment(observation));
        match result {
            // The grant was the turn's remaining budget, so no resumable continuation exists.
            ::spacewasm::InterpreterResult::OutOfFuel if self.fuel == self.plan.profile.limits.total_fuel => {
                Err(super::continuation::Failure::TotalFuel)
            }
            ::spacewasm::InterpreterResult::OutOfFuel | ::spacewasm::InterpreterResult::Pause => {
                let is_host_pause = result == ::spacewasm::InterpreterResult::Pause;
                self.event("yield", if is_host_pause { "host-pause" } else { "out-of-fuel" });
                self.check_retention()?;
                Ok(super::continuation::Progress::Yield {
                    host_pause: is_host_pause,
                    continuation: self.binding_ref.clone(),
                })
            }
            ::spacewasm::InterpreterResult::Finished => self.advance(value),
            ::spacewasm::InterpreterResult::Trap(reason) => {
                if let Some(error) = self.shared.failure.borrow_mut().take() {
                    Err(error)
                } else if reason == ::spacewasm::TrapReason::StackOverflow {
                    Err(super::continuation::Failure::Stack)
                } else {
                    Err(super::continuation::Failure::Trap(trap_name(reason).into()))
                }
            }
            ::spacewasm::InterpreterResult::ReaderError(_) => {
                Err(super::continuation::Failure::Harness("invalid-IR".into()))
            }
        }
    }

    // r[impl molten.spacewasm_core.abi]
    fn advance(
        &mut self,
        value: Option<::spacewasm::RawValue>,
    ) -> Result<super::continuation::Progress, super::continuation::Failure> {
        let machine =
            self.machine.take().ok_or_else(|| super::continuation::Failure::Harness("missing state".into()))?;
        let mut state = machine.restore(&mut self.store);
        let memory = state.store.get_memory(::spacewasm::ModuleRef(0)).clone();
        let (next, name, args) = match self.phase {
            Phase::Allocate => {
                self.input_ptr = value.ok_or(super::continuation::Failure::Memory)?.read_32();
                let input_offset = usize::try_from(self.input_ptr).map_err(|_| super::continuation::Failure::Memory)?;
                memory.store(input_offset, &self.input).map_err(|_| super::continuation::Failure::Memory)?;
                (Phase::Run, "molten_run", vec![
                    ::spacewasm::Value::I32(self.input_ptr as i32),
                    ::spacewasm::Value::I32(self.input.len() as i32),
                ])
            }
            Phase::Run => {
                let packed = value.ok_or(super::continuation::Failure::Memory)?.read_64();
                self.output_ptr = u32::try_from(packed >> 32).map_err(|_| super::continuation::Failure::Memory)?;
                let length_u32 =
                    u32::try_from(packed & 0xffff_ffff).map_err(|_| super::continuation::Failure::Memory)?;
                if u64::from(length_u32) > self.plan.profile.limits.output_bytes {
                    return Err(super::continuation::Failure::Memory);
                }
                let length = usize::try_from(length_u32).map_err(|_| super::continuation::Failure::Memory)?;
                let output_offset =
                    usize::try_from(self.output_ptr).map_err(|_| super::continuation::Failure::Memory)?;
                let bytes = memory.load(output_offset, length).map_err(|_| super::continuation::Failure::Memory)?;
                let mut captured = Vec::new();
                captured
                    .try_reserve_exact(length)
                    .map_err(|_| super::continuation::Failure::Allocation("output-capture".into()))?;
                captured.extend_from_slice(bytes);
                if molten_preserves_shell::parse_canonical_bytes(&captured).is_err() {
                    self.output = super::receipt::Output::Rejected {
                        bytes: captured,
                        issue: "canonical-validation-failed".into(),
                    };
                    return Err(super::continuation::Failure::InvalidOutput);
                }
                self.output = super::receipt::Output::Canonical(captured);
                (Phase::FreeInput, "molten_dealloc", vec![
                    ::spacewasm::Value::I32(self.input_ptr as i32),
                    ::spacewasm::Value::I32(self.input.len() as i32),
                ])
            }
            Phase::FreeInput if self.output_ptr != self.input_ptr => {
                let length = self
                    .output
                    .bytes()
                    .ok_or_else(|| super::continuation::Failure::Proof("missing-deallocator-output".into()))?
                    .len();
                (Phase::FreeOutput, "molten_dealloc", vec![
                    ::spacewasm::Value::I32(self.output_ptr as i32),
                    ::spacewasm::Value::I32(length as i32),
                ])
            }
            Phase::FreeInput | Phase::FreeOutput => {
                self.machine = Some(super::machine::Machine::capture(state));
                return Ok(self.terminate(None));
            }
        };
        let stack_bytes = usize::try_from(self.plan.profile.limits.stack_bytes)
            .map_err(|_| super::continuation::Failure::Allocation("stack-limit-overflow".into()))?;
        super::machine::invoke(&mut state, name, &args, stack_bytes).map_err(super::continuation::Failure::Denied)?;
        self.machine = Some(super::machine::Machine::capture(state));
        self.phase = next;
        self.check_retention()?;
        Ok(super::continuation::Progress::Yield {
            host_pause: false,
            continuation: self.binding_ref.clone(),
        })
    }

    fn check_retention(&mut self) -> Result<(), super::continuation::Failure> {
        let memory = self.store.get_memory(::spacewasm::ModuleRef(0)).size() as u128 * 65536;
        let calls = self.shared.calls.borrow();
        let call_bytes: u128 = calls
            .iter()
            .map(|call| {
                u128::from(crate::usize_to_u64(call.name.capacity()))
                    + u128::from(crate::usize_to_u64(call.request.capacity()))
                    + u128::from(call.response.capacity())
                    + u128::from(crate::usize_to_u64(call.authority.capacity()))
            })
            .sum();
        let event_bytes: u128 = self.events.iter().map(|e| u128::from(crate::usize_to_u64(e.retained_bytes()))).sum();
        let retained = u128::from(crate::usize_to_u64(self.budget.usage().allocated))
            + memory
            + u128::from(crate::usize_to_u64(self.input.capacity()))
            + u128::from(self.output.capacity())
            + call_bytes
            + event_bytes
            + (calls.capacity() * std::mem::size_of::<super::receipt::Hostcall>()) as u128
            + (self.events.capacity() * std::mem::size_of::<super::receipt::Event>()) as u128
            + std::mem::size_of::<Self>() as u128;
        if retained > self.plan.profile.limits.continuation_bytes as u128 {
            Err(super::continuation::Failure::Allocation("continuation-retention-bound".into()))
        } else {
            Ok(())
        }
    }
}

fn run_segment(
    code: &[::spacewasm::Box<::spacewasm::TextPage>],
    state: &mut ::spacewasm::InterpreterState<'_>,
    shared: &super::host::Shared,
    grant: u64,
) -> (::spacewasm::InterpreterResult, u64) {
    // The upstream runner exposes no consumed count. Single-instruction stepping
    // keeps the total-work law exact and pushes host results before admitted pause.
    for consumed in 1..=grant {
        let result = ::spacewasm::InterpreterRunner::run(&::spacewasm::Interpreter::default(), code, state, 1);
        if shared.pending.take().is_some() {
            return (::spacewasm::InterpreterResult::Pause, consumed);
        }
        if result != ::spacewasm::InterpreterResult::OutOfFuel {
            return (result, consumed);
        }
    }
    (::spacewasm::InterpreterResult::OutOfFuel, grant)
}

fn trap_name(reason: ::spacewasm::TrapReason) -> &'static str {
    match reason {
        ::spacewasm::TrapReason::Unreachable => "unreachable",
        ::spacewasm::TrapReason::Host => "host",
        ::spacewasm::TrapReason::DivideByZero => "divide-by-zero",
        ::spacewasm::TrapReason::InvalidTableIndex => "invalid-table-index",
        ::spacewasm::TrapReason::InvalidTableFunctionType => "invalid-table-function-type",
        ::spacewasm::TrapReason::UninitializedTableElement => "uninitialized-table-element",
        ::spacewasm::TrapReason::GlobalGetFailed => "global-get-failed",
        ::spacewasm::TrapReason::GlobalSetFailed => "global-set-failed",
        ::spacewasm::TrapReason::OutOfMemory => "out-of-memory",
        ::spacewasm::TrapReason::MemoryRefNotUnique => "memory-not-unique",
        ::spacewasm::TrapReason::MemoryOutOfBounds => "memory-out-of-bounds",
        ::spacewasm::TrapReason::StackOverflow => "stack-overflow",
        ::spacewasm::TrapReason::UnrepresentableResult => "unrepresentable-result",
        ::spacewasm::TrapReason::IntegerOverflow => "integer-overflow",
        ::spacewasm::TrapReason::BadConversionToInteger => "bad-integer-conversion",
    }
}
