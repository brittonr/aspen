#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Usage {
    pub limit_bytes: usize,
    pub allocated: usize,
    pub peak: usize,
    pub allocations: usize,
    pub denied: usize,
    pub ir_limit_bytes: usize,
    pub ir_allocated: usize,
    pub ir_peak: usize,
    /// Frees larger than the recorded usage. After one, every allocation in the session is denied.
    pub accounting_faults: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BudgetError {
    NestedSession,
    OutstandingAllocations,
    LimitTooLarge,
    ReservationOutstanding,
    AllocationFailed,
    OutOfMemory,
}

#[derive(Clone, Copy, Default)]
struct State {
    active: bool,
    usage: Usage,
    allocated_i32: i32,
    reserved: Option<(std::ptr::NonNull<u8>, std::alloc::Layout)>,
}

std::thread_local! {
    static STATE: std::cell::Cell<State> = std::cell::Cell::new(State::default());
}

/// Keep this guard alive until every NASA object and stream has been dropped.
/// It is thread-bound, just like the allocator context it controls.
pub struct Budget {
    thread: std::marker::PhantomData<std::rc::Rc<()>>,
}

impl Budget {
    pub fn enter(limit_bytes: u64) -> Result<Self, BudgetError> {
        let limit_bytes = usize::try_from(limit_bytes).map_err(|_| BudgetError::LimitTooLarge)?;
        STATE.with(|state| {
            let previous = state.get();
            if previous.active {
                return Err(BudgetError::NestedSession);
            }
            if previous.usage.allocated != 0 {
                return Err(BudgetError::OutstandingAllocations);
            }
            if i32::try_from(limit_bytes).is_err() {
                return Err(BudgetError::LimitTooLarge);
            }
            state.set(State {
                active: true,
                usage: Usage {
                    limit_bytes,
                    ir_limit_bytes: limit_bytes,
                    ..Usage::default()
                },
                allocated_i32: 0,
                reserved: None,
            });
            Ok(Self {
                thread: std::marker::PhantomData,
            })
        })
    }

    pub fn usage(&self) -> Usage {
        STATE.with(|state| state.get().usage)
    }

    pub fn limit_ir(&self, bytes: u64) -> Result<(), BudgetError> {
        let bytes = usize::try_from(bytes).map_err(|_| BudgetError::LimitTooLarge)?;
        STATE.with(|state| {
            let mut current = state.get();
            if bytes < current.usage.ir_allocated {
                return Err(BudgetError::OutOfMemory);
            }
            current.usage.ir_limit_bytes = bytes.min(current.usage.limit_bytes);
            state.set(current);
            Ok(())
        })
    }
}

impl Drop for Budget {
    fn drop(&mut self) {
        STATE.with(|state| {
            let mut current = state.get();
            if let Some((pointer, layout)) = current.reserved.take() {
                unsafe { std::alloc::dealloc(pointer.as_ptr(), layout) };
                uncharge(&mut current, layout);
            }
            current.active = false;
            state.set(current);
        });
    }
}

/// Reserve the exact closure allocation before NASA's infallible host constructor.
/// A zero-sized closure needs no allocation. Only one reservation may be pending.
pub fn reserve<T>(value: &T) -> Result<(), BudgetError> {
    let layout = std::alloc::Layout::for_value(value);
    if layout.size() == 0 {
        return Ok(());
    }
    if STATE.with(|state| state.get().reserved.is_some()) {
        return Err(BudgetError::ReservationOutstanding);
    }
    let pointer = allocate(layout).map_err(|e| {
        matches!(e, ::spacewasm::AllocError::OutOfMemory)
            .then_some(BudgetError::OutOfMemory)
            .unwrap_or(BudgetError::AllocationFailed)
    })?;
    STATE.with(|state| {
        let mut current = state.get();
        current.reserved = Some((pointer, layout));
        state.set(current);
    });
    Ok(())
}

// Conservatively charge every allocation with the exact upstream TextPage layout.
fn is_ir(layout: std::alloc::Layout) -> bool {
    layout == std::alloc::Layout::new::<::spacewasm::TextPage>()
}

/// Uncharges a freed allocation without arithmetic that can trap. A free larger than the recorded
/// usage breaks the allocator contract; it is counted, the usage stops at zero, and the session
/// denies every later allocation, because a panic here would abort through the `extern "C"`
/// boundary.
// r[impl molten.project.release_overflow_checks]
fn uncharge(current: &mut State, layout: std::alloc::Layout) {
    let mut is_faulted = false;
    match current.usage.allocated.checked_sub(layout.size()).map(|a| (a, i32::try_from(a))) {
        Some((allocated, Ok(allocated_i32))) => {
            current.usage.allocated = allocated;
            current.allocated_i32 = allocated_i32;
        }
        Some((_, Err(_))) | None => {
            current.usage.allocated = 0;
            current.allocated_i32 = 0;
            is_faulted = true;
        }
    }
    if is_ir(layout) {
        if let Some(ir_allocated) = current.usage.ir_allocated.checked_sub(layout.size()) {
            current.usage.ir_allocated = ir_allocated;
        } else {
            current.usage.ir_allocated = 0;
            is_faulted = true;
        }
    }
    if is_faulted {
        current.usage.accounting_faults = current.usage.accounting_faults.saturating_add(1);
    }
}

