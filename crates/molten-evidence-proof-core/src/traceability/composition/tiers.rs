//! Layered proof manifests: pure-core, gate, replay, release and readback layers whose child links
//! may only bind lower layers, never a denied layer, and never form a cycle.

use super::super::checks::*;
use super::super::encode::*;
use super::proofs::*;
use crate::denial::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

const LAYERED_DIAGNOSTICS: &str = "layered proof diagnostics";

/// Proof layers keyed by id.
pub type LayersById<'a> = alloc::collections::BTreeMap<String, &'a ProofLayerInput>;

/// Composes proof layers over one subject; a stale, misdirected, unsupported, denied-child or
/// cyclic link denies the manifest.
// r[impl molten.evidence_gates.layered_proof_sound_composition]
pub fn build_layered_proof_manifest(input: &LayeredProofInput) -> Result<LayeredProofManifest> {
    validate_ref(&input.subject_ref, "layered proof subject")?;
    ensure_count_at_most(input.layers.len(), MAX_PROOF_LAYERS, "proof layers")?;
    let mut diagnostics = layered_proof_diagnostics(input)?;
    diagnostics.sort();
    let decision = if diagnostics.is_empty() { "pass" } else { "deny" };
    let mut layers = input.layers.clone();
    layers.sort_by(|left, right| left.id.cmp(&right.id));
    let value = layered_proof_value(&input.subject_ref, &layers, decision, &diagnostics)?;
    Ok(LayeredProofManifest {
        decision: decision.to_owned(),
        subject_ref: input.subject_ref.clone(),
        layers,
        diagnostics,
        manifest_ref: molten_preserves_core::build::canonical_hash(&value),
        value,
    })
}

fn layered_proof_diagnostics(input: &LayeredProofInput) -> Result<Vec<String>> {
    let max_diagnostics = diagnostic_bound(&input.layers)?;
    let mut diagnostics = Vec::with_capacity(input.layers.len().saturating_add(1));
    let mut sink = Sink::new(&mut diagnostics, max_diagnostics, LAYERED_DIAGNOSTICS);
    if input.layers.is_empty() {
        sink.push("missing-layers")?;
    }
    let mut ids = alloc::collections::BTreeSet::new();
    for layer in &input.layers {
        validate_layer(layer)?;
        if !ids.insert(layer.id.clone()) {
            sink.push(format!("duplicate-layer:{}", layer.id))?;
        }
        if layer.subject_ref != input.subject_ref {
            sink.push(format!("wrong-subject:{}", layer.id))?;
        }
        if layer.role == "operator-readback" && layer.decision == "pass" {
            sink.push(format!("diagnostic-readback-used-as-pass:{}", layer.id))?;
        }
    }
    let by_id = input.layers.iter().map(|layer| (layer.id.clone(), layer)).collect::<LayersById<'_>>();
    ensure_count_at_most(by_id.len(), MAX_PROOF_LAYERS, "proof layer ids")?;
    let denied = effectively_denied_layers(&by_id);
    for layer in &input.layers {
        child_link_diagnostics(layer, &by_id, &denied, &mut sink)?;
    }
    for cycle in layer_cycles(&by_id)? {
        sink.push(format!("cycle:{cycle}"))?;
    }
    Ok(diagnostics)
}

fn diagnostic_bound(layers: &[ProofLayerInput]) -> Result<usize> {
    let layer_diagnostics =
        checked_mul_count(layers.len(), MAX_LAYER_DIRECT_DIAGNOSTICS_PER_LAYER, LAYERED_DIAGNOSTICS)?;
    let child_count = layers
        .iter()
        .try_fold(0_usize, |count, layer| checked_add_count(count, layer.child_ids.len(), "proof layer child ids"))?;
    let child_diagnostics = checked_mul_count(child_count, MAX_LAYER_LINK_DIAGNOSTICS_PER_CHILD, LAYERED_DIAGNOSTICS)?;
    let with_missing = checked_add_count(layer_diagnostics, 1, LAYERED_DIAGNOSTICS)?;
    let with_children = checked_add_count(with_missing, child_diagnostics, LAYERED_DIAGNOSTICS)?;
    checked_add_count(with_children, layers.len(), LAYERED_DIAGNOSTICS)
}

/// Stale, wrong-subject, unsupported-role, and denied-child diagnostics for one layer's child
/// links.
fn child_link_diagnostics(
    layer: &ProofLayerInput,
    by_id: &LayersById<'_>,
    denied: &alloc::collections::BTreeSet<String>,
    sink: &mut Sink<'_>,
) -> Result<()> {
    for child in &layer.child_ids {
        let Some(child_layer) = by_id.get(child) else {
            sink.push(format!("stale-child:{}:{child}", layer.id))?;
            continue;
        };
        if child_layer.subject_ref != layer.subject_ref {
            sink.push(format!("wrong-child-subject:{}:{child}", layer.id))?;
        }
        if !role_can_bind(&layer.role, &child_layer.role) {
            sink.push(format!("unsupported-layer-link:{}:{}", layer.role, child_layer.role))?;
        }
        if layer.decision == "pass" && denied.contains(child) {
            sink.push(format!("denied-child-layer:{}:{child}", layer.id))?;
        }
    }
    Ok(())
}

fn validate_layer(layer: &ProofLayerInput) -> Result<()> {
    validate_text("proof layer id", &layer.id)?;
    validate_layer_role(&layer.role)?;
    validate_ref(&layer.subject_ref, "proof layer subject")?;
    validate_decision(&layer.decision)?;
    validate_string_list("proof layer child ids", &layer.child_ids, MAX_PROOF_LAYERS)?;
    validate_ref_list("proof layer evidence refs", &layer.evidence_refs, MAX_RECEIPT_REFS)?;
    validate_string_list("proof layer caveats", &layer.caveats, MAX_RECEIPT_REFS)
}

