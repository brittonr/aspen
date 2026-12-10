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
) -> crate::error::Result<Import> {
    ensure_dirs_with_root(root)?;
    let artifact_ref = crate::preserves_rail::canonical_hash(artifact)?;
    let artifact_kind = artifact_kind(artifact).to_string();
    let bytes = crate::preserves_rail::canonical_bytes(artifact)?;
    let torn_repair = store_content_member(root, &artifact_ref, &bytes)?;
    let receipt_value = import_receipt_value(&artifact_ref, &artifact_kind, torn_repair.as_ref());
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
) -> crate::error::Result<Option<TornMemberRepair>> {
    let path = content_store_path(artifact_ref)?;
    if let Some(kind) = root.root().entry_kind_optional(&path)?
        && kind != crate::local_store::MemberKind::File
    {
        return Err(crate::error::Failure::invalid_harness(format!(
            "ledger content path for {artifact_ref} must be a regular file, got {kind:?}"
        )));
    }
    let member = root
        .root()
        .publish_content_member(&path, bytes, |existing| verify_existing_member(artifact_ref, existing))?;
    Ok(match member {
        crate::local_store::ContentMember::RepairedTorn { torn_len } => Some(TornMemberRepair {
            torn_len,
            expected_len: bytes.len() as u64,
        }),
        crate::local_store::ContentMember::Created | crate::local_store::ContentMember::Existing => None,
    })
}

fn verify_existing_member(artifact_ref: &str, existing: &[u8]) -> crate::error::Result<()> {
    let existing_value = crate::preserves_rail::parse_canonical_bytes(existing)?;
    let existing_ref = crate::preserves_rail::canonical_hash(&existing_value)?;
    if existing_ref != artifact_ref {
        return Err(crate::error::Failure::invalid_harness(format!(
            "ledger content path for {artifact_ref} contains corrupted bytes hashing to {existing_ref}"
        )));
    }
    Ok(())
}

/// The import receipt. An import that replaced a torn member adds a `torn-member-repair` check
/// and a trailing `torn-member-repair` record naming the torn and canonical lengths; any other
/// import keeps the five-field form.
pub fn import_receipt_value(
    artifact_ref: &str,
    artifact_kind: &str,
    torn_repair: Option<&TornMemberRepair>,
) -> preserves::IOValue {
    let mut fields = vec![
        crate::preserves_rail::string(crate::preserves_rail::EVIDENCE_LEDGER_IMPORT_RECEIPT_SCHEMA),
        crate::preserves_rail::record("decision", vec![crate::preserves_rail::string("pass")]),
        crate::preserves_rail::record("artifact-kind", vec![crate::preserves_rail::string(artifact_kind)]),
        crate::preserves_rail::record("artifact", vec![crate::preserves_rail::string(artifact_ref)]),
        crate::preserves_rail::record("checks", vec![crate::preserves_rail::sequence(import_checks(
            torn_repair.is_some(),
        ))]),
    ];
    if let Some(repair) = torn_repair {
        fields.push(crate::preserves_rail::record("torn-member-repair", vec![
            crate::preserves_rail::record("torn-length", vec![crate::preserves_rail::u64_value(repair.torn_len)]),
            crate::preserves_rail::record("expected-length", vec![crate::preserves_rail::u64_value(
                repair.expected_len,
            )]),
        ]));
    }
    crate::preserves_rail::record("ledger-import-receipt-v1", fields)
}

fn import_checks(has_repaired_torn_member: bool) -> Vec<preserves::IOValue> {
    let mut names = vec!["canonical-content-hash", "immutable-content", "derived-index-ready"];
    if has_repaired_torn_member {
        names.push("torn-member-repair");
    }
    names
        .into_iter()
        .map(|name| {
            crate::preserves_rail::record("check", vec![
                crate::preserves_rail::string(name),
                crate::preserves_rail::string("pass"),
            ])
        })
        .collect()
}
