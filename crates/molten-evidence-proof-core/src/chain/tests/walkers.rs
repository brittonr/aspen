// r[verify molten.evidence_gates.no_std_evidence_proof_kernel]
//! The chain walkers over an in-memory store, including a store that fails mid-walk.

use super::super::*;

/// A store failure as a shell adapter would report it: its own type and class.
#[derive(Debug, Clone, PartialEq, Eq)]
struct StoreFault(String);

impl core::fmt::Display for StoreFault {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(formatter, "io error: {}", self.0)
    }
}

#[derive(Default)]
struct MemoryStore {
    artifacts: std::collections::BTreeMap<String, molten_preserves_core::model::PackedValue>,
    /// Reads succeed until this many have been served; later reads fail with an I/O fault.
    read_budget: Option<usize>,
    reads: std::cell::Cell<usize>,
}

impl ChainArtifactStore for MemoryStore {
    type Error = StoreFault;

    fn read(&self, artifact_ref: &str) -> Result<molten_preserves_core::model::PackedValue, StoreFault> {
        let served = self.reads.get();
        self.reads.set(served + 1);
        if self.read_budget.is_some_and(|budget| served >= budget) {
            return Err(StoreFault("disk read failed".to_owned()));
        }
        self.artifacts
            .get(artifact_ref)
            .cloned()
            .ok_or_else(|| StoreFault(format!("missing {artifact_ref}")))
    }

    fn import(&mut self, value: &molten_preserves_core::model::PackedValue) -> Result<String, StoreFault> {
        let artifact_ref = molten_preserves_core::build::canonical_hash(value);
        self.artifacts.insert(artifact_ref.clone(), value.clone());
        Ok(artifact_ref)
    }

    fn list(&self) -> Result<Vec<ChainArtifactEntry>, StoreFault> {
        Ok(self
            .artifacts
            .iter()
            .map(|(artifact_ref, value)| ChainArtifactEntry {
                artifact_ref: artifact_ref.clone(),
                artifact_kind: kind(value),
            })
            .collect())
    }
}

fn kind(value: &molten_preserves_core::model::PackedValue) -> String {
    let molten_preserves_core::model::PackedValue::Record(record) = value else {
        return "artifact".to_owned();
    };
    let label = record.label.as_symbol().unwrap_or("artifact");
    label.trim_end_matches("-v1").trim_end_matches("-v2").to_owned()
}

fn scope() -> ChainScope {
    ChainScope::new("release", "aspen", "2026")
}

fn key_ref() -> String {
    molten_preserves_core::build::canonical_hash(&molten_preserves_core::build::string("producer-key"))
}

fn store_payload(store: &mut MemoryStore, label: &str) -> String {
    let payload =
        molten_preserves_core::build::record("payload-fixture", vec![molten_preserves_core::build::string(label)]);
    store.import(&payload).expect("import payload")
}

fn append(store: &mut MemoryStore, previous: Option<&ChainLink>, label: &str) -> ChainLink {
    let payload = ChainPayload::new("fixture", store_payload(store, label), "fixture-schema");
    let producer = ChainProducer::new("producer", key_ref());
    let trellis_input = molten_preserves_core::build::canonical_hash(&molten_preserves_core::build::string(label));
    let input = match previous {
        Some(previous) => ChainLinkInput::append(previous, payload, Vec::new(), producer, trellis_input),
        None => ChainLinkInput::genesis(scope(), payload, Vec::new(), producer, trellis_input),
    };
    let value = chain_link_value(&input);
    let appended = append_chain_link(store, &value).expect("append link");
    assert_eq!(appended.receipt_ref, molten_preserves_core::build::canonical_hash(&appended.receipt_value));
    parse_chain_link(&value).expect("parse link")
}

#[test]
fn append_and_verify_a_two_link_chain() {
    let mut store = MemoryStore::default();
    let genesis = append(&mut store, None, "a");
    let next = append(&mut store, Some(&genesis), "b");
    let verified = verify_chain_segment(&mut store, &scope(), Some(&genesis.link_ref), Some(&next.link_ref))
        .expect("verify segment");
    assert_eq!(verified.decision, "pass");
    assert_eq!(verified.verified_links, vec![genesis.link_ref.clone(), next.link_ref.clone()]);
    assert_eq!(verified.predicate_receipt_refs.len(), 4);
    let index = build_chain_index(&store).expect("index");
    assert_eq!(index.heads_for_chain(&scope()), vec![next.link_ref]);
}

#[test]
fn rival_append_is_refused_and_a_retained_fork_is_recorded() {
    let mut store = MemoryStore::default();
    let genesis = append(&mut store, None, "a");
    append(&mut store, Some(&genesis), "b");
    let rival = ChainLinkInput::append(
        &genesis,
        ChainPayload::new("fixture", store_payload(&mut store, "c"), "fixture-schema"),
        Vec::new(),
        ChainProducer::new("producer", key_ref()),
        molten_preserves_core::build::canonical_hash(&molten_preserves_core::build::string("c")),
    );
    let refused = append_chain_link(&mut store, &chain_link_value(&rival)).expect_err("fork append denied");
    assert!(
        matches!(&refused, ChainError::Evidence(EvidenceError::Invalid(message)) if message.starts_with("unexpected fork for parent"))
    );

    let rival_value = chain_link_value(&rival);
    store.import(&rival_value).expect("raw import of a rival link");
    let retained =
        verify_chain_segment_with_policy(&mut store, &scope(), None, None, ChainForkPolicy::RetainForkEvidence)
            .expect("verify retained fork");
    assert_eq!(retained.decision, "pass");
    assert!(retained.diagnostics.iter().any(|diagnostic| diagnostic.kind == "fork"));
    assert!(!build_chain_index(&store).expect("index").fork_evidence_for_chain(&scope()).is_empty());
    let rejected = verify_chain_segment(&mut store, &scope(), None, None).expect("verify rejected fork");
    assert_eq!(rejected.decision, "fail");
}

#[test]
fn store_failure_mid_walk_keeps_its_class() {
    let mut store = MemoryStore::default();
    let genesis = append(&mut store, None, "a");
    append(&mut store, Some(&genesis), "b");
    store.reads.set(0);
    store.read_budget = Some(1);
    let failed = verify_chain_segment(&mut store, &scope(), None, None).expect_err("index read fails");
    assert_eq!(failed, ChainError::Store(StoreFault("disk read failed".to_owned())));
    assert_eq!(failed.to_string(), "io error: disk read failed");
}

#[test]
fn unavailable_payload_fails_closed_as_missing_evidence() {
    let mut store = MemoryStore::default();
    let genesis = append(&mut store, None, "a");
    store.artifacts.remove(&genesis.payload.artifact_ref);
    let verified = verify_chain_segment(&mut store, &scope(), None, None).expect("verify");
    assert_eq!(verified.decision, "fail");
    let missing = verified.diagnostics.iter().find(|diagnostic| diagnostic.kind == "missing-payload").expect("diag");
    assert!(missing.detail.starts_with("payload ref is unavailable in the ledger: io error: missing blake3:"));
}
