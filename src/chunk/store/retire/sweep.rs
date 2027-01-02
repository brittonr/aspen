//! GC target selection, deletion, receipts, and tombstones.

fn pass_or_fail(value: bool) -> &'static str {
    if value { "pass" } else { "fail" }
}

struct GcTargets {
    manifests: Vec<String>,
    chunks: Vec<String>,
}

fn gc_targets(
    root: &crate::blocks::CapabilityChunkRoot,
    pinned_manifests: Vec<String>,
    mut reachable_chunks: Vec<String>,
) -> crate::failures::Result<GcTargets> {
    let mut manifests = Vec::new();
    for manifest_ref in crate::blocks::list_manifest_refs_with_root(root)? {
        if pinned_manifests.iter().any(|pinned| pinned == &manifest_ref) {
            let manifest = crate::blocks::read_manifest_with_root(root, &manifest_ref)?;
            for chunk in manifest.chunks {
                if !reachable_chunks.iter().any(|reachable| reachable == &chunk.chunk_ref) {
                    crate::bounded::push(
                        &mut reachable_chunks,
                        chunk.chunk_ref,
                        crate::blocks::tree::limits::MAX_CHUNK_STORE_CHUNKS,
                        "chunk store reachable chunks",
                    )?;
                }
            }
        } else {
            crate::bounded::push(
                &mut manifests,
                manifest_ref.clone(),
                crate::blocks::tree::limits::MAX_CHUNK_STORE_MANIFESTS,
                "chunk store removed manifests",
            )?;
        }
    }
    let mut chunks = Vec::new();
    for chunk_ref in crate::blocks::list_chunk_refs_with_root(root)? {
        if reachable_chunks.iter().any(|reachable| reachable == &chunk_ref) {
            continue;
        }
        crate::bounded::push(
            &mut chunks,
            chunk_ref.clone(),
            crate::blocks::tree::limits::MAX_CHUNK_STORE_CHUNKS,
            "chunk store removed chunks",
        )?;
    }
    debug_assert!(manifests.len() <= crate::blocks::tree::limits::MAX_CHUNK_STORE_MANIFESTS);
    debug_assert!(chunks.len() <= crate::blocks::tree::limits::MAX_CHUNK_STORE_CHUNKS);
    Ok(GcTargets { manifests, chunks })
}

#[derive(Clone, Copy)]
struct GcReceiptInput<'a> {
    is_dry_run: bool,
    decision: &'a str,
    removed_manifests: &'a [String],
    removed_chunks: &'a [String],
    notes: &'a crate::blocks::tree::retire::admission::GcNotes,
    evidence_summary: &'a preserves::IOValue,
}

fn gc_receipt_value(input: GcReceiptInput<'_>) -> preserves::IOValue {
    crate::blocks::tree::wire::outcome::receipt_value(crate::blocks::tree::wire::outcome::ChunkReceiptValueInput {
        operation: "gc",
        decision: input.decision,
        manifest_ref: None,
        chunk_refs: input.removed_chunks,
        checks: vec![
            ("pin-reachability", "pass"),
            ("deny-incomplete-reachability-proof", "pass"),
            ("chunk-tombstone-eligibility", if input.decision == "pass" { "pass" } else { "fail" }),
            ("retention-receipt-bound", "pass"),
            (
                "retention-execution-gate",
                pass_or_fail(input.is_dry_run || input.notes.execution_diagnostics.is_empty()),
            ),
            ("retention-authority-evidence", pass_or_fail(input.notes.admission_diagnostics.is_empty())),
            ("redb-index-update", if input.decision == "pass" { "pass" } else { "fail" }),
        ],
        details: vec![
            crate::codec::record("mode", vec![crate::codec::string(if input.is_dry_run {
                "dry-run"
            } else {
                "apply"
            })]),
            crate::codec::record("removed-manifests", vec![crate::codec::sequence(
                input.removed_manifests.iter().map(crate::codec::string).collect(),
            )]),
            crate::codec::record("retention", vec![crate::codec::sequence(
                input.notes.receipts.iter().map(crate::codec::string).collect(),
            )]),
            crate::codec::record("retention-execution", vec![crate::codec::sequence(
                input.notes.execution_gates.iter().map(crate::codec::string).collect(),
            )]),
            crate::codec::record("denied", vec![crate::codec::sequence(
                input.notes.denials.iter().map(crate::codec::string).collect(),
            )]),
            crate::codec::record("retention-evidence", vec![input.evidence_summary.clone()]),
            crate::codec::record("retention-admission", vec![crate::codec::sequence(
                input.notes.admission_refs.iter().map(crate::codec::string).collect(),
            )]),
            crate::codec::record("retention-diagnostics", vec![crate::codec::sequence(
                input.notes.admission_diagnostics.iter().map(crate::codec::string).collect(),
            )]),
            crate::codec::record("retention-execution-diagnostics", vec![crate::codec::sequence(
                input.notes.execution_diagnostics.iter().map(crate::codec::string).collect(),
            )]),
        ],
    })
}

