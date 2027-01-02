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
