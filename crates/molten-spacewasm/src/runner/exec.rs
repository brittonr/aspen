use super::*;

impl super::Engine {
    // r[impl molten.spacewasm_core.resources]
    pub(super) fn segment(
        &mut self,
        logical_turn: u64,
    ) -> Result<crate::continuation::Progress, crate::continuation::Failure> {
        let limits = &self.plan.profile.limits;
        let plan = crate::continuation::SegmentPlan::new(crate::continuation::SegmentPlanInput {
            logical_turn,
            segment_ceiling: limits.segment_fuel,
            total_ceiling: limits.total_fuel,
            prior_spent: self.fuel,
        })?;
        self.check_retention()?;
        let machine =
            self.machine.take().ok_or_else(|| crate::continuation::Failure::Harness("missing state".into()))?;
        let mut state = machine.restore(&mut self.store);
        let (result, consumed) = run_segment(&self.code, &mut state, &self.shared, plan.grant());
        let value = state.result;
        self.machine = Some(crate::vm::Machine::capture(state));
        let end = match &result {
            ::spacewasm::InterpreterResult::Finished => crate::continuation::SegmentEnd::Finished,
            ::spacewasm::InterpreterResult::OutOfFuel => crate::continuation::SegmentEnd::OutOfFuel,
            ::spacewasm::InterpreterResult::Pause => crate::continuation::SegmentEnd::HostPause,
            ::spacewasm::InterpreterResult::Trap(_) => crate::continuation::SegmentEnd::Trap,
            ::spacewasm::InterpreterResult::ReaderError(_) => crate::continuation::SegmentEnd::HarnessFailure,
        };
        let observation = plan.observe(consumed, end)?;
        self.fuel = observation.post_spent();
        self.record_event(crate::receipt::EventKind::Segment(observation));
        debug_assert!(self.fuel <= self.plan.profile.limits.total_fuel);
        debug_assert!(self.machine.is_some());
        match result {
            ::spacewasm::InterpreterResult::OutOfFuel if self.fuel == self.plan.profile.limits.total_fuel => {
                Err(crate::continuation::Failure::TotalFuel)
            }
            ::spacewasm::InterpreterResult::OutOfFuel | ::spacewasm::InterpreterResult::Pause => {
                let is_host_pause = result == ::spacewasm::InterpreterResult::Pause;
                self.event(LifecycleEvent {
                    phase: "yield",
                    detail: if is_host_pause { "host-pause" } else { "out-of-fuel" },
                });
                self.check_retention()?;
                Ok(crate::continuation::Progress::Yield {
                    host_pause: is_host_pause,
                    continuation: self.binding_ref.clone(),
                })
            }
            ::spacewasm::InterpreterResult::Finished => self.advance(value),
            ::spacewasm::InterpreterResult::Trap(reason) => {
                if let Some(error) = self.shared.failure.borrow_mut().take() {
                    Err(error)
                } else if reason == ::spacewasm::TrapReason::StackOverflow {
                    Err(crate::continuation::Failure::Stack)
                } else {
                    Err(crate::continuation::Failure::Trap(trap_name(reason).into()))
                }
            }
            ::spacewasm::InterpreterResult::ReaderError(_) => {
                Err(crate::continuation::Failure::Harness("invalid-IR".into()))
            }
        }
    }

    // r[impl molten.spacewasm_core.abi]
    fn advance(
        &mut self,
        value: Option<::spacewasm::RawValue>,
    ) -> Result<crate::continuation::Progress, crate::continuation::Failure> {
        let machine =
            self.machine.take().ok_or_else(|| crate::continuation::Failure::Harness("missing state".into()))?;
        let mut state = machine.restore(&mut self.store);
        let memory = state.store.get_memory(::spacewasm::ModuleRef(0)).clone();
        let (next, name, args) = match self.phase {
            Phase::Allocate => {
                self.input_ptr = value.ok_or(crate::continuation::Failure::Memory)?.read_32();
                let input_offset_bytes =
                    usize::try_from(self.input_ptr).map_err(|_| crate::continuation::Failure::Memory)?;
                memory.store(input_offset_bytes, &self.input).map_err(|_| crate::continuation::Failure::Memory)?;
                (Phase::Run, "molten_run", vec![
                    ::spacewasm::Value::I32(self.input_ptr as i32),
                    ::spacewasm::Value::I32(wasm_i32_len(self.input.len())?),
                ])
            }
            Phase::Run => {
                let packed = value.ok_or(crate::continuation::Failure::Memory)?.read_64();
                capture_run_output(
                    &memory,
                    OutputCaptureSpec {
                        packed,
                        max_output_bytes: self.plan.profile.limits.output_bytes,
                    },
                    &mut self.output_ptr,
                    &mut self.output,
                )?;
                (Phase::FreeInput, "molten_dealloc", vec![
                    ::spacewasm::Value::I32(self.input_ptr as i32),
                    ::spacewasm::Value::I32(wasm_i32_len(self.input.len())?),
                ])
            }
            Phase::FreeInput if self.output_ptr != self.input_ptr => {
                let output_len_bytes = self
                    .output
                    .bytes()
                    .ok_or_else(|| crate::continuation::Failure::Proof("missing-deallocator-output".into()))?
                    .len();
                (Phase::FreeOutput, "molten_dealloc", vec![
                    ::spacewasm::Value::I32(self.output_ptr as i32),
                    ::spacewasm::Value::I32(wasm_i32_len(output_len_bytes)?),
                ])
            }
            Phase::FreeInput | Phase::FreeOutput => {
                self.machine = Some(crate::vm::Machine::capture(state));
                return Ok(self.terminate(None));
            }
        };
        let stack_bytes = usize::try_from(self.plan.profile.limits.stack_bytes)
            .map_err(|_| crate::continuation::Failure::Allocation("stack-limit-overflow".into()))?;
        crate::vm::invoke(&mut state, name, &args, stack_bytes).map_err(crate::continuation::Failure::Denied)?;
        self.machine = Some(crate::vm::Machine::capture(state));
        self.phase = next;
        self.check_retention()?;
        debug_assert!(self.machine.is_some());
        debug_assert!(!self.binding_ref.is_empty());
        Ok(crate::continuation::Progress::Yield {
            host_pause: false,
            continuation: self.binding_ref.clone(),
        })
    }

