use crate::retention::erasure_barrier::{
    EncryptedScopeEnvelope, ErasureBarrierCoordinator, ProtectedForm,
};

use super::*;

#[test]
fn encrypted_scope_envelope_admitted_before_erasure_and_refused_on_resurrection() {
    let events = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let manifest = manifest();
    let content_ref = manifest.contents[0].content_ref.clone();
    let scope_id = "project:mneme-vault";

    let envelope = EncryptedScopeEnvelope {
        scope_id: scope_id.to_string(),
        ciphertext_digest: content_ref.clone(),
        eligibility_generation: 1,
        key_tree_slot: 42,
        key_tree_root_ref: digest('9'),
    };

    // 1. Before erasure, reconcile succeeds with ErasureGuardedRetentionPort and
    //    records the canonical EncryptedScopeEnvelope ref in evidence_refs.
    let mut coordinator = ErasureBarrierCoordinator::new();
    let (expected_env_ref, _) = envelope.canonical_preserves().expect("canonical envelope");
    {
        let mut facts = FactPorts::admitted(&events);
        let instance = active(manifest.clone(), &mut facts);
        let mut effects = EffectPorts::admitted(&manifest, &events);
        let mut guarded = ErasureGuardedRetentionPort::new(&mut effects.retention, &coordinator);
        guarded.register_envelope(envelope.clone());

        let outcome = reconcile(
            instance,
            ReconcilePorts {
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
            },
        )
        .expect("reconcile admitted before erasure");
        assert_eq!(outcome.receipt.decision, ReceiptDecision::Complete);
        assert!(outcome.receipt.evidence_refs.contains(&expected_env_ref));
    }

    // 2. Advance erasure barrier: puncture slot 42, advance generation to 2, erase content_ref.
    let barrier = coordinator
        .advance_barrier(scope_id, 2, &[42], std::slice::from_ref(&content_ref))
        .expect("advance erasure barrier");
    assert_eq!(barrier.eligibility_generation, 2);
    assert!(coordinator.is_digest_erased(&content_ref));

    // Generation regression must fail closed.
    assert!(
        coordinator
            .advance_barrier(scope_id, 1, &[], &[])
            .is_err(),
        "erasure barrier generation regression must fail closed"
    );

    // 3. Stale-peer resurrection during reconcile is refused before transfer or durability!
    {
        let mut facts = FactPorts::admitted(&events);
        let instance = active(manifest.clone(), &mut facts);
        let mut effects = EffectPorts::admitted(&manifest, &events);
        let mut guarded = ErasureGuardedRetentionPort::new(&mut effects.retention, &coordinator);
        guarded.register_envelope(envelope.clone());

        let refused = reconcile(
            instance,
            ReconcilePorts {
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
            },
        );
        assert!(refused.is_err(), "forgotten ciphertext must be refused on sync");
        assert_eq!(effects.transport.calls, 0, "erased digest must be blocked before fetch");
        assert!(effects.durable.stored.is_empty());
        assert_eq!(effects.receipts.count, 0);
    }

    // 4. Direct protected_form verification refuses:
    //    (a) forgotten digest even if relabeled to another scope,
    //    (b) distinct digest encrypted under punctured slot 42,
    //    (c) distinct digest with stale generation < 2,
    //    (d) stripped protected flag on EncryptedScopeEnvelope.
    let plan = molten_core::content_replication::plan(&ReconcileInput {
        manifest: manifest.clone(),
        inventory: Inventory {
            replicas: vec![source_replica(&manifest)],
        },
        peers: vec![peer("peer-a", "zone-a"), peer("peer-b", "zone-b")],
        history: Vec::new(),
        observed_tick: 1,
    })
    .expect("plan");
    let action = plan.actions.first().expect("transfer action");
    let transfer_env = TransferEnvelope {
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
    };

    // (a) Scope-relabeling resurrection attack refused.
    let relabeled = EncryptedScopeEnvelope {
        scope_id: "project:other-scope".to_string(),
        ..envelope.clone()
    };
    assert!(
        verify_protected_form_with_barrier(
            action,
            &transfer_env,
            &ProtectedForm::EncryptedScopeEnvelope(relabeled),
            &coordinator,
        )
        .is_err()
    );

    // (b) Punctured key slot refused even with a brand-new ciphertext digest.
    let mut new_digest_action = action.clone();
    new_digest_action.content_ref = digest('f');
    let mut new_digest_transfer = transfer_env.clone();
    new_digest_transfer.content_ref = digest('f');
    let punctured_slot_env = EncryptedScopeEnvelope {
        scope_id: scope_id.to_string(),
        ciphertext_digest: digest('f'),
        eligibility_generation: 2,
        key_tree_slot: 42,
        key_tree_root_ref: digest('9'),
    };
    assert!(
        verify_protected_form_with_barrier(
            &new_digest_action,
            &new_digest_transfer,
            &ProtectedForm::EncryptedScopeEnvelope(punctured_slot_env),
            &coordinator,
        )
        .is_err()
    );

    // (c) Stale generation < barrier generation refused.
    let stale_gen_env = EncryptedScopeEnvelope {
        scope_id: scope_id.to_string(),
        ciphertext_digest: digest('f'),
        eligibility_generation: 1,
        key_tree_slot: 99,
        key_tree_root_ref: digest('9'),
    };
    assert!(
        verify_protected_form_with_barrier(
            &new_digest_action,
            &new_digest_transfer,
            &ProtectedForm::EncryptedScopeEnvelope(stale_gen_env),
            &coordinator,
        )
        .is_err()
    );

    // (d) Fresh generation + unpunctured slot + protected=true is admitted,
    //     while protected=false is refused.
    let valid_new_env = EncryptedScopeEnvelope {
        scope_id: scope_id.to_string(),
        ciphertext_digest: digest('f'),
        eligibility_generation: 2,
        key_tree_slot: 99,
        key_tree_root_ref: digest('9'),
    };
    assert!(
        verify_protected_form_with_barrier(
            &new_digest_action,
            &new_digest_transfer,
            &ProtectedForm::EncryptedScopeEnvelope(valid_new_env.clone()),
            &coordinator,
        )
        .is_ok()
    );
    let mut stripped_transfer = new_digest_transfer.clone();
    stripped_transfer.protected = false;
    assert!(
        verify_protected_form_with_barrier(
            &new_digest_action,
            &stripped_transfer,
            &ProtectedForm::EncryptedScopeEnvelope(valid_new_env),
            &coordinator,
        )
        .is_err()
    );

    // 5. Cluster-wide unpin/clearance plan covers every peer and tracks completion.
    let peers = vec!["peer-a".to_string(), "peer-b".to_string(), "peer-c".to_string()];
    let clearance_plan = coordinator
        .plan_cluster_unpin(scope_id, &peers, &digest('e'))
        .expect("cluster unpin plan");
    assert_eq!(clearance_plan.unpin_targets.len(), 3);
    assert!(!coordinator.is_plan_cleared(&clearance_plan));
    for peer_id in &peers {
        coordinator
            .record_peer_unpinned(peer_id, &content_ref)
            .expect("record unpin");
    }
    assert!(coordinator.is_plan_cleared(&clearance_plan));
}
