use super::*;

/// A torn ledger content member that an import replaced: the bytes a crash left were a proper
/// prefix (possibly empty) of the artifact's canonical bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TornMemberRepair {
    /// Length of the member the import found.
    pub torn_len: u64,
    /// Length of the canonical bytes it holds now.
    pub expected_len: u64,
}

/// Imports one artifact as an immutable content member. A new member is published through a
/// synchronized stage, so a crash leaves it absent or whole. An existing member that is a proper
/// prefix of the canonical bytes is a torn write and is replaced; any other existing bytes must
/// decode to the same ref.
// r[impl molten.artifacts.local_evidence_ledger.torn_member_repair]
pub fn import_artifact_with_root(
    root: &CapabilityLedgerRoot,
    artifact: &preserves::IOValue,
) -> crate::failures::Result<Import> {
    ensure_dirs_with_root(root)?;
    let artifact_ref = crate::codec::canonical_hash(artifact)?;
    let artifact_kind = artifact_kind(artifact).to_string();
    let bytes = crate::codec::canonical_bytes(artifact)?;
    let torn_repair = store_content_member(root, &artifact_ref, &bytes)?;
    let receipt_value = import_receipt_value(&ImportReceiptInput {
        artifact_ref: &artifact_ref,
        artifact_kind: &artifact_kind,
        torn_repair: torn_repair.as_ref(),
    });
    Ok(Import {
        artifact_ref,
        artifact_kind,
        receipt_value,
        torn_repair,
    })
}

fn store_content_member(
    root: &CapabilityLedgerRoot,
    artifact_ref: &str,
    bytes: &[u8],
) -> crate::failures::Result<Option<TornMemberRepair>> {
    let path = content_store_path(artifact_ref)?;
    if let Some(kind) = root.root().entry_kind_optional(&path)?
        && kind != crate::local_store::MemberKind::File
    {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "ledger content path for {artifact_ref} must be a regular file, got {kind:?}"
        )));
    }
    let member = root
        .root()
        .publish_content_member(&path, bytes, |existing| verify_existing_member(artifact_ref, existing))?;
    debug_assert!(!artifact_ref.is_empty());
    debug_assert!(!bytes.is_empty());
    Ok(match member {
        crate::local_store::ContentMember::RepairedTorn { torn_len } => Some(TornMemberRepair {
            torn_len,
            expected_len: bytes.len() as u64,
        }),
        crate::local_store::ContentMember::Created | crate::local_store::ContentMember::Existing => None,
    })
}

fn verify_existing_member(artifact_ref: &str, existing: &[u8]) -> crate::failures::Result<()> {
    let existing_value = crate::codec::parse_canonical_bytes(existing)?;
    let existing_ref = crate::codec::canonical_hash(&existing_value)?;
    if existing_ref != artifact_ref {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "ledger content path for {artifact_ref} contains corrupted bytes hashing to {existing_ref}"
        )));
    }
    Ok(())
}

/// Inputs to [`import_receipt_value`].
#[derive(Debug, Clone, Copy)]
pub struct ImportReceiptInput<'a> {
    pub artifact_ref: &'a str,
    pub artifact_kind: &'a str,
    pub torn_repair: Option<&'a TornMemberRepair>,
}

/// The import receipt. An import that replaced a torn member adds a `torn-member-repair` check
/// and a trailing `torn-member-repair` record naming the torn and canonical lengths; any other
/// import keeps the five-field form.
pub fn import_receipt_value(input: &ImportReceiptInput<'_>) -> preserves::IOValue {
    let mut fields = vec![
        crate::codec::string(crate::codec::EVIDENCE_LEDGER_IMPORT_RECEIPT_SCHEMA),
        crate::codec::record("decision", vec![crate::codec::string("pass")]),
        crate::codec::record("artifact-kind", vec![crate::codec::string(input.artifact_kind)]),
        crate::codec::record("artifact", vec![crate::codec::string(input.artifact_ref)]),
        crate::codec::record("checks", vec![crate::codec::sequence(import_checks(input.torn_repair.is_some()))]),
    ];
    if let Some(repair) = input.torn_repair {
        fields.push(crate::codec::record("torn-member-repair", vec![
            crate::codec::record("torn-length", vec![crate::codec::u64_value(repair.torn_len)]),
            crate::codec::record("expected-length", vec![crate::codec::u64_value(repair.expected_len)]),
        ]));
    }
    crate::codec::record("ledger-import-receipt-v1", fields)
}

fn import_checks(has_repaired_torn_member: bool) -> Vec<preserves::IOValue> {
    let mut names = vec!["canonical-content-hash", "immutable-content", "derived-index-ready"];
    if has_repaired_torn_member {
        names.push("torn-member-repair");
    }
    names
        .into_iter()
        .map(|name| crate::codec::record("check", vec![crate::codec::string(name), crate::codec::string("pass")]))
        .collect()
}
