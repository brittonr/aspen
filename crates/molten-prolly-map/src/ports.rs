use molten_core::prolly_map::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PublishedTreeRoot {
    pub root: MerkleRoot,
    pub generation: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExpectedTreeRoot {
    pub root_ref: Option<RootRef>,
    pub generation: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum PublicationObservation {
    Applied,
    AlreadyApplied,
    Stale,
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StorageBoundaryError {
    pub code: &'static str,
    pub detail: String,
    pub outcome_unknown: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum OutcomeCertainty {
    Definite,
    Unknown,
}

impl StorageBoundaryError {
    pub fn new(code: &'static str, detail: impl Into<String>, certainty: OutcomeCertainty) -> Self {
        Self {
            code,
            detail: detail.into(),
            outcome_unknown: matches!(certainty, OutcomeCertainty::Unknown),
        }
    }
}

pub type StorageBoundaryResult<T> = std::result::Result<T, StorageBoundaryError>;

/// The retention inventory a deletion admission was built against.
///
/// The inventory is the durable state the admission observed: the published
/// roots, the pinned blocks, and the retention generation. A deletion that
/// finds a different inventory is refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RetentionInventory {
    pub roots: Vec<PageRef>,
    pub pins: Vec<PageRef>,
    pub retention_generation: u64,
}

/// The outcome of a compare-and-delete operation.
#[derive(Debug, Clone, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum GcDeletionOutcome {
    /// The inventory matched and the candidates were deleted.
    Deleted { deleted: Vec<PageRef> },
    /// The inventory did not match, so nothing was deleted.
    InventoryMismatch { reason: &'static str },
}

impl GcDeletionOutcome {
    pub fn is_deleted(&self) -> bool {
        matches!(self, Self::Deleted { .. })
    }
}

/// One bounded block read session.
///
/// The adapter may hold one read transaction for the whole session. The
/// session refuses every request after it is closed or after a request
/// exceeds its bounds, and never hands the underlying transaction out.
// r[impl molten.prolly.readsession]
pub trait ProllyReadSession {
    /// Read one block inside the session bounds.
    fn read_block(&mut self, node_ref: &PageRef) -> StorageBoundaryResult<Option<Vec<u8>>>;

    /// Close the session and release its transaction.
    fn close(&mut self) -> ReadSessionObservation;
}

// r[impl molten.prolly_map.storage_boundary]
// r[impl molten.prolly.gc.currentness]
pub trait ProllyBlockStorePort {
    fn read_block(&self, node_ref: &PageRef) -> StorageBoundaryResult<Option<Vec<u8>>>;

    /// Open a bounded read session.
    fn open_read_session(&self, bounds: ReadSessionBounds) -> StorageBoundaryResult<Box<dyn ProllyReadSession + '_>>;

    fn stage_blocks(&mut self, blocks: &[EncodedBlock]) -> StorageBoundaryResult<()>;

    fn read_root(&self, map_id: &str) -> StorageBoundaryResult<Option<PublishedTreeRoot>>;

    fn compare_and_advance(
        &mut self,
        map_id: &str,
        expected: &ExpectedTreeRoot,
        next: &PublishedTreeRoot,
    ) -> StorageBoundaryResult<PublicationObservation>;
}

// r[impl molten.prolly.gc.currentness]
pub trait ProllyRetentionPort {
    /// Pin blocks so a garbage collection cannot delete them.
    fn pin_blocks(&mut self, node_refs: &[PageRef]) -> StorageBoundaryResult<()>;

    /// Release pins the caller no longer needs.
    fn release_pins(&mut self, node_refs: &[PageRef]) -> StorageBoundaryResult<()>;

    /// The current retention inventory of the store.
    fn retention_inventory(&self) -> StorageBoundaryResult<RetentionInventory>;

    /// Compare the current retention inventory with the admission inventory
    /// and delete the candidates in one indivisible step.
    fn compare_retention_inventory_and_delete(
        &mut self,
        expected: &RetentionInventory,
        candidates: &[PageRef],
    ) -> StorageBoundaryResult<GcDeletionOutcome>;
}
