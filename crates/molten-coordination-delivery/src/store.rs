use molten_core::coordination_delivery::*;
use redb::ReadableDatabase;
use redb::ReadableTable;

use super::*;

const DELIVERY_STATE_TABLE: redb::TableDefinition<&str, &[u8]> =
    redb::TableDefinition::new("coordination_delivery_states_v1");
const MAX_QUEUE_ID_BYTES: usize = 192;

#[octet::sealed_enum]
pub enum CommitKind {
    AlreadyApplied,
    Stale,
    Applied,
}

pub struct CommitArgs<'a, P> {
    pub key: &'a str,
    pub requested_engine_epoch: u64,
    pub expected_revision: u64,
    pub expected_state_ref: Option<&'a str>,
    pub next: &'a P,
}

pub struct CommitSpec {
    pub database_file: &'static str,
    pub state_table: redb::TableDefinition<'static, &'static str, &'static [u8]>,
    pub extra_tables: &'static [redb::TableDefinition<'static, &'static str, &'static [u8]>],
    pub max_state_bytes: usize,
    pub initial_revision: u64,
    pub namespace_error: (&'static str, &'static str),
    pub epoch_error: (&'static str, &'static str),
    pub encode_bound_error: (&'static str, &'static str),
    pub decode_bound_error: (&'static str, &'static str),
    pub redb_code: &'static str,
    pub node_state_code: &'static str,
}

pub trait CommitAdapter {
    type Published: PartialEq;
    type Observation;
    type Error;

    const SPEC: CommitSpec;

    fn validate_key(key: &str) -> std::result::Result<(), Self::Error>;
    fn validate_published(published: &Self::Published) -> std::result::Result<(), Self::Error>;
    fn revision_and_ref(published: &Self::Published) -> (u64, &str);
    fn encode_state(published: &Self::Published) -> std::result::Result<Vec<u8>, Self::Error>;
    fn decode_state(bytes: &[u8]) -> std::result::Result<Self::Published, Self::Error>;
    fn observation(kind: CommitKind, engine_epoch: u64, observed_state_ref: Option<String>) -> Self::Observation;
    fn error(code: &'static str, detail: impl Into<String>) -> Self::Error;
}

pub struct CommitEngine<A> {
    database: redb::Database,
    engine_epoch: u64,
    _adapter: std::marker::PhantomData<A>,
}

impl<A: CommitAdapter> CommitEngine<A> {
    pub fn open(
        storage: &molten_node_host::node_state::Scope,
        engine_epoch: u64,
    ) -> std::result::Result<Self, A::Error> {
        if storage.kind() != molten_node_host::node_state::NamespaceKind::Storage {
            return Err(A::error(A::SPEC.namespace_error.0, A::SPEC.namespace_error.1));
        }
        if engine_epoch == 0 {
            return Err(A::error(A::SPEC.epoch_error.0, A::SPEC.epoch_error.1));
        }
        let path = molten_node_host::node_state::RelativePath::parse(A::SPEC.database_file)
            .map_err(|err| A::error(A::SPEC.node_state_code, err.to_string()))?;
        let file = storage
            .open_database_file(&path)
            .map_err(|err| A::error(A::SPEC.node_state_code, err.to_string()))?;
        let database = redb::Database::builder()
            .create_file(file)
            .map_err(|err| A::error(A::SPEC.redb_code, err.to_string()))?;
        Self::initialize(&database)?;
        debug_assert_eq!(storage.kind(), molten_node_host::node_state::NamespaceKind::Storage);
        debug_assert_ne!(engine_epoch, 0);
        Ok(Self {
            database,
            engine_epoch,
            _adapter: std::marker::PhantomData,
        })
    }

    pub fn database(&self) -> &redb::Database {
        &self.database
    }

    pub fn load(&self, key: &str) -> std::result::Result<Option<A::Published>, A::Error> {
        A::validate_key(key)?;
        let read = self.database.begin_read().map_err(Self::redb_err)?;
        let table = read.open_table(A::SPEC.state_table).map_err(Self::redb_err)?;
        table
            .get(key)
            .map_err(Self::redb_err)?
            .map(|guard| Self::decode_published(guard.value()))
            .transpose()
    }

    pub fn compare_and_commit(
        &mut self,
        args: CommitArgs<'_, A::Published>,
    ) -> std::result::Result<A::Observation, A::Error> {
        A::validate_key(args.key)?;
        A::validate_published(args.next)?;
        let write = self.database.begin_write().map_err(Self::redb_err)?;
        let observed = {
            let table = write.open_table(A::SPEC.state_table).map_err(Self::redb_err)?;
            table
                .get(args.key)
                .map_err(Self::redb_err)?
                .map(|guard| Self::decode_published(guard.value()))
                .transpose()?
        };
        let next_ref = A::revision_and_ref(args.next).1;
        if observed.as_ref() == Some(args.next) {
            return Ok(A::observation(CommitKind::AlreadyApplied, self.engine_epoch, Some(next_ref.to_string())));
        }
        if args.requested_engine_epoch != self.engine_epoch
            || !Self::expected_matches(args.expected_revision, args.expected_state_ref, observed.as_ref())
        {
            let observed_ref = observed.as_ref().map(|published| A::revision_and_ref(published).1.to_string());
            return Ok(A::observation(CommitKind::Stale, self.engine_epoch, observed_ref));
        }
        let bytes = Self::encode_published(args.next)?;
        {
            let mut table = write.open_table(A::SPEC.state_table).map_err(Self::redb_err)?;
            table.insert(args.key, bytes.as_slice()).map_err(Self::redb_err)?;
        }
        write.commit().map_err(Self::redb_err)?;
        debug_assert_eq!(args.requested_engine_epoch, self.engine_epoch);
        debug_assert!(bytes.len() <= A::SPEC.max_state_bytes);
        Ok(A::observation(CommitKind::Applied, self.engine_epoch, Some(next_ref.to_string())))
    }