    fn check_retention(&mut self) -> Result<(), crate::continuation::Failure> {
        let memory = (self.store.get_memory(::spacewasm::ModuleRef(0)).size() as u128).saturating_mul(65536);
        let calls = self.shared.calls.borrow();
        let call_bytes: u128 = calls
            .iter()
            .map(|call| {
                u128::from(crate::usize_to_u64(call.name.capacity()))
                    .saturating_add(u128::from(crate::usize_to_u64(call.request.capacity())))
                    .saturating_add(u128::from(call.response.capacity()))
                    .saturating_add(u128::from(crate::usize_to_u64(call.authority.capacity())))
            })
            .sum();
        let event_bytes: u128 = self.events.iter().map(|e| u128::from(crate::usize_to_u64(e.retained_bytes()))).sum();
        let call_cap_bytes = calls.capacity().saturating_mul(std::mem::size_of::<crate::receipt::Hostcall>()) as u128;
        let event_cap_bytes =
            self.events.capacity().saturating_mul(std::mem::size_of::<crate::receipt::Event>()) as u128;
        let retained = u128::from(crate::usize_to_u64(self.budget.usage().allocated))
            .saturating_add(memory)
            .saturating_add(u128::from(crate::usize_to_u64(self.input.capacity())))
            .saturating_add(u128::from(self.output.capacity()))
            .saturating_add(call_bytes)
            .saturating_add(event_bytes)
            .saturating_add(call_cap_bytes)
            .saturating_add(event_cap_bytes)
            .saturating_add(std::mem::size_of::<Self>() as u128);
        if retained > self.plan.profile.limits.continuation_bytes as u128 {
            Err(crate::continuation::Failure::Allocation("continuation-retention-bound".into()))
        } else {
            debug_assert!(retained <= self.plan.profile.limits.continuation_bytes as u128);
            debug_assert!(retained >= std::mem::size_of::<Self>() as u128);
            Ok(())
        }
    }
}

struct OutputCaptureSpec {
    packed: u64,
    max_output_bytes: u64,
}

fn capture_run_output(
    memory: &::spacewasm::Memory,
    spec: OutputCaptureSpec,
    output_ptr: &mut u32,
    output: &mut crate::receipt::Output,
) -> Result<(), crate::continuation::Failure> {
    *output_ptr = u32::try_from(spec.packed >> 32).map_err(|_| crate::continuation::Failure::Memory)?;
    let output_len_u32 = u32::try_from(spec.packed & 0xffff_ffff).map_err(|_| crate::continuation::Failure::Memory)?;
    if u64::from(output_len_u32) > spec.max_output_bytes {
        return Err(crate::continuation::Failure::Memory);
    }
    let output_len_bytes = usize::try_from(output_len_u32).map_err(|_| crate::continuation::Failure::Memory)?;
    let output_offset_bytes = usize::try_from(*output_ptr).map_err(|_| crate::continuation::Failure::Memory)?;
    let bytes = memory
        .load(output_offset_bytes, output_len_bytes)
        .map_err(|_| crate::continuation::Failure::Memory)?;
    let mut captured = Vec::new();
    captured
        .try_reserve_exact(output_len_bytes)
        .map_err(|_| crate::continuation::Failure::Allocation("output-capture".into()))?;
    captured.extend_from_slice(bytes);
    if molten_preserves_shell::parse_canonical_bytes(&captured).is_err() {
        *output = crate::receipt::Output::Rejected {
            bytes: captured,
            issue: "canonical-validation-failed".into(),
        };
        return Err(crate::continuation::Failure::InvalidOutput);
    }
    *output = crate::receipt::Output::Canonical(captured);
    debug_assert!(u64::from(output_len_u32) <= spec.max_output_bytes);
    debug_assert!(matches!(output, crate::receipt::Output::Canonical(_)));
    Ok(())
}

fn wasm_i32_len(len: usize) -> Result<i32, crate::continuation::Failure> {
    i32::try_from(len).map_err(|_| crate::continuation::Failure::Memory)
}

#[derive(Default)]
struct SteppingInterpreter<'store>(::spacewasm::Interpreter<'store>);

fn run_segment(
    code: &[::spacewasm::Box<::spacewasm::TextPage>],
    state: &mut ::spacewasm::InterpreterState<'_>,
    shared: &crate::host::Shared,
    grant: u64,
) -> (::spacewasm::InterpreterResult, u64) {
    // The upstream runner exposes no consumed count. Single-instruction stepping
    // keeps the total-work law exact and pushes host results before admitted pause.
    let runner = SteppingInterpreter::default();
    for consumed in 1..=grant {
        let result = ::spacewasm::InterpreterRunner::run(&runner.0, code, state, 1);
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
