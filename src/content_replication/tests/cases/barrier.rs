use super::super::*;

#[test]
fn encrypted_scope_envelope_admitted_before_erasure_and_refused_on_resurrection() {
    let events = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let manifest = manifest();
    let content_ref = manifest.contents[0].content_ref.clone();
    let scope_id = "project:mneme-vault";
    let envelope = crate::custody::erasure_barrier::EncryptedScopeEnvelope {
        scope_id: scope_id.to_string(),
        ciphertext_digest: content_ref.clone(),
        eligibility_generation: 1,
        key_tree_slot: 42,
        key_tree_root_ref: digest('9'),
    };

    let mut coordinator = crate::custody::erasure_barrier::ErasureBarrierCoordinator::new();
    let (expected_env_ref, _) = envelope.canonical_preserves().expect("canonical envelope");

    // 1. Before erasure, reconcile succeeds and records the canonical envelope ref in evidence_refs.
    let (outcome, _) = run_guarded_reconcile(&manifest, &events, &coordinator, &envelope);
    let outcome = outcome.expect("reconcile admitted before erasure");
    assert_eq!(outcome.receipt.decision, ReceiptDecision::Complete);
    assert!(outcome.receipt.evidence_refs.contains(&expected_env_ref));

    // 2. Advance erasure barrier: puncture slot 42, advance generation to 2, erase content_ref.
    let barrier = coordinator
        .advance_barrier(scope_id, 2, &[42], std::slice::from_ref(&content_ref))
        .expect("advance erasure barrier");
    assert_eq!(barrier.eligibility_generation, 2);
    assert!(coordinator.is_digest_erased(&content_ref));
    assert!(
        coordinator.advance_barrier(scope_id, 1, &[], &[]).is_err(),
        "erasure barrier generation regression must fail closed"
    );

    // 3. Stale-peer resurrection during reconcile is refused before transfer or durability.
    let (refused, effects) = run_guarded_reconcile(&manifest, &events, &coordinator, &envelope);
    assert!(refused.is_err(), "forgotten ciphertext must be refused on sync");
    assert_eq!(effects.transport.calls, 0, "erased digest must be blocked before fetch");
    assert!(effects.durable.stored.is_empty());
    assert_eq!(effects.receipts.count, 0);

    // 4. Direct protected_form verification rejects all resurrection / tamper attempts.
    assert_protected_form_rejections(&manifest, &envelope, &coordinator);

    // 5. Cluster-wide unpin/clearance plan covers every peer and tracks completion.
    assert_cluster_unpin_clearance(&mut coordinator, UnpinTarget {
        scope_id,
        content_ref: &content_ref,
    });
}

fn run_guarded_reconcile(
    manifest: &Manifest,
    events: &std::rc::Rc<std::cell::RefCell<Vec<&'static str>>>,
    coordinator: &crate::custody::erasure_barrier::ErasureBarrierCoordinator,
    envelope: &crate::custody::erasure_barrier::EncryptedScopeEnvelope,
) -> (crate::failures::Result<ReconcileOutcome>, EffectPorts) {
    let mut facts = FactPorts::admitted(events);
    let instance = active(manifest.clone(), &mut facts);
    let mut effects = EffectPorts::admitted(manifest, events);
    let result = {
        let mut guarded = BarrierGuardedRetentionPort::new(&mut effects.retention, coordinator);
        guarded.register_envelope(envelope.clone());
        reconcile(instance, ReconcilePorts {
            authority: &mut facts.authority,
            identity: &mut facts.identity,
            membership: &mut facts.membership,
            placement: &mut facts.placement,
            time: &mut facts.clock,
            resources: &mut facts.resources,
            content: &mut effects.content,
            transport: &mut effects.transport,
            durable: &mut effects.durable,
            retention: &mut guarded,
            observations: &mut effects.observations,
            receipts: &mut effects.receipts,
        })
    };
    debug_assert!(!manifest.contents.is_empty());
    debug_assert!(!envelope.ciphertext_digest.is_empty());
    (result, effects)
}

fn build_transfer_envelope(manifest: &Manifest, action: &molten_core::content_replication::Action) -> TransferEnvelope {
    TransferEnvelope {
        transfer_ref: digest('1'),
        transport_verification_ref: digest('2'),
        operation_id: action.operation_id.clone(),
        content_ref: action.content_ref.clone(),
        manifest_ref: manifest.contents[0].manifest_ref.clone(),
        source_peer: action.source_peer.clone().unwrap_or_default(),
        target_peer: action.target_peer.clone(),
        generation: manifest.generation,
        membership_epoch: manifest.membership_epoch,
        placement_epoch: manifest.placement_epoch,
        encoded_bytes: action.encoded_bytes,
        protected: true,
    }
}