    fn initialize(database: &redb::Database) -> std::result::Result<(), A::Error> {
        let write = database.begin_write().map_err(Self::redb_err)?;
        {
            let _table = write.open_table(A::SPEC.state_table).map_err(Self::redb_err)?;
            for extra in A::SPEC.extra_tables {
                let _extra = write.open_table(*extra).map_err(Self::redb_err)?;
            }
        }
        write.commit().map_err(Self::redb_err)
    }

    fn encode_published(published: &A::Published) -> std::result::Result<Vec<u8>, A::Error> {
        A::validate_published(published)?;
        let bytes = A::encode_state(published)?;
        if bytes.len() > A::SPEC.max_state_bytes {
            return Err(A::error(A::SPEC.encode_bound_error.0, A::SPEC.encode_bound_error.1));
        }
        Ok(bytes)
    }

    fn decode_published(bytes: &[u8]) -> std::result::Result<A::Published, A::Error> {
        if bytes.len() > A::SPEC.max_state_bytes {
            return Err(A::error(A::SPEC.decode_bound_error.0, A::SPEC.decode_bound_error.1));
        }
        A::decode_state(bytes)
    }

    fn expected_matches(
        expected_revision: u64,
        expected_state_ref: Option<&str>,
        observed: Option<&A::Published>,
    ) -> bool {
        match (expected_state_ref, observed) {
            (None, None) => expected_revision == A::SPEC.initial_revision,
            (Some(expected_ref), Some(observed)) => {
                let (observed_revision, observed_ref) = A::revision_and_ref(observed);
                expected_revision == observed_revision && expected_ref == observed_ref
            }
            _ => false,
        }
    }

    fn redb_err(error: impl std::fmt::Display) -> A::Error {
        A::error(A::SPEC.redb_code, error.to_string())
    }
}

struct Adapter;

impl CommitAdapter for Adapter {
    type Published = PublishedState;
    type Observation = CommitObservation;
    type Error = PortError;

    const SPEC: CommitSpec = CommitSpec {
        database_file: "coordination-delivery.redb",
        state_table: DELIVERY_STATE_TABLE,
        extra_tables: &[],
        max_state_bytes: 4_194_304,
        initial_revision: INITIAL_DELIVERY_REVISION,
        namespace_error: ("delivery-storage-namespace", "coordination delivery store requires the storage namespace"),
        epoch_error: ("delivery-engine-epoch", "coordination delivery engine epoch must be positive"),
        encode_bound_error: ("delivery-state-bound", "coordination delivery state exceeds its byte bound"),
        decode_bound_error: ("delivery-state-bound", "stored coordination delivery state exceeds its byte bound"),
        redb_code: "delivery-redb",
        node_state_code: "delivery-node-state",
    };

    fn validate_key(key: &str) -> PortResult<()> {
        if key.is_empty()
            || key.len() > MAX_QUEUE_ID_BYTES
            || !key.bytes().all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b':'))
        {
            return Err(Self::error("delivery-queue-id", "coordination delivery queue id is invalid"));
        }
        Ok(())
    }

    fn validate_published(published: &PublishedState) -> PortResult<()> {
        if published.state_ref != identify_dispatch_state(&published.state)
            || published.revision != published.state.revision
        {
            return Err(Self::error(
                "delivery-state-identity",
                "coordination delivery state identity or revision does not match",
            ));
        }
        Ok(())
    }

    fn revision_and_ref(published: &PublishedState) -> (u64, &str) {
        (published.revision, &published.state_ref)
    }

    fn encode_state(published: &PublishedState) -> PortResult<Vec<u8>> {
        serde_json::to_vec(&published.state).map_err(|err| Self::error("delivery-state-codec", err.to_string()))
    }

    fn decode_state(bytes: &[u8]) -> PortResult<PublishedState> {
        let state = serde_json::from_slice::<DispatchLedger>(bytes)
            .map_err(|err| Self::error("delivery-state-codec", err.to_string()))?;
        Ok(PublishedState::from_state(state))
    }

    fn observation(kind: CommitKind, engine_epoch: u64, observed_state_ref: Option<String>) -> CommitObservation {
        let disposition = match kind {
            CommitKind::AlreadyApplied => CommitDisposition::AlreadyApplied,
            CommitKind::Stale => CommitDisposition::Stale,
            CommitKind::Applied => CommitDisposition::Applied,
        };
        CommitObservation {
            disposition,
            currentness: DispatchCurrentness::Linearizable,
            durability: DurabilityOutcome::Durable,
            engine_epoch,
            observed_state_ref,
        }
    }

    fn error(code: &'static str, detail: impl Into<String>) -> PortError {
        PortError::new(code, detail, OutcomeCertainty::Known)
    }
}

pub struct Local {
    inner: CommitEngine<Adapter>,
}

impl Local {
    pub fn open(storage: &molten_node_host::node_state::Scope, engine_epoch: u64) -> PortResult<Self> {
        Ok(Self {
            inner: CommitEngine::open(storage, engine_epoch)?,
        })
    }
}

impl DeliveryCommitPort for Local {
    fn load(&self, queue_id: &str) -> PortResult<Option<PublishedState>> {
        self.inner.load(queue_id)
    }

    fn compare_and_commit(&mut self, request: &CommitRequest) -> PortResult<CommitObservation> {
        self.inner.compare_and_commit(CommitArgs {
            key: request.queue_id.as_str(),
            requested_engine_epoch: request.requested_engine_epoch,
            expected_revision: request.expected.revision,
            expected_state_ref: request.expected.state_ref.as_deref(),
            next: &request.next,
        })
    }
}
