//! Byte parity of every canonical retention artifact across the kernel extraction.
//!
//! The scenario below writes and derives each artifact kind once through the public
//! `molten::custody` API. The expected list was captured from the pre-extraction root code, so
//! a ref drift in any record encoder, any diagnostic text embedded in a record, or the stored text
//! rendering fails this test.
// r[verify molten.resources.no_std_retention_and_resources_kernels]

mod flow;
mod review;

use crate::custody::*;

fn scratch(name: &str) -> std::path::PathBuf {
    crate::test_support::cleanup_stale_temp_dirs();
    let dir = std::env::temp_dir().join(format!("molten-{name}-{}", std::process::id()));
    if dir.exists() {
        std::fs::remove_dir_all(&dir).expect("remove stale parity dir");
    }
    std::fs::create_dir_all(&dir).expect("create parity dir");
    dir
}

#[derive(Clone, Copy)]
struct StoreDir<'a>(&'a str);
#[derive(Clone, Copy)]
pub(super) struct EntryLabel<'a>(&'a str);

fn stored_text(root: &std::path::Path, directory: StoreDir<'_>, reference: &str) -> String {
    let file = root.join("retention").join(directory.0).join(format!("{}.preserves", reference.replace(':', "_")));
    std::fs::read_to_string(&file).unwrap_or_else(|error| panic!("read stored artifact {}: {error}", file.display()))
}

fn text_ref(text: &str) -> String {
    crate::codec::content_ref_from_bytes(text.as_bytes())
}

fn summary_ref(text: &str) -> String {
    let value = crate::codec::parse_text(text).expect("parse stored artifact");
    text_ref(&summary(&value).expect("summarize stored artifact"))
}

struct Ledger {
    entries: Vec<String>,
}

impl Ledger {
    fn note(&mut self, label: EntryLabel<'_>, reference: &str) {
        self.entries.push(format!("{}={reference}", label.0));
    }

    fn note_stored(&mut self, root: &std::path::Path, label: EntryLabel<'_>, directory: StoreDir<'_>, reference: &str) {
        let text = stored_text(root, directory, reference);
        self.note(label, reference);
        self.note(EntryLabel(&format!("{}-text", label.0)), &text_ref(&text));
        self.note(EntryLabel(&format!("{}-summary", label.0)), &summary_ref(&text));
    }
}

fn holds(root: &std::path::Path, seed: &flow::Seed, ledger: &mut Ledger) {
    let class = flow::class_value();
    ledger.note(EntryLabel("class"), &crate::codec::canonical_hash(&class).expect("class ref"));
    ledger.note(EntryLabel("class-summary"), &text_ref(&summary(&class).expect("class summary")));
    let pinned = flow::pin(root, seed, "chunk");
    ledger.note_stored(root, EntryLabel("pin"), StoreDir("pins"), &pinned.pin.pin_ref);
    ledger.note_stored(root, EntryLabel("pin-receipt"), StoreDir("receipts"), &pinned.receipt.receipt_ref);
    let denied = flow::evaluation(root, seed, ACTION_DELETE);
    ledger.note_stored(root, EntryLabel("denied-receipt"), StoreDir("receipts"), &denied.receipt.receipt_ref);
    ledger.note(EntryLabel("denied-index"), &denied.index.index_ref);
    let unpinned = unpin_object(UnpinObjectInput {
        root,
        pin_ref: &pinned.pin.pin_ref,
        requester_ref: &seed.requester,
        policy_refs: std::slice::from_ref(&seed.policy),
        evidence_refs: &[],
        has_authority: true,
    })
    .expect("unpin parity object");
    ledger.note_stored(root, EntryLabel("unpin-receipt"), StoreDir("receipts"), &unpinned.receipt_ref);
    assert!(!pinned.pin.pin_ref.is_empty());
    assert!(!unpinned.receipt_ref.is_empty());
    let missing = unpin_object(UnpinObjectInput {
        root,
        pin_ref: &flow::token("missing-pin"),
        requester_ref: &seed.requester,
        policy_refs: &[],
        evidence_refs: &[],
        has_authority: false,
    })
    .expect("unpin missing pin");
    ledger.note(EntryLabel("missing-unpin-receipt"), &missing.receipt_ref);
}

