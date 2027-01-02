//! The fast path's evidence run directory and its offline verifier.
//!
//! A run directory holds one canonical file per ledger record and a manifest naming every record
//! ref in order, the ledger ref, and the resource envelope the records were validated against.
//! The verifier needs nothing but the directory: it re-derives every record ref from the bytes,
//! the ledger ref from the record refs, binds every record to the one admission record, requires
//! every non-claim, and re-checks each recovery record (resumed view ahead, distinct recovered
//! operations within the envelope's recovery bound, the marker after the recovered set) and each
//! rollback record (both refs present, the acceleration left disabled), and each benchmark record
//! (a loopback, environment-unbound, non-claim run against an unaccepted threshold set, with no
//! benefit or non-regression verdict).

use preserves::ValueImpl;

type Value = preserves::Value<preserves::IOValue>;
type Issue = molten_fastpath_core::acceleration::ledger::EvidenceIssue;

pub const FAST_PATH_RUN_SCHEMA: &str = "molten.consensus.fastpath-evidence-run.v1";
const RUN_DIRECTORY: &str = "fastpath-evidence";
const MANIFEST_FILE: &str = "fastpath-evidence/manifest.preserves";
const MAX_RUN_FILE_BYTES: u64 = 1_048_576;
const MANIFEST_ARITY: usize = 5;
const ENVELOPE_ARITY: usize = 3;
const RECORD_ARITY: usize = 5;
const RECOVERY_ARITY: usize = 6;
const ROLLBACK_ARITY: usize = 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum RunIssue {
    AdmissionMissing,
    LedgerRefMismatch,
    RecordBound,
    AdmissionLink(usize),
    NonClaimMissing(usize),
    RecordMalformed(usize),
    RecordRefMismatch(usize),
    RecordUnreadable(usize),
    Recovery(usize, Issue),
    Benchmark(usize, Issue),
    Rollback(usize, Issue),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunVerification {
    pub record_refs: Vec<String>,
    pub ledger_ref: String,
    pub issues: Vec<RunIssue>,
}

impl RunVerification {
    pub fn is_valid(&self) -> bool {
        self.issues.is_empty()
    }
}

fn path(value: &str) -> crate::failures::Result<molten_node_host::node_state::RelativePath> {
    molten_node_host::node_state::RelativePath::parse(value)
}

fn record_path(sequence: usize) -> crate::failures::Result<molten_node_host::node_state::RelativePath> {
    path(&format!("{RUN_DIRECTORY}/record-{sequence:04}.preserves"))
}

/// Write `ledger` as a run directory in `storage` and return the manifest's content ref.
// r[impl molten.consensus.fast_path_acceleration.evidence]
pub fn write_run(
    storage: &molten_node_host::node_state::Scope,
    ledger: &super::super::FastPathLedger,
) -> crate::failures::Result<String> {
    storage.create_dir_all(&path(RUN_DIRECTORY)?)?;
    for (sequence, entry) in ledger.entries().iter().enumerate() {
        storage.write(&record_path(sequence)?, &entry.bytes)?;
    }
    let resources = ledger.resources();
    let refs = ledger.entries().iter().map(|entry| crate::codec::string(&entry.record_ref)).collect();
    let manifest = crate::codec::canonical_bytes(&crate::codec::record("fastpath-evidence-run-v1", vec![
        crate::codec::string(FAST_PATH_RUN_SCHEMA),
        crate::codec::record("resource-envelope", vec![
            crate::codec::u64_value(u64::from(resources.max_inflight_fast_attempts)),
            crate::codec::u64_value(u64::from(resources.max_recovery_set)),
            crate::codec::u64_value(u64::from(resources.max_fanout_per_attempt)),
        ]),
        crate::codec::sequence(refs),
        crate::codec::string(ledger.ledger_ref()?),
        crate::codec::bool_value(crate::codec::BooleanAtom::from(ledger.is_saturated())),
    ]))?;
    storage.write(&path(MANIFEST_FILE)?, &manifest)?;
    debug_assert!(!manifest.is_empty());
    debug_assert!(ledger.entries().len() <= super::super::MAX_FAST_PATH_EVIDENCE_RECORDS);
    Ok(crate::codec::content_ref_from_bytes(&manifest))
}

/// Verify a run directory offline. A missing or malformed manifest is an error; every problem in
/// the records it names is reported as an issue.
// r[impl molten.consensus.fast_path_acceleration.evidence]
pub fn check_run(storage: &molten_node_host::node_state::Scope) -> crate::failures::Result<RunVerification> {
    let manifest = crate::codec::strict_canonical_decode(&storage.read(&path(MANIFEST_FILE)?, MAX_RUN_FILE_BYTES)?)?;
    let fields = super::super::framing::codec::fields(&manifest.value, "fastpath-evidence-run-v1", MANIFEST_ARITY)?;
    if super::super::framing::codec::string_of(&fields[0], "run schema")? != FAST_PATH_RUN_SCHEMA {
        return Err(crate::failures::Failure::invalid_harness("unsupported fast-path evidence run schema"));
    }
    let envelope = super::super::framing::codec::fields(&fields[1], "resource-envelope", ENVELOPE_ARITY)?;
    let max_recovery_set = super::super::framing::codec::count_of(&envelope[1], "run recovery bound")?;
    let record_refs: Vec<String> = super::super::framing::codec::items_of(&fields[2], "run record refs")?
        .as_slice()
        .iter()
        .map(|value| super::super::framing::codec::string_of(value, "run record ref"))
        .collect::<crate::failures::Result<_>>()?;
    let ledger_ref = super::super::framing::codec::string_of(&fields[3], "run ledger ref")?;
    let is_ledger_mismatch =
        super::super::ledger_ref(record_refs.as_slice().iter().map(|record_ref| record_ref.as_str()))? != ledger_ref;
    let checks = RecordChecks {
        admission_ref: record_refs.first().cloned(),
        max_recovery_set,
    };
    let run_issues = [
        (record_refs.len() > super::super::MAX_FAST_PATH_EVIDENCE_RECORDS).then_some(RunIssue::RecordBound),
        is_ledger_mismatch.then_some(RunIssue::LedgerRefMismatch),
    ];
    let record_issues = record_refs
        .as_slice()
        .iter()
        .enumerate()
        .flat_map(|(sequence, expected)| checks.check(storage, sequence, expected));
    let issues = run_issues
        .into_iter()
        .flatten()
        .chain(record_issues)
        .chain(record_refs.is_empty().then_some(RunIssue::AdmissionMissing))
        .collect();
    debug_assert!(!ledger_ref.is_empty());
    debug_assert_eq!(checks.max_recovery_set, max_recovery_set);
    Ok(RunVerification {
        record_refs,
        ledger_ref,
        issues,
    })
}

struct RecordChecks {
    admission_ref: Option<String>,
    max_recovery_set: u64,
}

impl RecordChecks {
    fn check(&self, storage: &molten_node_host::node_state::Scope, sequence: usize, expected: &str) -> Vec<RunIssue> {
        let Ok(bytes) = record_path(sequence).and_then(|path| storage.read(&path, MAX_RUN_FILE_BYTES)) else {
            return vec![RunIssue::RecordUnreadable(sequence)];
        };
        if crate::codec::content_ref_from_bytes(&bytes) != expected {
            return vec![RunIssue::RecordRefMismatch(sequence)];
        }
        self.check_fields(&bytes, sequence).unwrap_or_else(|_| vec![RunIssue::RecordMalformed(sequence)])
    }

    fn check_fields(&self, bytes: &[u8], sequence: usize) -> crate::failures::Result<Vec<RunIssue>> {
        let decoded = crate::codec::strict_canonical_decode(bytes)?;
        let fields =
            super::super::framing::codec::fields(&decoded.value, "fastpath-acceleration-evidence", RECORD_ARITY)?;
        let schema = super::super::framing::codec::string_of(&fields[0], "evidence schema")?;
        if schema != molten_fastpath_core::acceleration::ledger::EVIDENCE_SCHEMA {
            return Ok(vec![RunIssue::RecordMalformed(sequence)]);
        }
        let mut issues = Vec::new();
        let link = admission_link(&fields[2])?;
        let is_first = sequence == 0;
        let is_linked = if is_first {
            link.is_none()
        } else {
            link.is_some() && link == self.admission_ref
        };
        let is_admission = fields[3].collect_simple_record("admission", None).is_some();
        if !is_linked || is_admission != is_first {
            issues.push(RunIssue::AdmissionLink(sequence));
        }
        let non_claims: std::collections::BTreeSet<String> =
            super::super::framing::codec::items_of(&fields[4], "non-claims")?
                .as_slice()
                .iter()
                .map(|value| super::super::framing::codec::string_of(value, "non-claim"))
                .collect::<crate::failures::Result<_>>()?;
        let is_missing_non_claim = molten_fastpath_core::acceleration::blueprint::required_non_claims()
            .iter()
            .any(|required| !non_claims.contains(*required));
        if is_missing_non_claim {
            issues.push(RunIssue::NonClaimMissing(sequence));
        }
        issues.extend(self.recovery_issues(&fields[3])?.into_iter().map(|issue| RunIssue::Recovery(sequence, issue)));
        issues.extend(rollback_issues(&fields[3])?.into_iter().map(|issue| RunIssue::Rollback(sequence, issue)));
        issues.extend(benchmark_issues(&fields[3])?.into_iter().map(|issue| RunIssue::Benchmark(sequence, issue)));
        debug_assert_eq!(schema, molten_fastpath_core::acceleration::ledger::EVIDENCE_SCHEMA);
        debug_assert_eq!(fields.len(), RECORD_ARITY);
        Ok(issues)
    }

    /// The recovery record's own checks, re-derived from its canonical fields.
    fn recovery_issues(&self, payload: &Value) -> crate::failures::Result<Vec<Issue>> {
        let Some(fields) = payload.collect_simple_record("recovery", Some(RECOVERY_ARITY)) else {
            return Ok(Vec::new());
        };
        let fields: Vec<Value> = fields.iter().collect();
        let last_normal_view = super::super::framing::codec::count_of(&fields[0], "recovery last normal view")?;
        let resumed_view = super::super::framing::codec::count_of(&fields[1], "recovery resumed view")?;
        let ordered = super::super::framing::codec::items_of(&fields[3], "recovered operations")?;
        let distinct: std::collections::BTreeSet<Vec<u8>> = ordered
            .as_slice()
            .iter()
            .map(|value| crate::codec::canonical_bytes(value.into()))
            .collect::<crate::failures::Result<_>>()?;
        let marker_ref = super::super::framing::codec::string_of(&fields[4], "recovery marker ref")?;
        let marker_index = super::super::framing::codec::count_of(&fields[5], "recovery marker index")?;
        let recovered = crate::bounded::u64_from_usize(ordered.len(), "recovered operations")?;
        debug_assert_eq!(fields.len(), RECOVERY_ARITY);
        debug_assert!(distinct.len() <= ordered.len());
        Ok([
            (resumed_view <= last_normal_view).then_some(Issue::ViewNotAhead),
            (distinct.len() != ordered.len()).then_some(Issue::DuplicateRecoveredOperation),
            (recovered > self.max_recovery_set).then_some(Issue::RecoverySetUnbounded),
            marker_ref.trim().is_empty().then_some(Issue::EmptyField("recovery marker ref")),
            (marker_index <= recovered).then_some(Issue::MarkerPrecedesRecoveredSet),
        ]
        .into_iter()
        .flatten()
        .collect())
    }
}

/// The rollback record's own checks, re-derived from its canonical fields: a rollback that leaves
/// the acceleration enabled, or names no posture or reason, does not verify.
fn rollback_issues(payload: &Value) -> crate::failures::Result<Vec<Issue>> {
    let Some(fields) = payload.collect_simple_record("rollback", Some(ROLLBACK_ARITY)) else {
        return Ok(Vec::new());
    };
    let fields: Vec<Value> = fields.iter().collect();
    let posture_ref = super::super::framing::codec::string_of(&fields[0], "rollback posture ref")?;
    let reason_ref = super::super::framing::codec::string_of(&fields[1], "rollback reason ref")?;
    let disabled = crate::codec::canonical_bytes(&crate::codec::symbol("disabled"))?;
    let is_disabled = crate::codec::canonical_bytes((&fields[3]).into())? == disabled;
    Ok([
        posture_ref.trim().is_empty().then_some(Issue::EmptyField("rollback posture ref")),
        reason_ref.trim().is_empty().then_some(Issue::EmptyField("rollback reason ref")),
        (!is_disabled).then_some(Issue::RollbackEnables),
    ]
    .into_iter()
    .flatten()
    .collect())
}

/// The benchmark record's labels, re-derived from its canonical fields: any label other than the
/// loopback non-claim one (an inconclusive or regression verdict, `loopback`,
/// `environment-unbound`, `non-claim`, `unaccepted`) does not verify.
// r[impl molten.consensus.fast_path_acceleration.nonclaims]
fn benchmark_issues(payload: &Value) -> crate::failures::Result<Vec<Issue>> {
    let Some(fields) = payload.collect_simple_record("benchmark", None) else {
        return Ok(Vec::new());
    };
    let fields: Vec<Value> = fields.iter().collect();
    let [_, _, _, _, verdict, environment, binding, claim, thresholds] = fields.as_slice() else {
        return Err(crate::failures::Failure::invalid_harness("benchmark record has the wrong arity"));
    };
    let is_claim =
        is_symbol(verdict, "benefit")? || is_symbol(verdict, "non-regression")? || !is_symbol(claim, "non-claim")?;
    let is_bound = !is_symbol(environment, "loopback")? || !is_symbol(binding, "environment-unbound")?;
    debug_assert_eq!(fields.len(), 9);
    debug_assert!(payload.collect_simple_record("benchmark", None).is_some());
    Ok([
        is_claim.then_some(Issue::BenchmarkClaimed),
        (!is_symbol(thresholds, "unaccepted")?).then_some(Issue::ThresholdAccepted),
        is_bound.then_some(Issue::EnvironmentBound),
    ]
    .into_iter()
    .flatten()
    .collect())
}

fn is_symbol(value: &Value, symbol: &'static str) -> crate::failures::Result<bool> {
    let expected = crate::codec::canonical_bytes(&crate::codec::symbol(symbol))?;
    Ok(crate::codec::canonical_bytes(value.into())? == expected)
}

/// The record's admission link: the `none` symbol, or `<some ref>`.
fn admission_link(value: &Value) -> crate::failures::Result<Option<String>> {
    let none = crate::codec::canonical_bytes(&crate::codec::symbol("none"))?;
    if crate::codec::canonical_bytes(value.into())? == none {
        return Ok(None);
    }
    let fields = super::super::framing::codec::fields(value, "some", 1)?;
    super::super::framing::codec::string_of(&fields[0], "admission link").map(Some)
}