fn allocate(layout: std::alloc::Layout) -> Result<std::ptr::NonNull<u8>, ::spacewasm::AllocError> {
    STATE.with(|state| {
        let mut current = state.get();
        if current.active
            && let Some((pointer, reserved)) = current.reserved
            && reserved == layout
        {
            current.reserved = None;
            state.set(current);
            return Ok(pointer);
        }
        let is_denied = !current.active || current.usage.accounting_faults != 0;
        let is_over_total = layout.size() > current.usage.limit_bytes.saturating_sub(current.usage.allocated);
        let is_over_ir =
            is_ir(layout) && layout.size() > current.usage.ir_limit_bytes.saturating_sub(current.usage.ir_allocated);
        if is_denied || is_over_total || is_over_ir {
            current.usage.denied = current.usage.denied.saturating_add(1);
            state.set(current);
            return Err(::spacewasm::AllocError::OutOfMemory);
        }
        let next_allocated = current.usage.allocated.saturating_add(layout.size());
        let next_allocated_i32 = i32::try_from(next_allocated).map_err(|_| ::spacewasm::AllocError::OutOfMemory)?;
        let pointer = std::ptr::NonNull::new(unsafe { std::alloc::alloc(layout) })
            .ok_or(::spacewasm::AllocError::AllocationFailed)?;
        current.usage.allocated = next_allocated;
        current.allocated_i32 = next_allocated_i32;
        if is_ir(layout) {
            current.usage.ir_allocated = current.usage.ir_allocated.saturating_add(layout.size());
        }
        current.usage.ir_peak = current.usage.ir_peak.max(current.usage.ir_allocated);
        current.usage.peak = current.usage.peak.max(current.usage.allocated);
        current.usage.allocations = current.usage.allocations.saturating_add(1);
        state.set(current);
        Ok(pointer)
    })
}

/// # Safety
/// `err`, when nonnull, must be writable for one u32.
#[unsafe(export_name = "__spacewasm_alloc")]
unsafe extern "C" fn reserve_guest_bytes(size_bytes: usize, align: usize, err: *mut u32) -> *mut u8 {
    let result = std::alloc::Layout::from_size_align(size_bytes, align)
        .ok()
        .filter(|layout| layout.size() != 0)
        .ok_or(::spacewasm::AllocError::AllocationFailed)
        .and_then(allocate);
    match result {
        Ok(pointer) => pointer.as_ptr(),
        Err(error) => {
            if !err.is_null() {
                unsafe { err.write(error.into()) };
            }
            std::ptr::null_mut()
        }
    }
}

/// # Safety
/// The pointer and layout must match a live allocation on this thread.
#[unsafe(export_name = "__spacewasm_dealloc")]
unsafe extern "C" fn release_guest_bytes(pointer: *mut u8, size_bytes: usize, align: usize) {
    if pointer.is_null() || size_bytes == 0 {
        return;
    }
    if let Ok(layout) = std::alloc::Layout::from_size_align(size_bytes, align) {
        unsafe { std::alloc::dealloc(pointer, layout) };
        STATE.with(|state| {
            let mut current = state.get();
            uncharge(&mut current, layout);
            state.set(current);
        });
    }
}

#[unsafe(export_name = "__spacewasm_memory_statistics")]
extern "C" fn guest_memory_statistics() -> ::spacewasm::MemoryStatistics {
    STATE.with(|state| ::spacewasm::MemoryStatistics {
        total_bytes: state.get().allocated_i32,
        pad_bytes: 0,
    })
}

/// Linear memory has its own cap and is not charged to the metadata budget.
pub struct GuestAllocator {
    max_bytes: u64,
    allocated: std::cell::Cell<u64>,
}

impl GuestAllocator {
    pub fn new(max_bytes: u64) -> Self {
        Self {
            max_bytes,
            allocated: std::cell::Cell::new(0),
        }
    }

    pub fn usage(&self) -> u64 {
        self.allocated.get()
    }
}

impl ::spacewasm::WasmMemoryAllocator for GuestAllocator {
    fn allocate(&self, layout: std::alloc::Layout) -> Result<std::ptr::NonNull<u8>, ::spacewasm::AllocError> {
        let size_bytes = crate::usize_to_u64(layout.size());
        if size_bytes > self.max_bytes.saturating_sub(self.allocated.get()) {
            return Err(::spacewasm::AllocError::OutOfMemory);
        }
        if layout.size() == 0 {
            return std::ptr::NonNull::new(layout.align() as *mut u8).ok_or(::spacewasm::AllocError::AllocationFailed);
        }
        let pointer = std::ptr::NonNull::new(unsafe { std::alloc::alloc(layout) })
            .ok_or(::spacewasm::AllocError::AllocationFailed)?;
        self.allocated.set(self.allocated.get().saturating_add(size_bytes));
        Ok(pointer)
    }

    fn reallocate(
        &self,
        _pointer: std::ptr::NonNull<u8>,
        _old_layout: std::alloc::Layout,
        _layout: std::alloc::Layout,
    ) -> Result<std::ptr::NonNull<u8>, ::spacewasm::AllocError> {
        Err(::spacewasm::AllocError::OutOfMemory)
    }

    fn deallocate(&self, pointer: std::ptr::NonNull<u8>, layout: std::alloc::Layout) {
        if layout.size() != 0 {
            unsafe { std::alloc::dealloc(pointer.as_ptr(), layout) };
            let size_bytes = crate::usize_to_u64(layout.size());
            self.allocated.set(self.allocated.get().saturating_sub(size_bytes));
        }
    }
}

#[cfg(test)]
mod tests;