/// Layers whose own decision is not `pass`, plus every layer that transitively binds one.
// r[impl molten.evidence_gates.layered_proof_sound_composition]
fn effectively_denied_layers(by_id: &LayersById<'_>) -> alloc::collections::BTreeSet<String> {
    let mut denied = by_id
        .iter()
        .filter(|(_, layer)| layer.decision != "pass")
        .map(|(id, _)| id.clone())
        .collect::<alloc::collections::BTreeSet<_>>();
    // Each productive round denies at least one more layer, so `by_id.len()` rounds reach the fixed
    // point.
    for _ in 0..by_id.len() {
        let newly_denied = by_id
            .iter()
            .filter(|(id, layer)| !denied.contains(*id) && layer.child_ids.iter().any(|child| denied.contains(child)))
            .map(|(id, _)| id.clone())
            .collect::<Vec<_>>();
        if newly_denied.is_empty() {
            break;
        }
        denied.extend(newly_denied);
    }
    denied
}

/// Three-colour depth-first search: a child on the active recursion path closes a cycle, while a
/// child that already finished (a shared descendant in a diamond) is not revisited. Every layer on
/// a cycle is reported.
// r[impl molten.evidence_gates.layered_proof_sound_composition]
pub fn layer_cycles(by_id: &LayersById<'_>) -> Result<Vec<String>> {
    let mut cycles = alloc::collections::BTreeSet::new();
    let mut finished = alloc::collections::BTreeSet::new();
    let mut active = alloc::collections::BTreeSet::new();
    let mut path: Vec<(&String, &ProofLayerInput, usize)> = Vec::with_capacity(by_id.len());
    for (root_id, root_layer) in by_id {
        if finished.contains(root_id) {
            continue;
        }
        path.clear();
        molten_preserves_core::bounded::push(
            &mut path,
            (root_id, *root_layer, 0),
            MAX_PROOF_LAYERS,
            "proof layer traversal path",
        )?;
        active.insert(root_id.clone());
        while let Some(frame) = path.last_mut() {
            let (current_id, current_layer, next_child) = *frame;
            let Some(child) = current_layer.child_ids.get(next_child) else {
                active.remove(current_id);
                finished.insert(current_id.clone());
                path.pop();
                continue;
            };
            frame.2 = next_child.saturating_add(1);
            if active.contains(child) {
                let start = path.iter().position(|(id, _, _)| *id == child).unwrap_or_default();
                cycles.extend(path[start..].iter().map(|(id, _, _)| (*id).clone()));
                continue;
            }
            if finished.contains(child) {
                continue;
            }
            let Some((child_id, child_layer)) = by_id.get_key_value(child) else {
                continue;
            };
            active.insert(child_id.clone());
            molten_preserves_core::bounded::push(
                &mut path,
                (child_id, *child_layer, 0),
                MAX_PROOF_LAYERS,
                "proof layer traversal path",
            )?;
        }
    }
    Ok(cycles.into_iter().collect())
}

fn role_can_bind(parent: &str, child: &str) -> bool {
    match parent {
        "gate" => child == "pure-core",
        "replay" => child == "pure-core" || child == "gate",
        "release" => child == "pure-core" || child == "gate" || child == "replay",
        "operator-readback" => true,
        _ => false,
    }
}

fn layered_proof_value(
    subject_ref: &str,
    layers: &[ProofLayerInput],
    decision: &str,
    diagnostics: &[String],
) -> Result<molten_preserves_core::model::PackedValue> {
    let layer_values = layers.iter().map(layer_value).collect::<Result<Vec<_>>>()?;
    Ok(molten_preserves_core::build::record("layered-proof-manifest-v1", vec![
        molten_preserves_core::build::string(LAYERED_PROOF_MANIFEST_SCHEMA),
        molten_preserves_core::build::record("decision", vec![molten_preserves_core::build::string(decision)]),
        molten_preserves_core::build::record("subject", vec![molten_preserves_core::build::string(subject_ref)]),
        molten_preserves_core::build::record("layers", vec![molten_preserves_core::build::sequence(layer_values)]),
        molten_preserves_core::build::record("diagnostics", vec![molten_preserves_core::build::sequence(
            string_values(diagnostics)?,
        )]),
        molten_preserves_core::build::record("caveats", vec![molten_preserves_core::build::sequence(vec![
            molten_preserves_core::build::string("layered proof evidence does not promote trust automatically"),
            molten_preserves_core::build::string("operator readbacks are non-normative summaries"),
        ])]),
    ]))
}

fn layer_value(layer: &ProofLayerInput) -> Result<molten_preserves_core::model::PackedValue> {
    Ok(molten_preserves_core::build::record("layer", vec![
        molten_preserves_core::build::record("id", vec![molten_preserves_core::build::string(&layer.id)]),
        molten_preserves_core::build::record("role", vec![molten_preserves_core::build::string(&layer.role)]),
        molten_preserves_core::build::record("subject", vec![molten_preserves_core::build::string(&layer.subject_ref)]),
        molten_preserves_core::build::record("decision", vec![molten_preserves_core::build::string(&layer.decision)]),
        molten_preserves_core::build::record("children", vec![molten_preserves_core::build::sequence(string_values(
            &layer.child_ids,
        )?)]),
        molten_preserves_core::build::record("evidence", vec![molten_preserves_core::build::sequence(string_values(
            &layer.evidence_refs,
        )?)]),
        molten_preserves_core::build::record("caveats", vec![molten_preserves_core::build::sequence(string_values(
            &layer.caveats,
        )?)]),
    ]))
}