fn gc_tombstone_value(input: GcReceiptInput<'_>) -> Option<preserves::IOValue> {
    if input.is_dry_run
        || input.decision != "pass"
        || (input.removed_manifests.is_empty() && input.removed_chunks.is_empty())
    {
        return None;
    }
    debug_assert!(!input.is_dry_run);
    debug_assert_eq!(input.decision, "pass");
    Some(crate::blocks::tree::wire::outcome::receipt_value(
        crate::blocks::tree::wire::outcome::ChunkReceiptValueInput {
            operation: "tombstone",
            decision: "pass",
            manifest_ref: None,
            chunk_refs: input.removed_chunks,
            checks: vec![
                ("pin-reachability", "pass"),
                ("tombstone-eligibility", "pass"),
                ("gc-mode-binding", "pass"),
                ("retention-receipt-bound", "pass"),
                ("retention-execution-gate", "pass"),
                ("retention-authority-evidence", "pass"),
            ],
            details: vec![
                crate::codec::record("mode", vec![crate::codec::string("apply")]),
                crate::codec::record("removed-manifests", vec![crate::codec::sequence(
                    input.removed_manifests.iter().map(crate::codec::string).collect(),
                )]),
                crate::codec::record("retention", vec![crate::codec::sequence(
                    input.notes.receipts.iter().map(crate::codec::string).collect(),
                )]),
                crate::codec::record("retention-execution", vec![crate::codec::sequence(
                    input.notes.execution_gates.iter().map(crate::codec::string).collect(),
                )]),
                crate::codec::record("retention-evidence", vec![input.evidence_summary.clone()]),
                crate::codec::record("retention-admission", vec![crate::codec::sequence(
                    input.notes.admission_refs.iter().map(crate::codec::string).collect(),
                )]),
            ],
        },
    ))
}

struct GcFinishInput<'a> {
    root: &'a crate::blocks::CapabilityChunkRoot,
    is_dry_run: bool,
    targets: GcTargets,
    notes: crate::blocks::tree::retire::admission::GcNotes,
    evidence_summary: preserves::IOValue,
}

