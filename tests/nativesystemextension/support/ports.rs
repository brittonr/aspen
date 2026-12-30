use molten::fabric::*;

use super::fixture::*;
pub(super) fn effect_descriptor() -> FabricPortDescriptor {
    FabricPortDescriptor {
        schema: FABRIC_PORT_DESCRIPTOR_SCHEMA.to_string(),
        port_id: EFFECT_PORT_ID.to_string(),
        version: EFFECT_PORT_VERSION.to_string(),
        class: FabricPortClass::Evidence,
        operation_classes: vec![EFFECT_OPERATION.to_string()],
        input_schema_refs: vec![effect_input_schema()],
        output_schema_refs: vec![effect_output_schema()],
        authority_requirements: vec![FabricAuthority::Evidence],
        resource_requirements: vec![FabricResource::Diagnostics],
        determinism: DeterminismClass::ExternalEffect,
        replay: ReplayClass::RecordedEffectRequired,
        implementation_profile: "native-fixture-effect-v1".to_string(),
        conformance_refs: vec![HASH_A.to_string()],
        non_claims: REQUIRED_FABRIC_NON_CLAIMS.to_vec(),
        enabled: true,
    }
}

pub(super) fn effect_requirement() -> FabricPortRequirement {
    FabricPortRequirement {
        port_id: EFFECT_PORT_ID.to_string(),
        version: EFFECT_PORT_VERSION.to_string(),
        class: FabricPortClass::Evidence,
        operation_classes: vec![EFFECT_OPERATION.to_string()],
        input_schema_refs: vec![effect_input_schema()],
        output_schema_refs: vec![effect_output_schema()],
        allowed_authorities: vec![FabricAuthority::Evidence],
        available_resources: vec![FabricResource::Diagnostics],
        expected_determinism: DeterminismClass::ExternalEffect,
        expected_replay: ReplayClass::RecordedEffectRequired,
        expected_profile: "native-fixture-effect-v1".to_string(),
    }
}
