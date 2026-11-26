//! Fixture projectors and protocol inputs.

use crate::choreography::*;
use crate::denial::*;
use crate::manifest::*;

/// Projects linear scripts by keeping the steps a role takes part in; refuses every choice. It is a
/// test oracle for linear scripts only, not a projectability decision procedure.
pub struct ScriptProjector;

impl Projector for ScriptProjector {
    fn project_endpoints(&self, global: &Global, roles: &[RoleId]) -> Result<Option<Vec<Local>>> {
        let mut endpoints = Vec::with_capacity(roles.len());
        for role in roles {
            let Some(local) = project_script(global, *role) else {
                return Ok(None);
            };
            endpoints.push(local);
        }
        Ok(Some(endpoints))
    }
}

fn project_script(global: &Global, role: RoleId) -> Option<Local> {
    let mut actions = Vec::with_capacity(16);
    let mut current = global;
    for _step in 0..=crate::rules::MAX_PROTOCOL_STEPS {
        let (from, to, label, payload_tag, next) = match current {
            Global::End => return Some(local_script(actions)),
            Global::Choice { .. } => return None,
            Global::Comm {
                from,
                to,
                label,
                payload_tag,
                next,
            } => (*from, *to, *label, *payload_tag, next),
        };
        if actions.len() >= crate::rules::MAX_PROTOCOL_STEPS {
            return None;
        }
        if from == role {
            actions.push((true, to, label, payload_tag));
        } else if to == role {
            actions.push((false, from, label, payload_tag));
        }
        current = next;
    }
    None
}

fn local_script(actions: Vec<(bool, RoleId, u32, u32)>) -> Local {
    let mut local = Local::End;
    for (is_send, peer, label, payload_tag) in actions.into_iter().rev() {
        let next = Box::new(local);
        local = if is_send {
            Local::Send {
                peer,
                label,
                payload_tag,
                next,
            }
        } else {
            Local::Recv {
                peer,
                label,
                payload_tag,
                next,
            }
        };
    }
    local
}

/// Returns the given endpoints whatever the global, or rejects every global.
pub struct TableProjector(pub Option<Vec<Local>>);

impl Projector for TableProjector {
    fn project_endpoints(&self, _global: &Global, _roles: &[RoleId]) -> Result<Option<Vec<Local>>> {
        Ok(self.0.clone())
    }
}

pub fn names(values: &[&str]) -> Vec<String> {
    values.iter().map(|value| (*value).to_string()).collect()
}

pub fn comm(from_role: &str, to_role: &str, label: &str, payload_tag: &str) -> ProtocolCommInput {
    ProtocolCommInput {
        from_role: from_role.to_string(),
        to_role: to_role.to_string(),
        label: label.to_string(),
        payload_tag: payload_tag.to_string(),
    }
}

pub fn content_ref(byte: char) -> String {
    format!("blake3:{}", core::iter::repeat_n(byte, 64).collect::<String>())
}

/// Registries for roles `client` and `server`, labels `request`, `response`, `ok`, and `retry`,
/// and payloads `request` and `response`.
pub fn registries() -> ProtocolRegistries {
    let payloads = ["request", "response"]
        .iter()
        .enumerate()
        .map(|(index, tag)| ProtocolPayload {
            tag: (*tag).to_string(),
            schema_ref: content_ref('a'),
            payload_id: u32::try_from(index).expect("fixture payload id"),
        })
        .collect::<Vec<_>>();
    build_registries(&names(&["client", "server"]), &names(&["request", "response", "ok", "retry"]), &payloads)
        .expect("fixture registries")
}

pub fn send(peer: RoleId, label: u32, payload_tag: u32, next: Local) -> Local {
    Local::Send {
        peer,
        label,
        payload_tag,
        next: Box::new(next),
    }
}

pub fn recv(peer: RoleId, label: u32, payload_tag: u32, next: Local) -> Local {
    Local::Recv {
        peer,
        label,
        payload_tag,
        next: Box::new(next),
    }
}
