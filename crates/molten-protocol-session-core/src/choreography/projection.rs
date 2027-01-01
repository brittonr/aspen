//! Lowers a protocol global onto the registry-numbered choreography and projects it onto every
//! role through the [`super::Projector`] port.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
type Global = super::Global;
type ProtocolError = crate::denial::ProtocolError;
type ProtocolGlobal = crate::manifest::ProtocolGlobal;
type ProtocolLocalState = super::endpoint::ProtocolLocalState;
type ProtocolRegistries = crate::manifest::ProtocolRegistries;
type Result<T, E = ProtocolError> = crate::denial::Result<T, E>;

/// What projecting a protocol onto its roles yields.
#[derive(Debug, Clone, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum Outcome {
    /// The projectability check rejected the protocol.
    NotProjectable,
    /// A projected endpoint has a shape the local-state model does not admit.
    UnsupportedShape(ProtocolError),
    /// One local state per registered role, in registry order.
    Endpoints(Vec<ProtocolLocalState>),
}

/// The choreography a protocol global denotes, with names resolved to registry ids.
pub fn compile_global(global: &ProtocolGlobal, registries: &ProtocolRegistries) -> Result<Global> {
    match global {
        ProtocolGlobal::Script(steps) => compile_script(steps, registries),
        ProtocolGlobal::Choice(choice) => compile_choice(choice, registries),
    }
}

fn compile_choice(choice: &crate::manifest::ProtocolChoiceInput, registries: &ProtocolRegistries) -> Result<Global> {
    let mut branches = Vec::with_capacity(choice.branches.len());
    for branch in &choice.branches {
        branches.push(super::GlobalBranch {
            label: crate::manifest::registry_id(&registries.labels, &branch.label, "branch label")?,
            body: compile_script(&branch.steps, registries)?,
        });
    }
    Ok(Global::Choice {
        decider: crate::manifest::registry_id(&registries.roles, &choice.decider, "choice decider")?,
        branches,
    })
}

fn compile_script(steps: &[crate::manifest::ProtocolCommInput], registries: &ProtocolRegistries) -> Result<Global> {
    let mut global = Global::End;
    for step in steps.iter().rev() {
        global = Global::Comm {
            from: crate::manifest::registry_id(&registries.roles, &step.from_role, "comm from role")?,
            to: crate::manifest::registry_id(&registries.roles, &step.to_role, "comm to role")?,
            label: crate::manifest::registry_id(&registries.labels, &step.label, "comm label")?,
            payload_tag: crate::manifest::registry_id(&registries.payloads, &step.payload_tag, "comm payload tag")?,
            next: Box::new(global),
        };
    }
    Ok(global)
}

/// Compiles `global`, projects it onto every registered role, and lowers each projection to its
/// endpoint-local state.
// r[impl molten.fabric_transport.no_std_protocol_session_kernel]
pub fn project_roles(
    global: &ProtocolGlobal,
    registries: &ProtocolRegistries,
    projector: &impl super::Projector,
) -> Result<Outcome> {
    let compiled = compile_global(global, registries)?;
    let roles = registries.roles.iter().map(|role| role.id).collect::<Vec<super::RoleId>>();
    let Some(locals) = projector.project_endpoints(&compiled, &roles)? else {
        return Ok(Outcome::NotProjectable);
    };
    if locals.len() != roles.len() {
        return Err(ProtocolError::artifact(format!(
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
    Ok(Outcome::Endpoints(states))
}
