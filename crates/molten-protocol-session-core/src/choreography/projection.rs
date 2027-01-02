//! Lowers a protocol global onto the registry-numbered choreography and projects it onto every
//! role through the [`super::Projector`] port.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
type Global = super::Global;
type KernelError = crate::denial::KernelError;
type GlobalScript = crate::manifest::GlobalScript;
type LocalState = super::endpoint::LocalState;
type SymbolRegistries = crate::manifest::SymbolRegistries;
type Result<T, E = KernelError> = crate::denial::Result<T, E>;

/// What projecting a protocol onto its roles yields.
#[derive(Debug, Clone, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum Outcome {
    /// The projectability check rejected the protocol.
    NotProjectable,
    /// A projected endpoint has a shape the local-state model does not admit.
    UnsupportedShape(KernelError),
    /// One local state per registered role, in registry order.
    Endpoints(Vec<LocalState>),
}

/// The choreography a protocol global denotes, with names resolved to registry ids.
pub fn compile_global(global: &GlobalScript, registries: &SymbolRegistries) -> Result<Global> {
    match global {
        GlobalScript::Script(steps) => compile_script(steps, registries),
        GlobalScript::Choice(choice) => compile_choice(choice, registries),
    }
}

fn compile_choice(choice: &crate::manifest::ChoiceInput, registries: &SymbolRegistries) -> Result<Global> {
    let mut branches = Vec::with_capacity(choice.branches.len());
    for branch in &choice.branches {
        branches.push(super::GlobalBranch {
            label: crate::manifest::registry_id(
                &registries.labels,
                &branch.label,
                molten_preserves_core::view::FieldLabel("branch label"),
            )?,
            body: compile_script(&branch.steps, registries)?,
        });
    }
    debug_assert_eq!(branches.len(), choice.branches.len());
    debug_assert!(!choice.decider.is_empty());
    Ok(Global::Choice {
        decider: crate::manifest::registry_id(
            &registries.roles,
            &choice.decider,
            molten_preserves_core::view::FieldLabel("choice decider"),
        )?,
        branches,
    })
}

fn compile_script(steps: &[crate::manifest::CommInput], registries: &SymbolRegistries) -> Result<Global> {
    steps.iter().rev().try_fold(Global::End, |next, step| {
        Ok(Global::Comm {
            from: crate::manifest::registry_id(
                &registries.roles,
                &step.from_role,
                molten_preserves_core::view::FieldLabel("comm from role"),
            )?,
            to: crate::manifest::registry_id(
                &registries.roles,
                &step.to_role,
                molten_preserves_core::view::FieldLabel("comm to role"),
            )?,
            label: crate::manifest::registry_id(
                &registries.labels,
                &step.label,
                molten_preserves_core::view::FieldLabel("comm label"),
            )?,
            payload_tag: crate::manifest::registry_id(
                &registries.payloads,
                &step.payload_tag,
                molten_preserves_core::view::FieldLabel("comm payload tag"),
            )?,
            next: Box::new(next),
        })
    })
}

/// Compiles `global`, projects it onto every registered role, and lowers each projection to its
/// endpoint-local state.
// r[impl molten.fabric_transport.no_std_protocol_session_kernel]
pub fn project_roles(
    global: &GlobalScript,
    registries: &SymbolRegistries,
    projector: &impl super::Projector,
) -> Result<Outcome> {
    let compiled = compile_global(global, registries)?;
    let roles = registries.roles.iter().map(|role| role.id).collect::<Vec<super::RoleId>>();
    let Some(locals) = projector.project_endpoints(&compiled, &roles)? else {
        return Ok(Outcome::NotProjectable);
    };
    if locals.len() != roles.len() {
        return Err(KernelError::artifact(format!(
            "choreography projection returned {} endpoints for {} roles",
            locals.len(),
            roles.len()
        )));
    }
    let mut states = Vec::with_capacity(locals.len());
    for local in &locals {
        match super::endpoint::local_state(local, registries) {
            Ok(state) => states.push(state),
            Err(error) => return Ok(Outcome::UnsupportedShape(error)),
        }
    }
    debug_assert_eq!(states.len(), roles.len());
    debug_assert_eq!(states.len(), locals.len());
    Ok(Outcome::Endpoints(states))
}