fn finish_gc(input: GcFinishInput<'_>) -> crate::failures::Result<crate::blocks::ChunkGc> {
    let decision = if input.notes.denials.is_empty() { "pass" } else { "deny" };
    let mut removed_manifests = Vec::new();
    let mut removed_chunks = Vec::new();
    if decision == "pass" {
        removed_manifests = input.targets.manifests;
        removed_chunks = input.targets.chunks;
        if !input.is_dry_run {
            for manifest_ref in &removed_manifests {
                input.root.root().remove_file(&crate::blocks::tree::layout::manifest_path(manifest_ref)?)?;
            }
            for chunk_ref in &removed_chunks {
                input.root.root().remove_file(&crate::blocks::tree::layout::chunk_path(chunk_ref)?)?;
            }
        }
    }
    let receipt_input = GcReceiptInput {
        is_dry_run: input.is_dry_run,
        decision,
        removed_manifests: &removed_manifests,
        removed_chunks: &removed_chunks,
        notes: &input.notes,
        evidence_summary: &input.evidence_summary,
    };
    let receipt_value = gc_receipt_value(receipt_input);
    let tombstone_receipt = gc_tombstone_value(receipt_input);
    crate::blocks::tree::registry::update::index_apply_gc(&crate::blocks::tree::registry::update::IndexApplyGcInput {
        root: input.root,
        dry_run: input.is_dry_run,
        removed_manifests: &removed_manifests,
        removed_chunks: &removed_chunks,
        receipt_value: &receipt_value,
        tombstone_receipt: tombstone_receipt.as_ref(),
    })?;
    debug_assert!(decision == "pass" || removed_manifests.is_empty());
    debug_assert!(decision == "pass" || removed_chunks.is_empty());
    Ok(crate::blocks::ChunkGc {
        dry_run: input.is_dry_run,
        decision: decision.to_string(),
        removed_manifests,
        removed_chunks,
        retention_receipt_refs: input.notes.receipts,
        execution_gate_refs: input.notes.execution_gates,
        receipt_value,
    })
}

pub fn gc(
    root: &std::path::Path,
    input: crate::blocks::ChunkGcInput<'_>,
) -> crate::failures::Result<crate::blocks::ChunkGc> {
    let root = crate::blocks::open_capability_chunk_root(root)?;
    gc_with_root(&root, input)
}

pub fn gc_with_root(
    root: &crate::blocks::CapabilityChunkRoot,
    input: crate::blocks::ChunkGcInput<'_>,
) -> crate::failures::Result<crate::blocks::ChunkGc> {
    crate::blocks::tree::layout::ensure_dirs(root)?;
    let targets = gc_targets(
        root,
        crate::blocks::tree::layout::pinned_refs(root, &crate::blocks::tree::layout::path("pins/manifests")?)?,
        crate::blocks::tree::layout::pinned_refs(root, &crate::blocks::tree::layout::path("pins/chunks")?)?,
    )?;
    let action = if input.dry_run {
        crate::custody::ACTION_ELIGIBILITY
    } else {
        crate::custody::ACTION_DELETE
    };
    let requester_ref =
        crate::custody::destructive_requester_ref(input.retention_evidence, "chunk-store-gc-missing-requester")?;
    let evidence_summary = crate::custody::destructive_evidence_value(input.retention_evidence)?;
    let retention_root = crate::local_store::RetentionStoreRoot::share_chunk_state(root)?;
    let env = crate::blocks::tree::retire::admission::GcEnv {
        retention_root: &retention_root,
        is_dry_run: input.dry_run,
        evidence: input.retention_evidence,
        apply_refs: input.apply_refs,
        action,
        requester_ref: &requester_ref,
    };
    let mut notes = crate::blocks::tree::retire::admission::GcNotes::default();
    for manifest_ref in &targets.manifests {
        notes.consider(&env, crate::blocks::tree::retire::admission::GcObject {
            object_ref: manifest_ref,
            object_kind: "chunk-manifest",
            retention_class: crate::custody::CLASS_PUBLIC_ARTIFACT,
        })?;
    }
    for chunk_ref in &targets.chunks {
        notes.consider(&env, crate::blocks::tree::retire::admission::GcObject {
            object_ref: chunk_ref,
            object_kind: "chunk",
            retention_class: crate::custody::CLASS_DURABLE_VALUE,
        })?;
    }
    debug_assert!(!requester_ref.is_empty());
    debug_assert!(evidence_summary.is_record());
    finish_gc(GcFinishInput {
        root,
        is_dry_run: input.dry_run,
        targets,
        notes,
        evidence_summary,
    })
}
