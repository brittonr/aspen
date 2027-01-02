use core::alloc::GlobalAlloc;

const BLOCK_BYTES: usize = 16;
const BLOCK_COUNT: usize = 16_384;
const BITMAP_WORDS: usize = BLOCK_COUNT / 64;

#[repr(align(16))]
struct Heap([u8; BLOCK_BYTES * BLOCK_COUNT]);
static mut HEAP: Heap = Heap([0; BLOCK_BYTES * BLOCK_COUNT]);
static mut USED: [u64; BITMAP_WORDS] = [0; BITMAP_WORDS];

// Single-threaded bounded fixture arena. Freeing canonical input/response and
// post-return buffers makes repeated actor invocations reclaim their storage.
struct Arena;

unsafe impl GlobalAlloc for Arena {
    unsafe fn alloc(&self, layout: core::alloc::Layout) -> *mut u8 {
        let blocks = layout.size().max(1).div_ceil(BLOCK_BYTES);
        if blocks > BLOCK_COUNT { return core::ptr::null_mut(); }
        let base = unsafe { core::ptr::addr_of_mut!(HEAP.0).cast::<u8>() };
        let mut start = 0;
        let mut run = 0;
        let mut index = 0;
        while index < BLOCK_COUNT {
            let word = unsafe { (*core::ptr::addr_of!(USED))[index / 64] } >> (index % 64);
            let remaining = 64 - index % 64;
            if word & 1 != 0 {
                run = 0;
                index += usize::try_from(word.trailing_ones()).unwrap_or(remaining).min(remaining);
                continue;
            }
            if run == 0 {
                if (base as usize + index * BLOCK_BYTES) & layout.align().wrapping_sub(1) != 0 {
                    index += 1;
                    continue;
                }
                start = index;
            }
            let available = usize::try_from(word.trailing_zeros()).unwrap_or(remaining).min(remaining);
            run += available;
            index += available;
            if run >= blocks {
                debug_assert!(start.saturating_add(blocks) <= BLOCK_COUNT);
                unsafe { set_range(BlockRange { first: start, blocks }, true); }
                let allocated = unsafe { base.add(start * BLOCK_BYTES) };
                debug_assert_eq!((allocated as usize) & layout.align().wrapping_sub(1), 0);
                return allocated;
            }
        }
        core::ptr::null_mut()
    }

    unsafe fn dealloc(&self, pointer: *mut u8, layout: core::alloc::Layout) {
        let base = unsafe { core::ptr::addr_of_mut!(HEAP.0).cast::<u8>() };
        let first = (pointer as usize - base as usize) / BLOCK_BYTES;
        let blocks = layout.size().max(1).div_ceil(BLOCK_BYTES);
        unsafe { set_range(BlockRange { first, blocks }, false); }
    }

    unsafe fn realloc(&self, pointer: *mut u8, layout: core::alloc::Layout, new_size_bytes: usize) -> *mut u8 {
        let old_blocks = layout.size().max(1).div_ceil(BLOCK_BYTES);
        let new_blocks = new_size_bytes.max(1).div_ceil(BLOCK_BYTES);
        let base = unsafe { core::ptr::addr_of_mut!(HEAP.0).cast::<u8>() };
        let first = (pointer as usize - base as usize) / BLOCK_BYTES;
        debug_assert!(first < BLOCK_COUNT);
        debug_assert!(first.saturating_add(old_blocks) <= BLOCK_COUNT);
        if new_blocks <= old_blocks {
            unsafe {
                set_range(BlockRange { first: first + new_blocks, blocks: old_blocks - new_blocks }, false);
            }
            return pointer;
        }
        let growth = BlockRange { first: first + old_blocks, blocks: new_blocks - old_blocks };
        if new_blocks <= BLOCK_COUNT - first && unsafe { is_range_free(growth) } {
            unsafe { set_range(growth, true); }
            return pointer;
        }
        let Ok(new_layout) = core::alloc::Layout::from_size_align(new_size_bytes, layout.align()) else {
            return core::ptr::null_mut();
        };
        let replacement = unsafe { self.alloc(new_layout) };
        if !replacement.is_null() {
            unsafe {
                core::ptr::copy_nonoverlapping(pointer, replacement, layout.size().min(new_size_bytes));
                self.dealloc(pointer, layout);
            }
        }
        replacement
    }
}

#[derive(Clone, Copy)]
struct BlockRange {
    first: usize,
    blocks: usize,
}

unsafe fn set_range(range: BlockRange, is_used: bool) {
    let mut first = range.first;
    let mut blocks = range.blocks;
    while blocks != 0 {
        let bit_index = first % 64;
        let count = blocks.min(64 - bit_index);
        let mask = (u64::MAX >> (64 - count)) << bit_index;
        let word = unsafe { &mut (*core::ptr::addr_of_mut!(USED))[first / 64] };
        if is_used {
            *word |= mask;
        } else {
            *word &= !mask;
        }
        first += count;
        blocks -= count;
    }
}

unsafe fn is_range_free(range: BlockRange) -> bool {
    let mut first = range.first;
    let mut blocks = range.blocks;
    while blocks != 0 {
        let bit_index = first % 64;
        let count = blocks.min(64 - bit_index);
        let mask = (u64::MAX >> (64 - count)) << bit_index;
        if unsafe { (*core::ptr::addr_of!(USED))[first / 64] } & mask != 0 {
            return false;
        }
        first += count;
        blocks -= count;
    }
    true
}

#[cfg(target_arch = "wasm32")]
#[global_allocator]
static ALLOCATOR: Arena = Arena;

// The freestanding guest has no libc import. Volatile loads keep LLVM from
// lowering this implementation back into a call to the same builtin.
// SAFETY: callers supply two readable regions of at least `length` bytes.
#[cfg(target_arch = "wasm32")]
#[unsafe(no_mangle)]
unsafe extern "C" fn memcmp(left: *const u8, right: *const u8, length: usize) -> core::ffi::c_int {
    for index in 0..length {
        let left_byte = unsafe { left.add(index).read_volatile() };
        let right_byte = unsafe { right.add(index).read_volatile() };
        if left_byte != right_byte {
            return core::ffi::c_int::from(left_byte) - core::ffi::c_int::from(right_byte);
        }
    }
    0
}
