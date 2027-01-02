#[derive(Debug, PartialEq, Eq)]
pub enum StreamError {
    InvalidChunkSize,
    AllocationFailed,
}

/// Borrows the artifact and loans one reusable, budget-charged chunk to NASA.
/// `InnerVec` has no destructor: `return_` returns the loan, not its allocation.
pub struct BorrowedStream<'a> {
    input: &'a [u8],
    position: usize,
    pointer: std::ptr::NonNull<u8>,
    chunk_cap_bytes: u32,
    capacity_bytes: usize,
    layout: Option<std::alloc::Layout>,
    loaned: bool,
    poisoned: bool,
}

impl<'a> BorrowedStream<'a> {
    pub fn new(input: &'a [u8], chunk_bytes: u32) -> Result<Self, StreamError> {
        if chunk_bytes == 0 {
            return Err(StreamError::InvalidChunkSize);
        }
        let chunk_bytes_usize = usize::try_from(chunk_bytes).map_err(|_| StreamError::InvalidChunkSize)?;
        let capacity_bytes = chunk_bytes_usize.min(input.len());
        let chunk_cap_bytes = u32::try_from(capacity_bytes).map_err(|_| StreamError::InvalidChunkSize)?;
        let (pointer, layout) = if chunk_cap_bytes == 0 {
            (std::ptr::NonNull::dangling(), None)
        } else {
            let layout = std::alloc::Layout::array::<u8>(capacity_bytes).map_err(|_| StreamError::InvalidChunkSize)?;
            let raw = unsafe { ::spacewasm::Allocator::alloc(&::spacewasm::GlobalAllocator, layout) }
                .map_err(|_| StreamError::AllocationFailed)?;
            (std::ptr::NonNull::new(raw).ok_or(StreamError::AllocationFailed)?, Some(layout))
        };
        debug_assert!(capacity_bytes <= input.len());
        debug_assert_eq!(layout.is_some(), chunk_cap_bytes > 0);
        Ok(Self {
            input,
            position: 0,
            pointer,
            chunk_cap_bytes,
            capacity_bytes,
            layout,
            loaned: false,
            poisoned: false,
        })
    }
}

impl ::spacewasm::WasmStream for BorrowedStream<'_> {
    fn read(&mut self) -> Result<Option<::spacewasm::InnerVec<u8>>, u8> {
        if self.loaned || self.poisoned {
            return Err(1);
        }
        let count = self.input.len().saturating_sub(self.position).min(self.capacity_bytes);
        if count == 0 {
            return Ok(None);
        }
        let len = u32::try_from(count).map_err(|_| 1u8)?;
        unsafe {
            std::ptr::copy_nonoverlapping(self.input.as_ptr().add(self.position), self.pointer.as_ptr(), count);
        }
        self.position = self.position.saturating_add(count);
        self.loaned = true;
        debug_assert!(self.position <= self.input.len());
        debug_assert!(len <= self.chunk_cap_bytes);
        Ok(Some(::spacewasm::InnerVec {
            ptr: self.pointer.as_ptr(),
            capacity: self.chunk_cap_bytes,
            len,
        }))
    }

    fn return_(&mut self, chunk: ::spacewasm::InnerVec<u8>) {
        // Reader also returns an initial/terminal empty chunk.
        if chunk.capacity == 0 && chunk.len == 0 {
            return;
        }
        let has_invalid_chunk =
            chunk.ptr != self.pointer.as_ptr() || chunk.capacity != self.chunk_cap_bytes || chunk.len > chunk.capacity;
        if !self.loaned || has_invalid_chunk {
            self.poisoned = true;
            return;
        }
        self.loaned = false;
    }
}

impl Drop for BorrowedStream<'_> {
    fn drop(&mut self) {
        if let Some(layout) = self.layout {
            // The allocation is always owned here, even while NASA has its loan.
            unsafe {
                ::spacewasm::Allocator::dealloc(&::spacewasm::GlobalAllocator, self.pointer.as_ptr(), layout);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn exact_input_reuses_chunk_without_allocating_during_reads() {
        let budget = super::super::allocation::Budget::enter(3).unwrap();
        let mut stream = super::BorrowedStream::new(b"abcdefgh", 3).unwrap();
        let mut previous: *mut u8 = std::ptr::null_mut();
        for expected in [b"abc".as_slice(), b"def".as_slice(), b"gh".as_slice()] {
            let chunk = ::spacewasm::WasmStream::read(&mut stream).unwrap().unwrap();
            assert_eq!(&*chunk, expected);
            if !previous.is_null() {
                assert_eq!(chunk.ptr, previous);
            }
            previous = chunk.ptr;
            assert!(::spacewasm::WasmStream::read(&mut stream).is_err());
            ::spacewasm::WasmStream::return_(&mut stream, chunk);
        }
        assert!(::spacewasm::WasmStream::read(&mut stream).unwrap().is_none());
        assert_eq!(budget.usage().allocations, 1);
        drop(stream);
        assert_eq!(budget.usage().allocated, 0);
    }

    #[test]
    fn chunk_allocation_is_fallible_and_empty_input_needs_none() {
        let budget = super::super::allocation::Budget::enter(0).unwrap();
        assert!(super::BorrowedStream::new(b"a", 1).is_err());
        let mut stream = super::BorrowedStream::new(b"", 1).unwrap();
        assert!(::spacewasm::WasmStream::read(&mut stream).unwrap().is_none());
        assert_eq!(budget.usage().allocated, 0);
        assert!(super::BorrowedStream::new(b"", 0).is_err());
    }
}
