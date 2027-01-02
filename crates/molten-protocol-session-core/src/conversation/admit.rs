//! Protocol manifests: their canonical values, parsing, validation, and installation into one
//! projected endpoint per role.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
mod endpoints;
mod globals;
mod receipts;

pub use endpoints::*;
pub use globals::*;
pub use receipts::*;

use super::wire::*;

type Value = molten_preserves_core::model::PackedValue;
type KernelError = crate::denial::KernelError;
type Result<T, E = KernelError> = crate::denial::Result<T, E>;
type ExchangeManifest = super::kinds::ExchangeManifest;
type ExchangeManifestInput = super::kinds::ExchangeManifestInput;
type InstallReceipt = super::kinds::InstallReceipt;

const PROTOCOL_MANIFEST_SCHEMA: &str = molten_preserves_core::schema::PROTOCOL_MANIFEST_SCHEMA;
const MAX_PROTOCOL_ITEMS: usize = crate::rules::MAX_PROTOCOL_ITEMS;
const MAX_PROTOCOL_STEPS: usize = crate::rules::MAX_PROTOCOL_STEPS;

pub fn exchange_manifest_value(input: &ExchangeManifestInput) -> Result<Value> {
    validate_exchange_manifest_input(input)?;
    let mut payloads = Vec::with_capacity(input.payloads.len());
    for payload in &input.payloads {
        payloads.push(record("payload", vec![string(&payload.tag), string(&payload.schema_ref)]));
    }
    Ok(record("protocol-manifest-v1", vec![
        string(PROTOCOL_MANIFEST_SCHEMA),
        record("protocol-id", vec![string(&input.protocol_id)]),
        record("roles", vec![strings_sequence(&input.roles)]),
        record("labels", vec![strings_sequence(&input.labels)]),
        record("payloads", vec![sequence(payloads)]),
        record("global", vec![input.global.clone()]),
        record("policy", vec![refs_sequence(&input.policy_refs)]),
        record("capability", vec![refs_sequence(&input.capability_refs)]),
        record("resource", vec![refs_sequence(&input.resource_refs)]),
        checks_value(&["finite-protocol", "canonical-protocol-manifest", "transport-neutral"]),
    ]))
}

pub fn parse_exchange_manifest(value: &Value) -> Result<ExchangeManifest> {
    let fields = simple_record(
        value,
        molten_preserves_core::view::FieldLabel("protocol-manifest-v1"),
        10,
        "expected <protocol-manifest-v1 ...>",
    )?;
    require_schema(
        &fields[0],
        PROTOCOL_MANIFEST_SCHEMA,
        molten_preserves_core::view::FieldLabel("protocol manifest schema"),
    )?;
    let checks = parse_checks(&fields[9])?;
    require_check(&checks, "finite-protocol", molten_preserves_core::view::FieldLabel("protocol manifest"))?;
    let protocol_id = record_string(&fields[1], "protocol-id")?;
    crate::rules::validate_exchange_id(&protocol_id)?;
    let roles = parse_string_sequence(&fields[2], "roles")?;
    let labels = parse_string_sequence(&fields[3], "labels")?;
    let payloads = parse_payloads(&fields[4])?;
    let global_value = record_value(&fields[5], "global")?;
    let global = parse_choreography_script(&global_value)?;
    let policy_refs = parse_ref_sequence(&fields[6], "policy")?;
    let capability_refs = parse_ref_sequence(&fields[7], "capability")?;
    let resource_refs = parse_ref_sequence(&fields[8], "resource")?;
    let manifest = ExchangeManifest {
        manifest_ref: canonical_hash(value),
        protocol_id,
        roles,
        labels,
        payloads,
        global,
        global_value,
        policy_refs,
        capability_refs,
        resource_refs,
        value: value.clone(),
    };
    validate_exchange_manifest(&manifest)?;
    debug_assert_eq!(fields.len(), 10);
    debug_assert!(!manifest.manifest_ref.is_empty());
    Ok(manifest)
}

pub fn install_exchange_manifest_value(
    value: &Value,
    projector: &impl crate::choreography::Projector,
) -> Result<InstallReceipt> {
    let manifest = parse_exchange_manifest(value)?;
    install_exchange_manifest(&manifest, projector)
}

/// Projects the manifest onto every role through `projector` and binds the endpoints, or the
/// projection refusal, into a canonical install receipt.
// r[impl molten.fabric_transport.no_std_protocol_session_kernel]
pub fn install_exchange_manifest(
    manifest: &ExchangeManifest,
    projector: &impl crate::choreography::Projector,
) -> Result<InstallReceipt> {
    let registries = crate::manifest::build_registries(&manifest.roles, &manifest.labels, &manifest.payloads)?;
    let outcome = crate::choreography::projection::project_roles(&manifest.global, &registries, projector)?;
    let states = match outcome {
        crate::choreography::projection::Outcome::Endpoints(states) => states,
        crate::choreography::projection::Outcome::NotProjectable => {
            return install_receipt(manifest, &registries, Vec::new(), "deny", vec![
                "trellis projectability rejected protocol".to_string(),
            ]);
        }
        crate::choreography::projection::Outcome::UnsupportedShape(error) => {
            return install_receipt(manifest, &registries, Vec::new(), "deny", vec![format!(
                "unsupported projected endpoint shape: {}",
                error.rendered()
            )]);
        }
    };
    let mut endpoints = Vec::with_capacity(states.len());
    for (role, local_state) in registries.roles.iter().zip(states) {
        endpoints.push(role_projection_value(manifest, role, local_state)?);
    }
    debug_assert_eq!(endpoints.len(), registries.roles.len());
    debug_assert!(!manifest.manifest_ref.is_empty());
    install_receipt(manifest, &registries, endpoints, "pass", Vec::new())
}

