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
            Global::End => {
                assert!(actions.len() <= crate::rules::MAX_PROTOCOL_STEPS);
                assert!(matches!(current, Global::End));
                return Some(local_script(actions));
            }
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
    let is_empty_script = actions.is_empty();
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
    assert_eq!(matches!(local, Local::End), is_empty_script);
    if !is_empty_script {
        assert!(matches!(local, Local::Send { .. } | Local::Recv { .. }));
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

pub struct CommSpec<'a> {
    pub from_role: &'a str,
    pub to_role: &'a str,
    pub label: &'a str,
    pub payload_tag: &'a str,
}

pub fn comm(spec: CommSpec<'_>) -> CommInput {
    CommInput {
        from_role: spec.from_role.to_string(),
        to_role: spec.to_role.to_string(),
        label: spec.label.to_string(),
        payload_tag: spec.payload_tag.to_string(),
    }
}

pub fn content_ref(byte: char) -> String {
    format!("blake3:{}", core::iter::repeat_n(byte, 64).collect::<String>())
}

/// Registries for roles `client` and `server`, labels `request`, `response`, `ok`, and `retry`,
/// and payloads `request` and `response`.
pub fn registries() -> SymbolRegistries {
    let payloads = ["request", "response"]
        .iter()
        .enumerate()
        .map(|(index, tag)| PayloadSpec {
            tag: (*tag).to_string(),
            schema_ref: content_ref('a'),
            payload_id: u32::try_from(index).expect("fixture payload id"),
        })
        .collect::<Vec<_>>();
    build_registries(&names(&["client", "server"]), &names(&["request", "response", "ok", "retry"]), &payloads)
        .expect("fixture registries")
}

pub struct StepTags {
    pub peer: RoleId,
    pub label: u32,
    pub payload_tag: u32,
}

pub fn send(tags: StepTags, next: Local) -> Local {
    Local::Send {
        peer: tags.peer,
        label: tags.label,
        payload_tag: tags.payload_tag,
        next: Box::new(next),
    }
}

pub fn recv(tags: StepTags, next: Local) -> Local {
    Local::Recv {
        peer: tags.peer,
        label: tags.label,
        payload_tag: tags.payload_tag,
        next: Box::new(next),
    }
}
