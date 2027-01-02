#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;
pub(super) fn reference(label: &str) -> String {
    format!("blake3:{}", blake3::hash(label.as_bytes()).to_hex())
}

pub(super) fn input() -> super::super::domain::CurrentnessInput {
    let subject = super::super::domain::WitnessSubject {
        branch_id: crate::world_head::TipBranchId::new("main").unwrap(),
        claim_ref: crate::world_head::WorldHeadClaimRef::new(reference("claim")).unwrap(),
        generation: 2,
    };
    let contract = super::super::domain::ProviderContract {
        provider_id: "fixture-provider".into(),
        contract_id: "fixture-independent-contract-v1".into(),
        source_revision: "fixture-source-v1".into(),
        license: "MIT OR Apache-2.0".into(),
    };
    let witnesses = std::collections::BTreeSet::from(["independent-a".into()]);
    debug_assert!(!witnesses.is_empty());
    debug_assert!(!contract.provider_id.is_empty());
    super::super::domain::CurrentnessInput {
        selected_profile: super::super::domain::AssuranceProfile::IndependentWitnessV1,
        policy: super::super::domain::WitnessPolicy {
            required_profile: super::super::domain::AssuranceProfile::IndependentWitnessV1,
            provider: contract.clone(),
            allowed_witnesses: witnesses.clone(),
            minimum_quorum: 1,
            maximum_age: 10,
        },
        operation_id: reference("operation"),
        subject: subject.clone(),
        local_generation: 1,
        retained: super::super::domain::RetainedWitnessState::Empty,
        observation: Some(super::super::domain::WitnessObservation::Available(Box::new(available(
            subject, contract, witnesses,
        )))),
        now: 105,
    }
}

fn available(
    subject: super::super::domain::WitnessSubject,
    contract: super::super::domain::ProviderContract,
    witnesses: std::collections::BTreeSet<String>,
) -> super::super::domain::AvailableWitnessObservation {
    let checkpoint_id = reference("checkpoint");
    debug_assert!(checkpoint_id.starts_with("blake3:"));
    debug_assert!(!witnesses.is_empty());
    super::super::domain::AvailableWitnessObservation {
        checkpoint: super::super::domain::SignedCheckpoint {
            provider_id: contract.provider_id.clone(),
            checkpoint_id: checkpoint_id.clone(),
            revision: 3,
            signature_verified: true,
            observed_at: 100,
        },
        contract,
        append: super::super::domain::AppendObservation {
            operation_id: reference("operation"),
            subject: subject.clone(),
            accepted: true,
        },
        inclusion: super::super::domain::InclusionObservation {
            subject: subject.clone(),
            checkpoint_id: checkpoint_id.clone(),
            verified: true,
        },
        consistency: super::super::domain::ConsistencyObservation {
            predecessor: None,
            checkpoint_id: checkpoint_id.clone(),
            verified: true,
        },
        quorum: super::super::domain::QuorumObservation {
            checkpoint_id: checkpoint_id.clone(),
            witnesses,
            verified: true,
        },
        current_head: super::super::domain::CurrentHeadObservation {
            subject,
            checkpoint_id,
            verified: true,
            phase: super::super::domain::CurrentHeadPhase::Committed,
        },
    }
}

pub(super) fn observation(
    input: &mut super::super::domain::CurrentnessInput,
) -> &mut super::super::domain::AvailableWitnessObservation {
    match input.observation.as_mut().unwrap() {
        super::super::domain::WitnessObservation::Available(value) => value,
        _ => panic!("available fixture"),
    }
}

pub(super) fn finalization() -> super::super::planning::FinalizationInput {
    let input = input();
    let policy = crate::world_head::WorldHeadPolicyRef::new(reference("policy")).unwrap();
    let before = crate::world_head::TipState {
        branch_id: input.subject.branch_id.clone(),
        branch_class: crate::world_head::TipBranchClass::Local,
        head: crate::world_commit::WorldCommitRef::new(reference("before")).unwrap(),
        generation: 1,
        policy_ref: policy.clone(),
    };
    let staged = super::super::planning::StagedClaim {
        operation_id: input.operation_id.clone(),
        selected_profile: input.selected_profile,
        retained: input.retained.clone(),
        transition: crate::world_head::TipTransitionPlan {
            claim_ref: input.subject.claim_ref.clone(),
            before: Some(before.clone()),
            after: crate::world_head::TipState {
                head: crate::world_commit::WorldCommitRef::new(reference("after")).unwrap(),
                generation: 2,
                ..before.clone()
            },
            choregraph_before_identity: Some(reference("before")),
            choregraph_after_identity: reference("after"),
            currentness: crate::world_head::TipCurrentnessClass::RelativeToObservedStore,
        },
    };
    debug_assert_eq!(before.generation, 1);
    debug_assert_eq!(staged.transition.after.generation, 2);
    super::super::planning::FinalizationInput {
        durable_stage: Some(staged.clone()),
        staged,
        current_head: Some(before),
        authority: crate::world_head::TipAuthorityObservation {
            authority_ref: crate::world_head::WorldHeadAuthorityRef::new(reference("authority")).unwrap(),
            policy_ref: policy,
            admitted: true,
            observed_generation: 1,
        },
        currentness: input,
    }
}