fn validate_exchange_manifest_input(input: &ExchangeManifestInput) -> Result<()> {
    crate::rules::validate_exchange_id(&input.protocol_id)?;
    crate::rules::validate_unique_names(&input.roles, "protocol roles")?;
    crate::rules::validate_unique_names(&input.labels, "protocol labels")?;
    crate::rules::ensure_count_at_most(
        crate::rules::CountBound {
            actual: input.payloads.len(),
            maximum: MAX_PROTOCOL_ITEMS,
        },
        "protocol payloads",
    )?;
    for payload in &input.payloads {
        crate::rules::validate_name(&payload.tag, molten_preserves_core::view::FieldLabel("protocol payload tag"))?;
        crate::rules::require_ref(
            &payload.schema_ref,
            molten_preserves_core::view::FieldLabel("protocol payload schema ref"),
        )?;
    }
    crate::rules::validate_refs(&input.policy_refs, "protocol policy ref")?;
    crate::rules::validate_refs(&input.capability_refs, "protocol capability ref")?;
    crate::rules::validate_refs(&input.resource_refs, "protocol resource ref")?;
    parse_choreography_script(&input.global)?;
    debug_assert!(!input.protocol_id.is_empty());
    debug_assert!(input.payloads.len() <= MAX_PROTOCOL_ITEMS);
    Ok(())
}

fn validate_exchange_manifest(manifest: &ExchangeManifest) -> Result<()> {
    crate::rules::validate_exchange_id(&manifest.protocol_id)?;
    crate::rules::validate_unique_names(&manifest.roles, "protocol roles")?;
    crate::rules::validate_unique_names(&manifest.labels, "protocol labels")?;
    let mut payload_names = Vec::with_capacity(manifest.payloads.len());
    for payload in &manifest.payloads {
        payload_names.push(payload.tag.clone());
        crate::rules::require_ref(
            &payload.schema_ref,
            molten_preserves_core::view::FieldLabel("protocol payload schema ref"),
        )?;
    }
    crate::rules::validate_unique_names(&payload_names, "protocol payloads")?;
    validate_global_names(&manifest.global, manifest)
}

fn validate_global_names(global: &crate::manifest::GlobalScript, manifest: &ExchangeManifest) -> Result<()> {
    match global {
        crate::manifest::GlobalScript::Script(steps) => validate_steps(steps, manifest),
        crate::manifest::GlobalScript::Choice(choice) => {
            crate::rules::require_member(
                &choice.decider,
                &manifest.roles,
                molten_preserves_core::view::FieldLabel("protocol choice decider"),
            )?;
            crate::rules::validate_unique_branch_labels(&choice.branches)?;
            for branch in &choice.branches {
                crate::rules::require_member(
                    &branch.label,
                    &manifest.labels,
                    molten_preserves_core::view::FieldLabel("protocol branch label"),
                )?;
                validate_steps(&branch.steps, manifest)?;
            }
            Ok(())
        }
    }
}

fn validate_steps(steps: &[crate::manifest::CommInput], manifest: &ExchangeManifest) -> Result<()> {
    crate::rules::ensure_count_at_most(
        crate::rules::CountBound {
            actual: steps.len(),
            maximum: MAX_PROTOCOL_STEPS,
        },
        "protocol steps",
    )?;
    for step in steps {
        crate::rules::require_member(
            &step.from_role,
            &manifest.roles,
            molten_preserves_core::view::FieldLabel("protocol step from role"),
        )?;
        crate::rules::require_member(
            &step.to_role,
            &manifest.roles,
            molten_preserves_core::view::FieldLabel("protocol step to role"),
        )?;
        crate::rules::require_member(
            &step.label,
            &manifest.labels,
            molten_preserves_core::view::FieldLabel("protocol step label"),
        )?;
        if !manifest.payloads.iter().any(|payload| payload.tag == step.payload_tag) {
            return Err(KernelError::artifact(format!("unknown protocol payload tag {}", step.payload_tag)));
        }
    }
    debug_assert!(steps.len() <= MAX_PROTOCOL_STEPS);
    debug_assert!(steps.iter().all(|step| manifest.payloads.iter().any(|payload| payload.tag == step.payload_tag)));
    Ok(())
}

fn parse_payloads(value: &Value) -> Result<Vec<crate::manifest::PayloadSpec>> {
    let values = field_sequence(value, "payloads")?;
    let mut payloads = Vec::with_capacity(values.len());
    for (index, payload) in values.iter().enumerate() {
        let fields =
            simple_record(payload, molten_preserves_core::view::FieldLabel("payload"), 2, "expected protocol payload")?;
        let tag = required_string(&fields[0], "payload tag")?;
        let schema_ref = required_ref(&fields[1], "payload schema ref")?;
        payloads.push(crate::manifest::PayloadSpec {
            tag,
            schema_ref,
            payload_id: u32::try_from(index)
                .map_err(|error| KernelError::artifact(format!("payload id out of range: {error}")))?,
        });
    }
    Ok(payloads)
}
