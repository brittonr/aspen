pub(crate) mod completion;

use molten_core::addressable_actor::*;

use super::*;

const ACTOR_STATE_TABLE: redb::TableDefinition<&str, &[u8]> = redb::TableDefinition::new("addressable_actor_states_v1");
const MAX_ACTOR_STATE_BYTES: usize = 2_097_152;

struct Adapter;

impl crate::coordination_delivery::store::CommitAdapter for Adapter {
    type Published = PublishedState;
    type Observation = CommitObservation;
    type Error = PortError;

    const SPEC: crate::coordination_delivery::store::CommitSpec = crate::coordination_delivery::store::CommitSpec {
        database_file: "addressable-actor.redb",
        state_table: ACTOR_STATE_TABLE,
        extra_tables: &[completion::COMPLETION_TABLE],
        max_state_bytes: MAX_ACTOR_STATE_BYTES,
        initial_revision: ADDRESSABLE_ACTOR_INITIAL_REVISION,
        namespace_error: ("actor-storage-namespace", "addressable actor store requires the storage namespace"),
        epoch_error: ("actor-engine-epoch", "addressable actor engine epoch must be positive"),
        encode_bound_error: ("actor-state-bound", "addressable actor state exceeds its byte bound"),
        decode_bound_error: ("actor-state-bound", "stored addressable actor state exceeds its byte bound"),
        redb_code: "actor-redb",
        node_state_code: "actor-node-state",
    };

    fn validate_key(key: &str) -> PortResult<()> {
        if !valid_reference(key) {
            return Err(port_error(ErrorCode("actor-key-ref"), "addressable actor key reference is invalid"));
        }
        Ok(())
    }

    fn validate_published(published: &PublishedState) -> PortResult<()> {
        let is_valid_state =
            validate_entity_state(&published.state).is_empty() && !published.state.actor_key_ref.is_empty();
        let is_identity_match = published.state_ref == identify_entity_state(&published.state)
            && published.revision == published.state.revision;
        if !is_valid_state || !is_identity_match {
            return Err(port_error(
                ErrorCode("actor-state-identity"),
                "addressable actor state identity or revision does not match",
            ));
        }
        Ok(())
    }

    fn revision_and_ref(published: &PublishedState) -> (u64, &str) {
        (published.revision, &published.state_ref)
    }

    fn encode_state(published: &PublishedState) -> PortResult<Vec<u8>> {
        serde_json::to_vec(&published.state).map_err(codec_error)
    }

    fn decode_state(bytes: &[u8]) -> PortResult<PublishedState> {
        let state = serde_json::from_slice::<EntityLedger>(bytes).map_err(codec_error)?;
        if !validate_entity_state(&state).is_empty() {
            return Err(port_error(ErrorCode("actor-state-validation"), "stored addressable actor state is invalid"));
        }
        Ok(PublishedState::from_state(state))
    }

    fn observation(
        kind: crate::coordination_delivery::store::CommitKind,
        engine_epoch: u64,
        observed_state_ref: Option<String>,
    ) -> CommitObservation {
        let disposition = match kind {
            crate::coordination_delivery::store::CommitKind::AlreadyApplied => CommitDisposition::AlreadyApplied,
            crate::coordination_delivery::store::CommitKind::Stale => CommitDisposition::Stale,
            crate::coordination_delivery::store::CommitKind::Applied => CommitDisposition::Applied,
        };
        CommitObservation {
            disposition,
            currentness: CommitCurrentness::Linearizable,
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
    inner: crate::coordination_delivery::store::CommitEngine<Adapter>,
}

impl Local {
    pub fn open(storage: &molten_node_host::node_state::Scope, engine_epoch: u64) -> PortResult<Self> {
        Ok(Self {
            inner: crate::coordination_delivery::store::CommitEngine::open(storage, engine_epoch)?,
        })
    }

    fn database(&self) -> &redb::Database {
        self.inner.database()
    }
}

impl ActorCommitPort for Local {
    fn load(&self, actor_key_ref: &str) -> PortResult<Option<PublishedState>> {
        self.inner.load(actor_key_ref)
    }

    fn compare_and_commit(&mut self, request: &CommitRequest) -> PortResult<CommitObservation> {
        self.inner.compare_and_commit(crate::coordination_delivery::store::CommitArgs {
            key: request.actor_key_ref.as_str(),
            requested_engine_epoch: request.requested_engine_epoch,
            expected_revision: request.expected.revision,
            expected_state_ref: request.expected.state_ref.as_deref(),
            next: &request.next,
        })
    }
}

fn redb_error(error: impl std::fmt::Display) -> PortError {
    PortError::new("actor-redb", error.to_string(), OutcomeCertainty::Known)
}

fn codec_error(error: impl std::fmt::Display) -> PortError {
    PortError::new("actor-state-codec", error.to_string(), OutcomeCertainty::Known)
}

struct ErrorCode(&'static str);

fn port_error(code: ErrorCode, detail: &'static str) -> PortError {
    PortError::new(code.0, detail, OutcomeCertainty::Known)
}
