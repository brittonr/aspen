use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

mod binding;
mod retirement;
mod semantic;

const CURRENT_REVISION: u64 = 7;
const NEXT_REVISION: u64 = CURRENT_REVISION + 1;
const STALE_REVISION: u64 = CURRENT_REVISION - 1;

fn artifact(value: &str) -> artifact_binding_core::ArtifactId {
    artifact_binding_core::ArtifactId::try_new(value, IDENTIFIER_MAXIMUM_BYTES).expect("valid artifact fixture")
}

fn key() -> artifact_binding_core::BindingKey {
    artifact_binding_core::BindingKey::try_new("service:search", IDENTIFIER_MAXIMUM_BYTES)
        .expect("valid binding key fixture")
}

fn contract() -> artifact_binding_core::ContractId {
    artifact_binding_core::ContractId::try_new("contract:search-v1", IDENTIFIER_MAXIMUM_BYTES)
        .expect("valid contract fixture")
}

fn snapshot(value: &str) -> artifact_binding_core::SnapshotId {
    artifact_binding_core::SnapshotId::try_new(value, IDENTIFIER_MAXIMUM_BYTES).expect("valid snapshot fixture")
}

fn generation(value: &str) -> artifact_binding_core::GenerationId {
    artifact_binding_core::GenerationId::try_new(value, IDENTIFIER_MAXIMUM_BYTES).expect("valid generation fixture")
}

fn observation(value: &str) -> artifact_binding_core::ObservationId {
    artifact_binding_core::ObservationId::try_new(value, IDENTIFIER_MAXIMUM_BYTES).expect("valid observation fixture")
}

fn current_binding(snapshot: &artifact_binding_core::SnapshotId, target: &str) -> artifact_binding_core::BindingRecord {
    artifact_binding_core::BindingRecord {
        key: key(),
        revision: artifact_binding_core::BindingRevision::new(CURRENT_REVISION),
        target: artifact(target),
        contract: contract(),
        snapshot: snapshot.clone(),
        active: true,
    }
}

fn transition() -> artifact_binding_core::TransitionRequest {
    let snapshot = snapshot("snapshot:cutover");
    let current = current_binding(&snapshot, "artifact:old");
    let successor = artifact_binding_core::ProposedBinding {
        key: key(),
        revision: artifact_binding_core::BindingRevision::new(NEXT_REVISION),
        target: artifact("artifact:new"),
        contract: contract(),
        basis_snapshot: snapshot.clone(),
    };
    debug_assert_eq!(current.key, successor.key);
    debug_assert_eq!(current.snapshot, successor.basis_snapshot);
    artifact_binding_core::TransitionRequest {
        expected: artifact_binding_core::ExpectedBinding {
            key: key(),
            revision: artifact_binding_core::BindingRevision::new(CURRENT_REVISION),
            target: artifact("artifact:old"),
            snapshot: snapshot.clone(),
        },
        observed_current: current,
        proposed_successor: successor,
        compatibility: Some(artifact_binding_core::CompatibilityObservation {
            observation_id: observation("observation:compatibility"),
            snapshot: snapshot.clone(),
            prior_target: artifact("artifact:old"),
            successor_target: artifact("artifact:new"),
            prior_contract: contract(),
            successor_contract: contract(),
            compatible: true,
        }),
        successor_reachability: Some(artifact_binding_core::TargetReachabilityObservation {
            observation_id: observation("observation:reachability"),
            snapshot,
            target: artifact("artifact:new"),
            reachable: true,
        }),
        rollback_target: None,
        policy: artifact_binding_core::TransitionPolicy {
            compatibility_required: true,
            successor_reachability_required: true,
        },
    }
}

fn admitted_gates() -> ProductGateFacts {
    ProductGateFacts {
        target_loaded: true,
        target_verified: true,
        product_compatible: true,
        migration_required: true,
        migration_satisfied: true,
        authority_admitted: true,
        policy_admitted: true,
        provenance_admitted: true,
        resource_admitted: true,
        lifecycle_admitted: true,
    }
}

fn all_complete() -> Vec<artifact_binding_core::RootClassCompleteness> {
    REQUIRED_ROOT_CLASSES
        .iter()
        .map(|class| artifact_binding_core::RootClassCompleteness {
            class: root_class(class).expect("valid root class fixture"),
            complete: true,
        })
        .collect()
}

struct RootSpec<'a> {
    class: &'a str,
    id: &'a str,
    target: &'a str,
}

fn root(spec: RootSpec<'_>) -> artifact_binding_core::GraphRoot {
    artifact_binding_core::GraphRoot {
        class: root_class(spec.class).expect("valid root class fixture"),
        id: artifact_binding_core::RootId::try_new(spec.id, IDENTIFIER_MAXIMUM_BYTES).expect("valid root id fixture"),
        target: artifact(spec.target),
        generation_scope: None,
    }
}

fn inventory(
    snapshot: &artifact_binding_core::SnapshotId,
    old: &artifact_binding_core::GenerationId,
) -> RootInventoryInput {
    RootInventoryInput {
        profile: "sandboxed-component".to_string(),
        snapshot: snapshot.clone(),
        generation: old.clone(),
        instrumented: true,
        roots: Vec::new(),
        edges: Vec::new(),
        class_completeness: all_complete(),
        edge_inventory_complete: true,
        attribution_inventory_complete: true,
        attributions: Vec::new(),
    }
}
