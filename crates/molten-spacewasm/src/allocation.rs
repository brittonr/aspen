#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Usage {
    pub limit: usize,
    pub allocated: usize,
    pub peak: usize,
    pub allocations: usize,
    pub denied: usize,
    pub ir_limit: usize,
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
    pub fn enter(limit: u64) -> Result<Self, BudgetError> {
        let limit = usize::try_from(limit).map_err(|_| BudgetError::LimitTooLarge)?;
        STATE.with(|state| {
            let previous = state.get();
            if previous.active {
                return Err(BudgetError::NestedSession);
            }
            if previous.usage.allocated != 0 {
                return Err(BudgetError::OutstandingAllocations);
            }
            if i32::try_from(limit).is_err() {
                return Err(BudgetError::LimitTooLarge);
            }
            state.set(State {
                active: true,
                usage: Usage {
                    limit,
                    ir_limit: limit,
                    ..Usage::default()
                },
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
            current.usage.ir_limit = bytes.min(current.usage.limit);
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
                uncharge(&mut current.usage, layout);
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
    let pointer = allocate(layout).map_err(|error| match error {
        ::spacewasm::AllocError::OutOfMemory => BudgetError::OutOfMemory,
        _ => BudgetError::AllocationFailed,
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
fn uncharge(usage: &mut Usage, layout: std::alloc::Layout) {
    let mut is_faulted = false;
    match usage.allocated.checked_sub(layout.size()) {
        Some(allocated) => usage.allocated = allocated,
        None => {
            usage.allocated = 0;
            is_faulted = true;
        }
    }
    if is_ir(layout) {
        match usage.ir_allocated.checked_sub(layout.size()) {
            Some(ir_allocated) => usage.ir_allocated = ir_allocated,
            None => {
                usage.ir_allocated = 0;
                is_faulted = true;
            }
        }
    }
    if is_faulted {
        usage.accounting_faults = usage.accounting_faults.saturating_add(1);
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
        if !current.active
            || current.usage.accounting_faults != 0
            || layout.size() > current.usage.limit - current.usage.allocated
            || (is_ir(layout) && layout.size() > current.usage.ir_limit - current.usage.ir_allocated)
        {
            current.usage.denied = current.usage.denied.saturating_add(1);
            state.set(current);
            return Err(::spacewasm::AllocError::OutOfMemory);
        }
        let pointer = std::ptr::NonNull::new(unsafe { std::alloc::alloc(layout) })
            .ok_or(::spacewasm::AllocError::AllocationFailed)?;
        current.usage.allocated += layout.size();
        if is_ir(layout) {
            current.usage.ir_allocated += layout.size();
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
#[unsafe(no_mangle)]
unsafe extern "C" fn __spacewasm_alloc(size: usize, align: usize, err: *mut u32) -> *mut u8 {
    let result = std::alloc::Layout::from_size_align(size, align)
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
#[unsafe(no_mangle)]
unsafe extern "C" fn __spacewasm_dealloc(pointer: *mut u8, size: usize, align: usize) {
    if pointer.is_null() || size == 0 {
        return;
    }
    if let Ok(layout) = std::alloc::Layout::from_size_align(size, align) {
        unsafe { std::alloc::dealloc(pointer, layout) };
        STATE.with(|state| {
            let mut current = state.get();
            uncharge(&mut current.usage, layout);
            state.set(current);
        });
    }
}

#[unsafe(no_mangle)]
extern "C" fn __spacewasm_memory_statistics() -> ::spacewasm::MemoryStatistics {
    STATE.with(|state| ::spacewasm::MemoryStatistics {
        total_bytes: state.get().usage.allocated as i32,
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
        let size = crate::usize_to_u64(layout.size());
        if size > self.max_bytes.saturating_sub(self.allocated.get()) {
            return Err(::spacewasm::AllocError::OutOfMemory);
        }
        if layout.size() == 0 {
            return std::ptr::NonNull::new(layout.align() as *mut u8).ok_or(::spacewasm::AllocError::AllocationFailed);
        }
        let pointer = std::ptr::NonNull::new(unsafe { std::alloc::alloc(layout) })
            .ok_or(::spacewasm::AllocError::AllocationFailed)?;
        self.allocated.set(self.allocated.get().saturating_add(size));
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
            let size = crate::usize_to_u64(layout.size());
            self.allocated.set(self.allocated.get().saturating_sub(size));
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn metadata_cap_and_outstanding_allocations_fence_contexts() {
        let budget = super::Budget::enter(8).unwrap();
        assert!(matches!(super::Budget::enter(8), Err(super::BudgetError::NestedSession)));
        let mut error = 0;
        let pointer = unsafe { super::__spacewasm_alloc(8, 8, &mut error) };
        assert!(!pointer.is_null());
        assert!(unsafe { super::__spacewasm_alloc(1, 1, &mut error) }.is_null());
        assert_eq!(error, 1);
        assert_eq!(budget.usage().allocated, 8);
        assert_eq!(budget.usage().peak, 8);
        drop(budget);
        assert!(matches!(super::Budget::enter(8), Err(super::BudgetError::OutstandingAllocations)));
        unsafe { super::__spacewasm_dealloc(pointer, 8, 8) };
        let fresh = super::Budget::enter(4).unwrap();
        assert_eq!(fresh.usage().allocated, 0);
        assert_eq!(fresh.usage().peak, 0);
    }

    // r[verify molten.project.release_overflow_checks]
    #[test]
    fn a_free_larger_than_recorded_usage_faults_the_session_instead_of_wrapping() {
        let budget = super::Budget::enter(64).unwrap();
        let mut error = 0;
        let small = unsafe { super::__spacewasm_alloc(8, 8, &mut error) };
        assert!(!small.is_null());
        let large = std::alloc::Layout::from_size_align(16, 8).unwrap();
        let foreign = unsafe { std::alloc::alloc(large) };
        unsafe { super::__spacewasm_dealloc(foreign, 16, 8) };
        assert_eq!(budget.usage().allocated, 0);
        assert_eq!(budget.usage().accounting_faults, 1);
        assert!(unsafe { super::__spacewasm_alloc(1, 1, &mut error) }.is_null(), "a faulted session denies");
        unsafe { std::alloc::dealloc(small, std::alloc::Layout::from_size_align(8, 8).unwrap()) };
    }

    #[test]
    fn guest_cap_is_separate_and_growth_preserves_existing_bytes() {
        let guest = super::GuestAllocator::new(8);
        let layout = std::alloc::Layout::from_size_align(8, 8).unwrap();
        let pointer = ::spacewasm::WasmMemoryAllocator::allocate(&guest, layout).unwrap();
        unsafe { pointer.as_ptr().write(37) };
        assert!(::spacewasm::WasmMemoryAllocator::allocate(&guest, layout).is_err());
        assert!(
            ::spacewasm::WasmMemoryAllocator::reallocate(
                &guest,
                pointer,
                layout,
                std::alloc::Layout::from_size_align(16, 8).unwrap(),
            )
            .is_err()
        );
        assert_eq!(unsafe { pointer.as_ptr().read() }, 37);
        ::spacewasm::WasmMemoryAllocator::deallocate(&guest, pointer, layout);
        assert_eq!(guest.usage(), 0);
    }

    #[test]
    fn reserved_box_succeeds_at_full_budget_and_unused_reservation_is_freed() {
        let budget = super::Budget::enter(512).unwrap();
        let value = [42_u16; 256];
        budget.limit_ir(511).unwrap();
        assert!(matches!(super::reserve(&value), Err(super::BudgetError::OutOfMemory)));
        budget.limit_ir(512).unwrap();
        super::reserve(&value).unwrap();
        assert_eq!(budget.usage().ir_allocated, 512);
        assert!(matches!(super::reserve(&value), Err(super::BudgetError::ReservationOutstanding)));
        let boxed = ::spacewasm::Box::new(value).unwrap();
        assert_eq!(*boxed, value);
        assert_eq!(budget.usage().allocations, 1);
        drop(boxed);
        assert_eq!(budget.usage().ir_allocated, 0);
        super::reserve(&value).unwrap();
        drop(budget);
        let fresh = super::Budget::enter(0).unwrap();
        assert_eq!(fresh.usage().allocated, 0);
    }
}