fn assert_protected_form_rejections(
    manifest: &Manifest,
    envelope: &crate::custody::erasure_barrier::EncryptedScopeEnvelope,
    coordinator: &crate::custody::erasure_barrier::ErasureBarrierCoordinator,
) {
    let plan = molten_core::content_replication::plan(&ReconcileInput {
        manifest: manifest.clone(),
        inventory: Inventory {
            replicas: vec![source_replica(manifest)],
        },
        peers: vec![
            peer(PeerSpec {
                id: "peer-a",
                domain: "zone-a",
            }),
            peer(PeerSpec {
                id: "peer-b",
                domain: "zone-b",
            }),
        ],
        history: Vec::new(),
        observed_tick: 1,
    })
    .expect("plan");
    assert!(!plan.actions.is_empty());
    let action = plan.actions.first().expect("transfer action");
    let transfer_env = build_transfer_envelope(manifest, action);

    // (a) Scope-relabeling resurrection attack refused.
    let relabeled = crate::custody::erasure_barrier::EncryptedScopeEnvelope {
        scope_id: "project:other-scope".to_string(),
        ..envelope.clone()
    };
    assert!(
        verify_protected_form_with_barrier(
            action,
            &transfer_env,
            &crate::custody::erasure_barrier::ProtectedForm::EncryptedScopeEnvelope(relabeled),
            coordinator,
        )
        .is_err()
    );

    let mut new_digest_action = action.clone();
    new_digest_action.content_ref = digest('f');
    let mut new_digest_transfer = transfer_env;
    new_digest_transfer.content_ref = digest('f');
    assert_slot_and_generation_checks(&new_digest_action, &new_digest_transfer, &envelope.scope_id, coordinator);
}

fn make_scope_form(
    scope_id: &str,
    eligibility_generation: u64,
    key_tree_slot: u32,
) -> crate::custody::erasure_barrier::ProtectedForm {
    crate::custody::erasure_barrier::ProtectedForm::EncryptedScopeEnvelope(
        crate::custody::erasure_barrier::EncryptedScopeEnvelope {
            scope_id: scope_id.to_string(),
            ciphertext_digest: digest('f'),
            eligibility_generation,
            key_tree_slot,
            key_tree_root_ref: digest('9'),
        },
    )
}

fn assert_slot_and_generation_checks(
    action: &molten_core::content_replication::Action,
    transfer: &TransferEnvelope,
    scope_id: &str,
    coordinator: &crate::custody::erasure_barrier::ErasureBarrierCoordinator,
) {
    // (b) Punctured key slot refused even with a brand-new ciphertext digest.
    let punctured = make_scope_form(scope_id, 2, 42);
    assert!(verify_protected_form_with_barrier(action, transfer, &punctured, coordinator).is_err());

    // (c) Stale generation < barrier generation refused.
    let stale_gen = make_scope_form(scope_id, 1, 99);
    assert!(verify_protected_form_with_barrier(action, transfer, &stale_gen, coordinator).is_err());

    // (d) Fresh generation + unpunctured slot + protected=true is admitted, protected=false refused.
    let valid_new = make_scope_form(scope_id, 2, 99);
    assert!(verify_protected_form_with_barrier(action, transfer, &valid_new, coordinator).is_ok());
    let mut stripped_transfer = transfer.clone();
    stripped_transfer.protected = false;
    assert!(verify_protected_form_with_barrier(action, &stripped_transfer, &valid_new, coordinator).is_err());
}

struct UnpinTarget<'a> {
    scope_id: &'a str,
    content_ref: &'a str,
}

fn assert_cluster_unpin_clearance(
    coordinator: &mut crate::custody::erasure_barrier::ErasureBarrierCoordinator,
    target: UnpinTarget<'_>,
) {
    let peers = vec!["peer-a".to_string(), "peer-b".to_string(), "peer-c".to_string()];
    let authority_ref = digest('e');
    let clearance_plan = coordinator
        .plan_cluster_unpin(crate::custody::erasure_barrier::ClusterUnpinPlanInput {
            scope_id: target.scope_id,
            peers: &peers,
            authority_ref: &authority_ref,
        })
        .expect("cluster unpin plan");
    assert_eq!(clearance_plan.unpin_targets.len(), 3);
    assert!(!coordinator.is_plan_cleared(&clearance_plan));
    for peer_id in &peers {
        coordinator
            .record_peer_unpinned(crate::custody::erasure_barrier::PeerUnpinRecord {
                peer_id,
                ciphertext_digest: target.content_ref,
            })
            .expect("record unpin");
    }
    assert!(coordinator.is_plan_cleared(&clearance_plan));
}
