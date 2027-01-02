use super::*;

pub(super) const MAX_SCAN_ENTRIES: usize = 100_000;
const _: () = assert!(MAX_SCAN_ENTRIES > 0);

pub type CapabilityLedgerRoot = crate::local_store::LedgerStoreRoot;

pub fn open_capability_ledger_root(root: &std::path::Path) -> crate::failures::Result<CapabilityLedgerRoot> {
    CapabilityLedgerRoot::open(root)
}

mod records {
    use super::*;

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct Entry {
        pub artifact_ref: String,
        pub artifact_kind: String,
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct Import {
        pub artifact_ref: String,
        pub artifact_kind: String,
        pub receipt_value: preserves::IOValue,
        /// The torn content member this import replaced, if it found one.
        pub torn_repair: Option<TornMemberRepair>,
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct Export {
        pub artifact_ref: String,
        pub artifact_kind: String,
        pub receipt_value: preserves::IOValue,
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct Gc {
        pub dry_run: bool,
        pub decision: String,
        pub removed_refs: Vec<String>,
        pub retention_receipt_refs: Vec<String>,
        pub execution_gate_refs: Vec<String>,
        pub receipt_value: preserves::IOValue,
    }

    #[derive(Debug, Clone, Copy)]
    pub struct GcInput<'a> {
        pub dry_run: bool,
        pub retention_evidence: &'a crate::custody::DestructiveEvidence,
        pub apply_refs: &'a [String],
    }
}

pub use self::records::*;

pub fn import_artifact(root: &std::path::Path, artifact: &preserves::IOValue) -> crate::failures::Result<Import> {
    let root = open_capability_ledger_root(root)?;
    import_artifact_with_root(&root, artifact)
}

pub fn export_artifact(
    root: &std::path::Path,
    artifact_ref: &str,
    out: &std::path::Path,
) -> crate::failures::Result<Export> {
    let artifact = read_artifact(root, artifact_ref)?;
    let artifact_kind = artifact_kind(&artifact).to_string();
    if let Some(parent) = out.parent() {
        std::fs::create_dir_all(parent).map_err(crate::failures::Failure::from)?;
    }
    std::fs::write(out, crate::codec::to_text(&artifact)?).map_err(crate::failures::Failure::from)?;
    let receipt_value = crate::codec::record("ledger-export-receipt-v1", vec![
        crate::codec::string(crate::codec::EVIDENCE_LEDGER_EXPORT_RECEIPT_SCHEMA),
        crate::codec::record("decision", vec![crate::codec::string("pass")]),
        crate::codec::record("artifact-kind", vec![crate::codec::string(&artifact_kind)]),
        crate::codec::record("artifact", vec![crate::codec::string(artifact_ref)]),
        crate::codec::record("checks", vec![crate::codec::sequence(vec![
            crate::codec::record("check", vec![
                crate::codec::string("content-ref-found"),
                crate::codec::string("pass"),
            ]),
            crate::codec::record("check", vec![crate::codec::string("canonical-export"), crate::codec::string("pass")]),
        ])]),
    ]);
    debug_assert!(!artifact_ref.is_empty());
    debug_assert!(!artifact_kind.is_empty());
    Ok(Export {
        artifact_ref: artifact_ref.to_string(),
        artifact_kind,
        receipt_value,
    })
}

pub fn read_artifact(root: &std::path::Path, artifact_ref: &str) -> crate::failures::Result<preserves::IOValue> {
    let root = CapabilityLedgerRoot::open_existing(root)?;
    read_artifact_with_root(&root, artifact_ref)
}

// r[impl molten.runtime_spine.canonical_content_refs.materialized_readback]
pub fn read_artifact_with_root(
    root: &CapabilityLedgerRoot,
    artifact_ref: &str,
) -> crate::failures::Result<preserves::IOValue> {
    let path = content_store_path(artifact_ref)?;
    let bytes = root.root().read(&path)?;
    let value = crate::codec::parse_canonical_bytes(&bytes)?;
    let actual_ref = crate::codec::canonical_hash(&value)?;
    if actual_ref != artifact_ref {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "ledger content hash mismatch: got {actual_ref}, expected {artifact_ref}"
        )));
    }
    Ok(value)
}

/// Read one canonical artifact under an explicit byte bound before decoding.
/// Opening the content directory and leaf never follows symbolic links.
/// Packed structure is additionally limited to depth 32 and 65,536 tokens.
pub fn read_artifact_bounded_with_root(
    root: &CapabilityLedgerRoot,
    artifact_ref: &str,
    maximum_bytes: u64,
) -> crate::failures::Result<preserves::IOValue> {
    use std::io::Read;

    use cap_fs_ext::DirExt;
    use cap_fs_ext::OpenOptionsFollowExt;
    #[cfg(unix)]
    use cap_std::fs::OpenOptionsExt;

    let filename = filename_for_ref(artifact_ref)?;
    let directory =
        root.root().try_clone_dir()?.open_dir_nofollow("content").map_err(crate::failures::Failure::from)?;
    let mut options = cap_std::fs::OpenOptions::new();
    options.read(true).follow(cap_fs_ext::FollowSymlinks::No);
    #[cfg(unix)]
    options.custom_flags(rustix::fs::OFlags::NONBLOCK.bits() as i32);
    let file = directory.open_with(filename, &options).map_err(crate::failures::Failure::from)?;
    let metadata = file.metadata().map_err(crate::failures::Failure::from)?;
    if !metadata.is_file() || metadata.len() > maximum_bytes {
        return Err(crate::failures::Failure::invalid_harness("ledger artifact is not a bounded regular file"));
    }
    let read_limit_bytes = maximum_bytes
        .checked_add(1)
        .ok_or_else(|| crate::failures::Failure::invalid_harness("ledger read bound overflow"))?;
    let initial_bytes = usize::try_from(metadata.len())
        .map_err(|_| crate::failures::Failure::invalid_harness("ledger artifact size exceeds host size"))?;
    let mut bytes = Vec::with_capacity(initial_bytes);
    file.take(read_limit_bytes).read_to_end(&mut bytes).map_err(crate::failures::Failure::from)?;
    let actual = u64::try_from(bytes.len())
        .map_err(|_| crate::failures::Failure::invalid_harness("ledger artifact size exceeds bound representation"))?;
    if actual > maximum_bytes {
        return Err(crate::failures::Failure::invalid_harness("ledger artifact exceeds read bound"));
    }
    crate::codec::packed_bounds::preflight(&bytes, crate::codec::packed_bounds::MAX_VALUE_TOKENS)?;
    debug_assert!(actual <= maximum_bytes);
    debug_assert!(!artifact_ref.is_empty());
    Ok(crate::codec::strict_canonical_decode_with_ref(
        &bytes,
        artifact_ref,
        crate::codec::FieldLabel("bounded ledger read"),
    )?
    .value)
}

