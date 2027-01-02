#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum AmbientEffect {
    Filesystem,
    Network,
    Clock,
    Randomness,
    Process,
    Environment,
}

impl AmbientEffect {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Filesystem => "filesystem",
            Self::Network => "network",
            Self::Clock => "clock",
            Self::Randomness => "randomness",
            Self::Process => "process",
            Self::Environment => "environment",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum EffectTarget {
    FabricPort(crate::fabric::FabricPortKey),
    Ambient(AmbientEffect),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypedEffectRequest {
    pub target: EffectTarget,
    pub operation: String,
    pub input_schema_ref: String,
    pub output_schema_ref: String,
    pub request_ref: String,
    pub generation: super::Generation,
    pub incarnation: super::Incarnation,
    pub accounted_bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EffectIssue {
    TooManyEffects {
        actual: usize,
        maximum: usize,
    },
    DuplicateRequestRef(String),
    StaleGeneration {
        actual: super::Generation,
        active: super::Generation,
    },
    StaleIncarnation {
        actual: super::Incarnation,
        active: super::Incarnation,
    },
    AmbientEffectDenied(AmbientEffect),
    PortNotBound(crate::fabric::FabricPortKey),
    OperationNotAdmitted {
        key: crate::fabric::FabricPortKey,
        operation: String,
    },
    InputSchemaNotAdmitted {
        key: crate::fabric::FabricPortKey,
        schema_ref: String,
    },
    OutputSchemaNotAdmitted {
        key: crate::fabric::FabricPortKey,
        schema_ref: String,
    },
    MalformedOperation(String),
    MalformedSchemaRef {
        field: &'static str,
        value: String,
    },
    MalformedRef {
        field: &'static str,
        value: String,
    },
    BytesExceedEnvelope {
        actual: u64,
        maximum: u64,
    },
}

// r[impl molten.system_extension.typed_effects]
pub fn validate_typed_effects(
    manifest: &super::AdmittedSystemExtensionManifest,
    active_generation: super::Generation,
    active_incarnation: super::Incarnation,
    effects: &[TypedEffectRequest],
) -> Vec<EffectIssue> {
    let mut issues = Vec::with_capacity(effects.len());
    if effects.len() > super::MAX_SYSTEM_EXTENSION_ITEMS {
        issues.push(EffectIssue::TooManyEffects {
            actual: effects.len(),
            maximum: super::MAX_SYSTEM_EXTENSION_ITEMS,
        });
    }
    let request_refs: Vec<_> = effects.iter().map(|effect| effect.request_ref.clone()).collect();
    if super::duplicates(&request_refs) {
        for request_ref in &request_refs {
            if effects.iter().filter(|effect| &effect.request_ref == request_ref).count() > 1 {
                issues.push(EffectIssue::DuplicateRequestRef(request_ref.clone()));
                break;
            }
        }
    }
    for effect in effects {
        validate_effect(manifest, active_generation, active_incarnation, effect, &mut issues);
    }
    debug_assert_eq!(request_refs.len(), effects.len());
    debug_assert!(effects.len() <= super::MAX_SYSTEM_EXTENSION_ITEMS || !issues.is_empty());
    issues
}

fn validate_effect(
    manifest: &super::AdmittedSystemExtensionManifest,
    active_generation: super::Generation,
    active_incarnation: super::Incarnation,
    effect: &TypedEffectRequest,
    issues: &mut Vec<EffectIssue>,
) {
    let before = issues.len();
    if effect.generation != active_generation {
        issues.push(EffectIssue::StaleGeneration {
            actual: effect.generation,
            active: active_generation,
        });
    }
    if effect.incarnation != active_incarnation {
        issues.push(EffectIssue::StaleIncarnation {
            actual: effect.incarnation,
            active: active_incarnation,
        });
    }
    if !super::valid_token(&effect.operation) {
        issues.push(EffectIssue::MalformedOperation(effect.operation.clone()));
    }
    if !super::valid_token(&effect.input_schema_ref) {
        issues.push(EffectIssue::MalformedSchemaRef {
            field: "input-schema-ref",
            value: effect.input_schema_ref.clone(),
        });
    }
    if !super::valid_token(&effect.output_schema_ref) {
        issues.push(EffectIssue::MalformedSchemaRef {
            field: "output-schema-ref",
            value: effect.output_schema_ref.clone(),
        });
    }
    if !super::valid_ref(&effect.request_ref) {
        issues.push(EffectIssue::MalformedRef {
            field: "request-ref",
            value: effect.request_ref.clone(),
        });
    }
    if effect.accounted_bytes > manifest.resources.max_inflight_bytes {
        issues.push(EffectIssue::BytesExceedEnvelope {
            actual: effect.accounted_bytes,
            maximum: manifest.resources.max_inflight_bytes,
        });
    }
    validate_effect_target(manifest, effect, issues);
    debug_assert!(issues.len() >= before);
    debug_assert!(issues.len() > before || effect.generation == active_generation);
}

fn validate_effect_target(
    manifest: &super::AdmittedSystemExtensionManifest,
    effect: &TypedEffectRequest,
    issues: &mut Vec<EffectIssue>,
) {
    let before = issues.len();
    let key = match &effect.target {
        EffectTarget::Ambient(ambient) => {
            issues.push(EffectIssue::AmbientEffectDenied(*ambient));
            return;
        }
        EffectTarget::FabricPort(key) => key,
    };
    let is_bound = manifest
        .required_port_bindings
        .iter()
        .chain(manifest.optional_port_bindings.iter())
        .any(|binding| binding.key == *key);
    if !is_bound {
        issues.push(EffectIssue::PortNotBound(key.clone()));
        return;
    }
    let Some(requirement) = find_requirement(manifest, key) else {
        issues.push(EffectIssue::PortNotBound(key.clone()));
        return;
    };
    if !requirement.operation_classes.contains(&effect.operation) {
        issues.push(EffectIssue::OperationNotAdmitted {
            key: key.clone(),
            operation: effect.operation.clone(),
        });
    }
    if !requirement.input_schema_refs.contains(&effect.input_schema_ref) {
        issues.push(EffectIssue::InputSchemaNotAdmitted {
            key: key.clone(),
            schema_ref: effect.input_schema_ref.clone(),
        });
    }
    if !requirement.output_schema_refs.contains(&effect.output_schema_ref) {
        issues.push(EffectIssue::OutputSchemaNotAdmitted {
            key: key.clone(),
            schema_ref: effect.output_schema_ref.clone(),
        });
    }
    debug_assert!(issues.len() >= before);
    debug_assert!(issues.len() > before || requirement.operation_classes.contains(&effect.operation));
}

fn find_requirement<'a>(
    manifest: &'a super::AdmittedSystemExtensionManifest,
    key: &crate::fabric::FabricPortKey,
) -> Option<&'a crate::fabric::FabricPortRequirement> {
    manifest
        .all_port_requirements()
        .find(|requirement| requirement.port_id == key.port_id && requirement.version == key.version)
}
