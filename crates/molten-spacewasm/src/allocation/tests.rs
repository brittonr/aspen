#[test]
fn metadata_cap_and_outstanding_allocations_fence_contexts() {
    let budget = super::Budget::enter(8).unwrap();
    assert!(matches!(super::Budget::enter(8), Err(super::BudgetError::NestedSession)));
    let mut error = 0;
    let pointer = unsafe { super::reserve_guest_bytes(super::GuestByteSize(8), super::GuestByteAlign(8), &mut error) };
    assert!(!pointer.is_null());
    assert!(
        unsafe { super::reserve_guest_bytes(super::GuestByteSize(1), super::GuestByteAlign(1), &mut error) }.is_null()
    );
    assert_eq!(error, 1);
    assert_eq!(budget.usage().allocated, 8);
    assert_eq!(budget.usage().peak, 8);
    drop(budget);
    assert!(matches!(super::Budget::enter(8), Err(super::BudgetError::OutstandingAllocations)));
    unsafe { super::release_guest_bytes(pointer, super::GuestByteSize(8), super::GuestByteAlign(8)) };
    let fresh = super::Budget::enter(4).unwrap();
    assert_eq!(fresh.usage().allocated, 0);
    assert_eq!(fresh.usage().peak, 0);
}

// r[verify molten.project.release_overflow_checks]
#[test]
fn a_free_larger_than_recorded_usage_faults_the_session_instead_of_wrapping() {
    let budget = super::Budget::enter(64).unwrap();
    let mut error = 0;
    let small = unsafe { super::reserve_guest_bytes(super::GuestByteSize(8), super::GuestByteAlign(8), &mut error) };
    assert!(!small.is_null());
    let large = std::alloc::Layout::from_size_align(16, 8).unwrap();
    let foreign = unsafe { std::alloc::alloc(large) };
    unsafe { super::release_guest_bytes(foreign, super::GuestByteSize(16), super::GuestByteAlign(8)) };
    assert_eq!(budget.usage().allocated, 0);
    assert_eq!(budget.usage().accounting_faults, 1);
    assert!(
        unsafe { super::reserve_guest_bytes(super::GuestByteSize(1), super::GuestByteAlign(1), &mut error) }.is_null(),
        "a faulted session denies"
    );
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