pub fn list_artifacts(root: &std::path::Path) -> crate::failures::Result<Vec<Entry>> {
    let content = root.join("content");
    if !content.exists() {
        return Ok(Vec::new());
    }
    let mut entries = Vec::new();
    for entry in std::fs::read_dir(content).map_err(crate::failures::Failure::from)? {
        let entry = entry.map_err(crate::failures::Failure::from)?;
        if !entry.file_type().map_err(crate::failures::Failure::from)?.is_file() {
            continue;
        }
        let Some(artifact_ref) = ref_from_filename(&entry.file_name().to_string_lossy()) else {
            continue;
        };
        let value = read_artifact(root, &artifact_ref)?;
        push_bounded(&mut entries, ledger_entry(artifact_ref, &value), MAX_SCAN_ENTRIES, "ledger artifact entries")?;
    }
    entries.sort_by(|left, right| left.artifact_ref.cmp(&right.artifact_ref));
    debug_assert!(entries.len() <= MAX_SCAN_ENTRIES);
    debug_assert!(entries.windows(2).all(|pair| pair[0].artifact_ref <= pair[1].artifact_ref));
    Ok(entries)
}

fn ledger_entry(artifact_ref: String, value: &preserves::IOValue) -> Entry {
    Entry {
        artifact_ref,
        artifact_kind: artifact_kind(value).to_string(),
    }
}

pub fn pin_artifact(root: &std::path::Path, artifact_ref: &str) -> crate::failures::Result<()> {
    ensure_dirs(root)?;
    read_artifact(root, artifact_ref)?;
    std::fs::write(pin_path(root, artifact_ref)?, artifact_ref).map_err(crate::failures::Failure::from)
}

pub fn gc(root: &std::path::Path, input: GcInput<'_>) -> crate::failures::Result<Gc> {
    ensure_dirs(root)?;
    let pins = pinned_refs(root)?;
    let candidates = scan_unpinned(root, &pins)?;
    let action = action_for(input.dry_run);
    let requester_ref =
        crate::custody::destructive_requester_ref(input.retention_evidence, "ledger-gc-missing-requester")?;
    let evidence_summary = crate::custody::destructive_evidence_value(input.retention_evidence)?;
    let review = review_entries(
        ReviewInput {
            root,
            source: input,
            action,
            requester_ref: &requester_ref,
        },
        &candidates,
    )?;
    let decision = decision_for(&review.denied_refs);
    let removed_refs = remove_entries(root, &candidates, input.dry_run, decision)?;
    let receipt_value = outcome_value(OutcomeInput {
        is_dry_run: input.dry_run,
        decision,
        removed_refs: &removed_refs,
        evidence_summary,
        review: &review,
    });
    debug_assert!(decision == "pass" || decision == "deny");
    debug_assert_eq!(review.retention_receipt_refs.len(), candidates.len());
    Ok(Gc {
        dry_run: input.dry_run,
        decision: decision.to_string(),
        removed_refs,
        retention_receipt_refs: review.retention_receipt_refs,
        execution_gate_refs: review.execution_gate_refs,
        receipt_value,
    })
}

fn scan_unpinned(root: &std::path::Path, pins: &[String]) -> crate::failures::Result<Vec<Entry>> {
    let mut candidates = Vec::new();
    for entry in list_artifacts(root)? {
        if pins.iter().any(|pin| pin == &entry.artifact_ref) {
            continue;
        }
        push_bounded(&mut candidates, entry, MAX_SCAN_ENTRIES, "ledger gc candidates")?;
    }
    Ok(candidates)
}

fn action_for(is_dry_run: bool) -> &'static str {
    if is_dry_run {
        crate::custody::ACTION_ELIGIBILITY
    } else {
        crate::custody::ACTION_DELETE
    }
}

#[derive(Clone, Copy)]
pub(super) struct ReviewInput<'a> {
    pub(super) root: &'a std::path::Path,
    pub(super) source: GcInput<'a>,
    pub(super) action: &'a str,
    pub(super) requester_ref: &'a str,
}

#[derive(Default)]
pub(super) struct Review {
    pub(super) admission_diagnostics: Vec<String>,
    pub(super) execution_diagnostics: Vec<String>,
    pub(super) admission_refs: Vec<String>,
    pub(super) retention_receipt_refs: Vec<String>,
    pub(super) execution_gate_refs: Vec<String>,
    pub(super) denied_refs: Vec<String>,
}
