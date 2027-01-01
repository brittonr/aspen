use std::io::Seek;
use std::io::Write;

const WORLD_COMMIT_DIRECTORY: &str = "world-commits";
const WORLD_COMMIT_OBJECT_DIRECTORY: &str = "objects";
const WORLD_COMMIT_COMMIT_DIRECTORY: &str = "commits";
const WORLD_COMMIT_RECEIPT_DIRECTORY: &str = "receipts";
const ROOT_FILE_SUFFIX: &str = ".root.preserves";
const COMMIT_FILE_SUFFIX: &str = ".commit.preserves";
const RECEIPT_FILE_SUFFIX: &str = ".receipt.preserves";

pub type WorldCommitPortError = crate::PortError;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ObservedRootMaterial {
    pub observation: molten_core::world_commit::RootObservation,
    pub canonical_bytes: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RestoreStepOutcome {
    pub step: molten_core::world_commit::RestoreStep,
    pub evidence_ref: String,
}

// r[impl molten.world_commit.capture]
pub trait WorldRootObservationPort {
    fn observe_root(
        &mut self,
        kind: molten_core::world_commit::RootKind,
    ) -> Result<ObservedRootMaterial, WorldCommitPortError>;
}

// r[impl molten.world_commit.capture]
pub trait WorldImmutableObjectPort {
    fn contains_root(&self, root: &molten_core::world_commit::WorldRootRef) -> Result<bool, WorldCommitPortError>;
    fn persist_root(
        &mut self,
        root: &molten_core::world_commit::WorldRootRef,
        canonical_bytes: &[u8],
    ) -> Result<(), WorldCommitPortError>;
    fn read_root(&self, root: &molten_core::world_commit::WorldRootRef) -> Result<Vec<u8>, WorldCommitPortError>;
}

// r[impl molten.world_commit.capture]
pub trait WorldRevisionRecheckPort {
    fn recheck_revision(
        &mut self,
        fence: &molten_core::world_commit::RevisionFence,
    ) -> Result<molten_core::world_commit::RevisionRecheck, WorldCommitPortError>;
}

// r[impl molten.world_commit.capture]
pub trait WorldCommitPublicationPort {
    fn publish_commit(
        &mut self,
        commit_ref: &molten_core::world_commit::WorldCommitRef,
        canonical_bytes: &[u8],
    ) -> Result<super::PublicationOutcome, WorldCommitPortError>;
    fn read_commit(
        &self,
        commit_ref: &molten_core::world_commit::WorldCommitRef,
    ) -> Result<Vec<u8>, WorldCommitPortError>;
}

// r[impl molten.world_commit.restore]
pub trait WorldRestorePort {
    fn execute_restore_step(
        &mut self,
        step: &molten_core::world_commit::RestoreStep,
    ) -> Result<RestoreStepOutcome, WorldCommitPortError>;
}

#[derive(Debug)]
pub struct LocalWorldCommitStore {
    objects: molten_node_host::node_state::Scope,
    commits: molten_node_host::node_state::Scope,
    receipts: molten_node_host::node_state::Scope,
}

impl LocalWorldCommitStore {
    pub fn open(storage: &molten_node_host::node_state::Scope) -> molten_node_host::error::Result<Self> {
        if storage.kind() != molten_node_host::node_state::NamespaceKind::Storage {
            return Err(molten_node_host::error::Failure::invalid_harness(
                "local world commit store requires the storage namespace",
            ));
        }
        let root = storage.open_subdir(&molten_node_host::node_state::RelativePath::parse(WORLD_COMMIT_DIRECTORY)?)?;
        let objects =
            root.open_subdir(&molten_node_host::node_state::RelativePath::parse(WORLD_COMMIT_OBJECT_DIRECTORY)?)?;
        let commits =
            root.open_subdir(&molten_node_host::node_state::RelativePath::parse(WORLD_COMMIT_COMMIT_DIRECTORY)?)?;
        let receipts =
            root.open_subdir(&molten_node_host::node_state::RelativePath::parse(WORLD_COMMIT_RECEIPT_DIRECTORY)?)?;
        Ok(Self {
            objects,
            commits,
            receipts,
        })
    }

    pub fn write_capture_receipt(
        &self,
        receipt: &super::CanonicalCaptureReceipt,
    ) -> molten_node_host::error::Result<()> {
        let path = digest_path(&receipt.receipt_ref, RECEIPT_FILE_SUFFIX)?;
        sync_write_exact(&self.receipts, &path, &receipt.bytes).map_err(port_to_molten)
    }

    pub fn read_capture_receipt(&self, receipt_ref: &str) -> molten_node_host::error::Result<Vec<u8>> {
        let path = digest_path(receipt_ref, RECEIPT_FILE_SUFFIX)?;
        self.receipts.read(&path, molten_node_host::node_state::MAX_NODE_STATE_FILE_BYTES)
    }
}

impl WorldImmutableObjectPort for LocalWorldCommitStore {
    fn contains_root(&self, root: &molten_core::world_commit::WorldRootRef) -> Result<bool, WorldCommitPortError> {
        let path = root_path(root)?;
        self.objects
            .try_exists(&path)
            .map_err(|error| WorldCommitPortError::new("root-existence", error.to_string()))
    }

    fn persist_root(
        &mut self,
        root: &molten_core::world_commit::WorldRootRef,
        canonical_bytes: &[u8],
    ) -> Result<(), WorldCommitPortError> {
        molten_preserves_shell::strict_canonical_decode(canonical_bytes)
            .map_err(|error| WorldCommitPortError::new("root-noncanonical", error.to_string()))?;
        let observed = molten_preserves_shell::content_ref_from_bytes(canonical_bytes);
        if observed != root.as_str() {
            return Err(WorldCommitPortError::new(
                "root-identity-mismatch",
                format!("expected {}, got {observed}", root.as_str()),
            ));
        }
        let path = root_path(root)?;
        sync_write_exact(&self.objects, &path, canonical_bytes)
    }

    fn read_root(&self, root: &molten_core::world_commit::WorldRootRef) -> Result<Vec<u8>, WorldCommitPortError> {
        let path = root_path(root)?;
        let bytes = self
            .objects
            .read(&path, molten_node_host::node_state::MAX_NODE_STATE_FILE_BYTES)
            .map_err(|error| WorldCommitPortError::new("root-read", error.to_string()))?;
        let observed = molten_preserves_shell::content_ref_from_bytes(&bytes);
        if observed != root.as_str() {
            return Err(WorldCommitPortError::new(
                "root-readback-mismatch",
                format!("expected {}, got {observed}", root.as_str()),
            ));
        }
        molten_preserves_shell::strict_canonical_decode(&bytes)
            .map_err(|error| WorldCommitPortError::new("root-readback-noncanonical", error.to_string()))?;
        Ok(bytes)
    }
}

impl WorldCommitPublicationPort for LocalWorldCommitStore {
    fn publish_commit(
        &mut self,
        commit_ref: &molten_core::world_commit::WorldCommitRef,
        canonical_bytes: &[u8],
    ) -> Result<super::PublicationOutcome, WorldCommitPortError> {
        super::parse_canonical_world_commit_with_ref(canonical_bytes, commit_ref, &store_bounds())
            .map_err(|error| WorldCommitPortError::new("commit-validation", error.to_string()))?;
        let path = digest_path(commit_ref.as_str(), COMMIT_FILE_SUFFIX)
            .map_err(|error| WorldCommitPortError::new("commit-path", error.to_string()))?;
        if self
            .commits
            .try_exists(&path)
            .map_err(|error| WorldCommitPortError::new("commit-existence", error.to_string()))?
        {
            let existing = self
                .commits
                .read(&path, molten_node_host::node_state::MAX_NODE_STATE_FILE_BYTES)
                .map_err(|error| WorldCommitPortError::new("commit-read", error.to_string()))?;
            if existing == canonical_bytes {
                return Ok(super::PublicationOutcome::AlreadyPresent);
            }
            return Err(WorldCommitPortError::new(
                "commit-conflict",
                "existing commit bytes differ for the same identity",
            ));
        }
        sync_write_exact(&self.commits, &path, canonical_bytes)?;
        Ok(super::PublicationOutcome::Published)
    }

    fn read_commit(
        &self,
        commit_ref: &molten_core::world_commit::WorldCommitRef,
    ) -> Result<Vec<u8>, WorldCommitPortError> {
        let path = digest_path(commit_ref.as_str(), COMMIT_FILE_SUFFIX)
            .map_err(|error| WorldCommitPortError::new("commit-path", error.to_string()))?;
        self.commits
            .read(&path, molten_node_host::node_state::MAX_NODE_STATE_FILE_BYTES)
            .map_err(|error| WorldCommitPortError::new("commit-read", error.to_string()))
    }
}

fn root_path(
    root: &molten_core::world_commit::WorldRootRef,
) -> Result<molten_node_host::node_state::RelativePath, WorldCommitPortError> {
    let digest = molten_preserves_shell::content_ref_hex(root.as_str())
        .map_err(|error| WorldCommitPortError::new("root-path", error.to_string()))?;
    molten_node_host::node_state::RelativePath::parse(&format!("{}-{digest}{ROOT_FILE_SUFFIX}", root.kind().as_str()))
        .map_err(|error| WorldCommitPortError::new("root-path", error.to_string()))
}

fn digest_path(
    reference: &str,
    suffix: &str,
) -> molten_node_host::error::Result<molten_node_host::node_state::RelativePath> {
    let digest = molten_preserves_shell::content_ref_hex(reference)?;
    molten_node_host::node_state::RelativePath::parse(&format!("{digest}{suffix}"))
}

fn sync_write_exact(
    namespace: &molten_node_host::node_state::Scope,
    path: &molten_node_host::node_state::RelativePath,
    bytes: &[u8],
) -> Result<(), WorldCommitPortError> {
    let max_bytes = molten_node_host::node_state::MAX_NODE_STATE_FILE_BYTES;
    let byte_count = u64::try_from(bytes.len())
        .map_err(|_| WorldCommitPortError::new("durable-write-size", "byte count conversion overflow"))?;
    if byte_count > max_bytes {
        return Err(WorldCommitPortError::new(
            "durable-write-size",
            format!("byte count {byte_count} exceeds {max_bytes}"),
        ));
    }
    if namespace
        .try_exists(path)
        .map_err(|e| WorldCommitPortError::new("durable-write-existence", e.to_string()))?
    {
        let existing = namespace
            .read(path, max_bytes)
            .map_err(|e| WorldCommitPortError::new("durable-write-readback", e.to_string()))?;
        if existing == bytes {
            return Ok(());
        }
        return Err(WorldCommitPortError::new("durable-write-conflict", "existing immutable object bytes differ"));
    }
    let mut file = namespace
        .open_database_file(path)
        .map_err(|e| WorldCommitPortError::new("durable-write-open", e.to_string()))?;
    file.set_len(0).map_err(|e| WorldCommitPortError::new("durable-write-truncate", e.to_string()))?;
    file.seek(std::io::SeekFrom::Start(0))
        .map_err(|e| WorldCommitPortError::new("durable-write-seek", e.to_string()))?;
    file.write_all(bytes).map_err(|e| WorldCommitPortError::new("durable-write-bytes", e.to_string()))?;
    file.sync_all().map_err(|e| WorldCommitPortError::new("durable-write-sync", e.to_string()))?;
    let readback = namespace
        .read(path, max_bytes)
        .map_err(|e| WorldCommitPortError::new("durable-write-readback", e.to_string()))?;
    if readback != bytes {
        return Err(WorldCommitPortError::new(
            "durable-write-readback-mismatch",
            "readback bytes differ from supplied immutable object",
        ));
    }
    Ok(())
}

fn store_bounds() -> molten_core::world_commit::WorldCommitBounds {
    molten_core::world_commit::WorldCommitBounds {
        max_parents: molten_core::world_commit::MAX_WORLD_COMMIT_PARENTS,
        max_roots: molten_core::world_commit::MAX_WORLD_COMMIT_ROOTS,
        max_revision_fences: molten_core::world_commit::MAX_WORLD_COMMIT_REVISION_FENCES,
        max_closure_objects: molten_core::world_commit::MAX_WORLD_COMMIT_CLOSURE_OBJECTS,
    }
}

fn port_to_molten(error: WorldCommitPortError) -> molten_node_host::error::Failure {
    molten_node_host::error::Failure::invalid_harness(format!("local world commit store failed: {error}"))
}