fn peer(root: &std::path::Path, seed: &flow::Seed, ledger: &mut Ledger) -> String {
    let request = store_remote_gc_clearance_request(root, &flow::request_value(seed)).expect("store request");
    ledger.note_stored(root, EntryLabel("request"), StoreDir("remote-clearance-requests"), &request.request_ref);
    let response = store_remote_gc_clearance_response(RemoteGcClearanceResponseInput {
        root,
        request_value: &request.value,
        evidence_refs: &[flow::token("response-evidence")],
        retained_refs: &[],
        is_current: true,
        revoked_refs: &[],
        diagnostics: &[],
    })
    .expect("store response");
    ledger.note_stored(root, EntryLabel("response"), StoreDir("remote-clearance-responses"), &response.response_ref);
    let import = import_remote_gc_clearance_response(RemoteGcClearanceImportInput {
        root,
        request_value: &request.value,
        response_value: &response.value,
        expected_peer_ref: Some(&seed.peer),
        expected_remote_ref: Some(&seed.remote),
    })
    .expect("import response");
    ledger.note_stored(root, EntryLabel("import"), StoreDir("remote-clearance-imports"), &import.import_ref);
    ledger.note_stored(root, EntryLabel("clearance"), StoreDir("remote-clearances"), &response.clearance_ref);
    let tampered = import_remote_gc_clearance_response(RemoteGcClearanceImportInput {
        root,
        request_value: &request.value,
        response_value: &request.value,
        expected_peer_ref: None,
        expected_remote_ref: Some(&flow::token("other-remote")),
    })
    .expect("import tampered response");
    ledger.note_stored(root, EntryLabel("tampered-import"), StoreDir("remote-clearance-imports"), &tampered.import_ref);
    let workflow = remote_gc_clearance_live_workflow_value(&RemoteGcClearanceLiveWorkflowValueInput {
        request_value: &request.value,
        response_value: &response.value,
        import_value: &import.value,
        request_control_ref: &flow::token("request-control"),
        request_publish_ref: &flow::token("request-publish"),
        request_receive_ref: &flow::token("request-receive"),
        request_ingress_ref: &flow::token("request-ingress"),
        response_control_ref: &flow::token("response-control"),
        response_publish_ref: &flow::token("response-publish"),
        response_receive_ref: &flow::token("response-receive"),
        response_ingress_ref: &flow::token("response-ingress"),
        transport_diagnostics: &["remote-clearance-live-request-send:late".to_string()],
    })
    .expect("live workflow value");
    let stored = store_remote_gc_clearance_live_workflow(root, &workflow).expect("store live workflow");
    ledger.note_stored(
        root,
        EntryLabel("live-workflow"),
        StoreDir("remote-clearance-live-workflows"),
        &stored.workflow_ref,
    );
    assert!(!request.request_ref.is_empty());
    assert!(!stored.workflow_ref.is_empty());
    import.clearance_ref.expect("imported clearance")
}

fn sweep(root: &std::path::Path, seed: &flow::Seed, clearance_ref: String, ledger: &mut Ledger) {
    let evidence = flow::evidence(seed, vec![clearance_ref]);
    let summary_value = destructive_evidence_value(&evidence).expect("evidence summary");
    ledger.note(EntryLabel("evidence-summary"), &crate::codec::canonical_hash(&summary_value).expect("summary ref"));
    let plan = flow::plan(root, seed, &evidence);
    ledger.note_stored(root, EntryLabel("plan"), StoreDir("gc-plans"), &plan.plan_ref);
    let apply = apply_gc_plan(GcApplyFromPlanInput {
        root,
        plan_ref: &plan.plan_ref,
    })
    .expect("apply parity plan");
    ledger.note_stored(root, EntryLabel("apply"), StoreDir("gc-applies"), &apply.apply_ref);
    let receipt_ref = apply.retention_receipt_ref.clone().expect("apply receipt");
    ledger.note_stored(root, EntryLabel("apply-receipt"), StoreDir("receipts"), &receipt_ref);
    let tombstone_ref = apply.tombstone_ref.clone().expect("apply tombstone");
    ledger.note_stored(root, EntryLabel("apply-tombstone"), StoreDir("tombstones"), &tombstone_ref);
    let execution = flow::execution(root, seed, Some(&apply.apply_ref));
    ledger.note_stored(root, EntryLabel("execution"), StoreDir("gc-executes"), &execution.execution_ref);
    let missing_execution = flow::execution(root, seed, None);
    ledger.note_stored(
        root,
        EntryLabel("missing-execution"),
        StoreDir("gc-executes"),
        &missing_execution.execution_ref,
    );
    let audit = audit_gc_execution(GcAuditInput {
        root,
        execution_ref: &execution.execution_ref,
    })
    .expect("audit parity execution");
    ledger.note_stored(root, EntryLabel("audit"), StoreDir("gc-audits"), &audit.audit_ref);
    let lifecycle = evaluate_gc_lifecycle(RetentionGcLifecycleInput {
        plan: Some(&plan),
        apply: Some(&apply),
        execution: Some(&missing_execution),
        audit: Some(&audit),
    });
    ledger.note(
        EntryLabel("lifecycle"),
        &text_ref(&format!("{}:{}", lifecycle.decision, lifecycle.diagnostics.join(","))),
    );
    let mut weak = flow::evidence(seed, Vec::new());
    weak.authority_refs.clear();
    let denied = flow::plan(root, seed, &weak);
    ledger.note_stored(root, EntryLabel("denied-plan"), StoreDir("gc-plans"), &denied.plan_ref);
    assert!(!plan.plan_ref.is_empty());
    assert!(!audit.audit_ref.is_empty());
}

#[test]
fn canonical_artifacts_keep_their_pre_extraction_refs() {
    let root = scratch("retention-parity");
    let seed = flow::seed(&root);
    let mut ledger = Ledger { entries: Vec::new() };
    holds(&root, &seed, &mut ledger);
    let clearance_ref = peer(&root, &seed, &mut ledger);
    sweep(&root, &seed, clearance_ref, &mut ledger);
    review::bundles(&root, &seed, &mut ledger);
    std::fs::remove_dir_all(&root).expect("remove parity dir");
    assert_eq!(ledger.entries, review::EXPECTED);
}
