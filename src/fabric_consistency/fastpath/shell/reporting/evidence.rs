//! The fast path's bounded evidence ledger, beside the base replica's `ReplicaLedger`.
//!
//! Every record is the canonical material of one `EvidenceRecord`, identified by BLAKE3 over its
//! packed Preserves bytes through `crate::codec`. The first record is the admission
//! decision; every later record names it. Records are aggregate or view-boundary evidence only:
//! there is no record per acknowledgement, frame, or heartbeat. A record that fails offline
//! validation against the descriptor's resource envelope is refused, and a full ledger saturates
//! rather than growing.

type Material = molten_fastpath_core::acceleration::ledger::Material;
type Record = molten_fastpath_core::acceleration::ledger::EvidenceRecord;
type Payload = molten_fastpath_core::acceleration::ledger::EvidencePayload;
type Scope = molten_fastpath_core::acceleration::ledger::EvidenceScope;
type Envelope = molten_fastpath_core::acceleration::blueprint::ResourceEnvelope;

/// The most records one fast-path ledger holds.
pub const MAX_FAST_PATH_EVIDENCE_RECORDS: usize = 256;

/// The canonical Preserves value of evidence material.
pub fn material_value(material: &Material) -> preserves::IOValue {
    match material {
        Material::Record { label, fields } => crate::codec::record(label, fields.iter().map(material_value).collect()),
        Material::Symbol(symbol) => crate::codec::symbol(symbol),
        Material::Text(text) => crate::codec::string(text),
        Material::Count(count) => crate::codec::u64_value(*count),
        Material::Flag(flag) => crate::codec::bool_value(crate::codec::BooleanAtom::from(*flag)),
        Material::Sequence(items) => crate::codec::sequence(items.iter().map(material_value).collect()),
    }
}

/// The canonical bytes and ref of one evidence record.
// r[impl molten.consensus.fast_path_acceleration.evidence]
pub fn record_identity(record: &Record) -> crate::failures::Result<(Vec<u8>, String)> {
    let bytes = crate::codec::canonical_bytes(&material_value(&record.canonical_material()))?;
    let record_ref = crate::codec::content_ref_from_bytes(&bytes);
    Ok((bytes, record_ref))
}

/// The ledger ref: the canonical hash of the ordered record refs.
pub fn ledger_ref<'a>(record_refs: impl Iterator<Item = &'a str>) -> crate::failures::Result<String> {
    crate::codec::canonical_hash(&crate::codec::record("fastpath-evidence-ledger-v1", vec![crate::codec::sequence(
        record_refs.map(crate::codec::string).collect(),
    )]))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LedgerEntry {
    pub record: Record,
    pub bytes: Vec<u8>,
    pub record_ref: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FastPathLedger {
    scope: Scope,
    resources: Envelope,
    non_claims: std::collections::BTreeSet<String>,
    admission_ref: Option<String>,
    entries: Vec<LedgerEntry>,
    refused: u64,
    is_saturated: bool,
}

impl FastPathLedger {
    pub fn new(scope: Scope, resources: Envelope, non_claims: std::collections::BTreeSet<String>) -> Self {
        Self {
            scope,
            resources,
            non_claims,
            admission_ref: None,
            entries: Vec::new(),
            refused: 0,
            is_saturated: false,
        }
    }

    pub fn entries(&self) -> &[LedgerEntry] {
        &self.entries
    }

    pub fn resources(&self) -> Envelope {
        self.resources
    }

    pub fn refused(&self) -> u64 {
        self.refused
    }

    pub fn is_saturated(&self) -> bool {
        self.is_saturated
    }

    pub fn ledger_ref(&self) -> crate::failures::Result<String> {
        ledger_ref(self.entries.iter().map(|entry| entry.record_ref.as_str()))
    }

    /// Append one payload, linked to the admission record. The admission record itself must come
    /// first and exactly once; an invalid record is refused and counted, never stored.
    // r[impl molten.consensus.fast_path_acceleration.evidence]
    pub fn append(&mut self, payload: Payload) -> crate::failures::Result<Option<String>> {
        let is_admission = matches!(payload, Payload::Admission(_));
        if is_admission == self.admission_ref.is_some() {
            return Err(crate::failures::Failure::invalid_harness(
                "fast-path evidence ledger requires exactly one admission record, first",
            ));
        }
        let record = Record {
            scope: self.scope.clone(),
            admission_ref: self.admission_ref.clone(),
            payload,
            non_claims: self.non_claims.clone(),
        };
        if !record.validate(&self.resources).is_empty() {
            self.refused = self.refused.saturating_add(1);
            return Ok(None);
        }
        if self.entries.len() >= MAX_FAST_PATH_EVIDENCE_RECORDS {
            self.is_saturated = true;
            return Ok(None);
        }
        let (bytes, record_ref) = record_identity(&record)?;
        if is_admission {
            self.admission_ref = Some(record_ref.clone());
        }
        self.entries.push(LedgerEntry {
            record,
            bytes,
            record_ref: record_ref.clone(),
        });
        debug_assert!(self.admission_ref.is_some());
        debug_assert!(self.entries.len() <= MAX_FAST_PATH_EVIDENCE_RECORDS);
        Ok(Some(record_ref))
    }
}
