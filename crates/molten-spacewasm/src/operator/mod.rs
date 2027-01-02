//! Explicit fixture commands with genuine isolated signing roots and actual engines.

mod preparation;
#[cfg(test)]
mod smoke;

pub struct Request<'a> {
    pub trust: &'a super::evidence::Trust,
    pub sources: super::evidence::Sources<'a>,
    pub profile: super::profile::Profile,
    pub name: &'a str,
    pub scenario: super::fixture::Scenario,
    pub output: &'a cap_std::fs::Dir,
}

pub fn run(request: Request<'_>) -> Result<preserves::IOValue, String> {
    let mut ready = preparation::prepare(&request)?;
    let value = if request.name == "molten-abi-memory-limit" {
        let report = ready.source.with_admission(|current| {
            super::fixture::admission_denial(request.name, admission_request(&request, &ready, current))
        })??;
        if !report.passed {
            return Err("memory fixture did not produce its exact expected admission denial".into());
        }
        super::status::denial_value(&report, None)
    } else {
        let report = super::fixture::run(execution(&request, &mut ready, None)?)?;
        if !report.passed {
            return Err("actual fixture did not satisfy its exact acceptance criteria".into());
        }
        super::status::value(&report, None)
    };
    publish(request.output, &value)?;
    debug_assert!(!request.name.is_empty());
    debug_assert!(value.is_record());
    Ok(value)
}

fn admission_request<'a>(
    request: &'a Request<'_>,
    ready: &'a preparation::Ready,
    current: super::admission::Authority<'a>,
) -> super::admission::Request<'a> {
    let binding = &ready.binding;
    super::admission::Request {
        engine: super::profile::ID,
        profile: Some(&request.profile),
        bytes: &ready.bytes,
        artifact_ref: &binding.artifact,
        actor: &binding.actor,
        generation: binding.generation,
        authority_ref: &binding.authority,
        resource_ref: &binding.resource,
        current,
        evidence: Some(&ready.verified),
    }
}

fn execution<'a>(
    request: &'a Request<'_>,
    ready: &'a mut preparation::Ready,
    host: Option<std::rc::Rc<dyn super::host::HostPort>>,
) -> Result<super::fixture::Request<'a>, String> {
    let plan = ready
        .source
        .with_admission(|current| super::admission::admit(admission_request(request, ready, current)))?
        .map_err(|_| "fixture module was denied before construction".to_owned())?;
    let host = host.unwrap_or_else(|| authorized(request, ready));
    let hostcalls = expected_calls(request, &ready.binding)?;
    let expected = super::fixture::Expectation {
        scenario: request.scenario.clone(),
        output: preparation::expected_output(request, ready)?,
        hostcalls,
    };
    let start = super::engine::Start {
        plan,
        binding: ready.binding.clone(),
        current: ready.source.clone(),
        host,
        input: std::mem::take(&mut ready.input),
        logical_turn: 1,
    };
    debug_assert_eq!(start.logical_turn, 1);
    debug_assert!(!ready.contexts.is_empty());
    Ok(super::fixture::Request {
        name: request.name,
        bytes: &ready.bytes,
        start,
        contexts: &ready.contexts,
        expected,
    })
}

fn authorized(request: &Request<'_>, ready: &preparation::Ready) -> std::rc::Rc<dyn super::host::HostPort> {
    let effects = std::rc::Rc::new(super::fixtureeffects::Effects::new(request.scenario.clone()));
    std::rc::Rc::new(super::authority::AuthorizedHost {
        authority: ready.source.clone(),
        effects,
    })
}

fn expected_calls(
    request: &Request<'_>,
    binding: &super::continuation::Binding,
) -> Result<Vec<super::receipt::Hostcall>, String> {
    if request.name != "molten-abi-hostcall"
        || matches!(
            request.scenario,
            super::fixture::Scenario::StaleGeneration | super::fixture::Scenario::Cancel { .. }
        )
    {
        return Ok(Vec::new());
    }
    let response = match &request.scenario {
        super::fixture::Scenario::HostTrap { reason } => {
            super::receipt::Response::Failed(super::continuation::Failure::Trap(reason.clone()))
        }
        super::fixture::Scenario::HostUncertain { reason } => {
            super::receipt::Response::Failed(super::continuation::Failure::Uncertain(reason.clone()))
        }
        _ => super::receipt::Response::Returned(molten_preserves_shell::content_ref_from_bytes(
            &super::fixtureeffects::Effects::response()?,
        )),
    };
    debug_assert_eq!(request.name, "molten-abi-hostcall");
    debug_assert!(!binding.authority.is_empty());
    Ok(vec![super::receipt::Hostcall {
        name: "assert".into(),
        request: binding.input.clone(),
        response,
        authority: binding.authority.clone(),
    }])
}

struct Stale {
    source: std::rc::Rc<super::fixtureauthority::Authority>,
    advanced: std::cell::Cell<bool>,
}
impl super::continuation::CurrentAdmission for Stale {
    fn current(&self) -> Result<super::continuation::Binding, String> {
        if !self.advanced.replace(true) {
            self.source.advance_generation();
        }
        super::continuation::CurrentAdmission::current(&*self.source)
    }
}

fn read(root: &cap_std::fs::Dir, relative: &std::path::Path, max_bytes: u64) -> Result<Vec<u8>, String> {
    if relative.as_os_str().is_empty()
        || relative.components().any(|part| !matches!(part, std::path::Component::Normal(_)))
    {
        return Err("fixture source must be a capability-relative normal path".into());
    }
    let file = root.open(relative).map_err(|e| e.to_string())?;
    let mut reader = std::io::Read::take(file, max_bytes.saturating_add(1));
    let mut bytes = Vec::new();
    std::io::Read::read_to_end(&mut reader, &mut bytes).map_err(|e| e.to_string())?;
    if bytes.len() as u64 > max_bytes {
        return Err("fixture source byte bound".into());
    }
    Ok(bytes)
}

fn publish(output: &cap_std::fs::Dir, value: &preserves::IOValue) -> Result<(), String> {
    let bytes = molten_preserves_shell::canonical_bytes(value).map_err(|e| e.to_string())?;
    if bytes.len() > 1_048_576 {
        return Err("fixture status byte bound".into());
    }
    let mut file = output
        .open_with("status.preserves", cap_std::fs::OpenOptions::new().write(true).create_new(true))
        .map_err(|e| e.to_string())?;
    std::io::Write::write_all(&mut file, &bytes).map_err(|e| e.to_string())?;
    file.sync_all().map_err(|e| e.to_string())
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Configuration {
    trust: super::evidence::Trust,
    profile: super::profile::Profile,
    name: String,
    scenario: super::fixture::Scenario,
    bundle: std::path::PathBuf,
    octet: std::path::PathBuf,
    module: std::path::PathBuf,
    probe: std::path::PathBuf,
    input: std::path::PathBuf,
    chaos_report: std::path::PathBuf,
}

impl Configuration {
    fn request<'a>(&'a self, root: &'a cap_std::fs::Dir, output: &'a cap_std::fs::Dir) -> Request<'a> {
        Request {
            trust: &self.trust,
            sources: super::evidence::Sources {
                root,
                bundle: &self.bundle,
                octet: &self.octet,
                module: &self.module,
                probe: &self.probe,
                input: &self.input,
                chaos_report: &self.chaos_report,
            },
            profile: self.profile.clone(),
            name: &self.name,
            scenario: self.scenario.clone(),
            output,
        }
    }
}

fn configuration(root: &cap_std::fs::Dir, relative: &std::path::Path) -> Result<Configuration, String> {
    serde_json::from_slice(&read(root, relative, 65536)?).map_err(|e| e.to_string())
}

/// The selected configuration is deployment authority input, not a submitted receipt.
pub fn run_configuration(
    root: &cap_std::fs::Dir,
    configuration_path: &std::path::Path,
    output: &cap_std::fs::Dir,
) -> Result<preserves::IOValue, String> {
    run(configuration(root, configuration_path)?.request(root, output))
}

// r[impl molten.spacewasm_core.validation]
/// Independently verifies and admits both real executions; never compares supplied receipts.
pub fn replay_configuration(
    root: &cap_std::fs::Dir,
    left_config: &std::path::Path,
    right_config: &std::path::Path,
    output: &cap_std::fs::Dir,
) -> Result<preserves::IOValue, String> {
    let left_config = configuration(root, left_config)?;
    let right_config = configuration(root, right_config)?;
    let left = left_config.request(root, output);
    let right = right_config.request(root, output);
    let mut left_ready = preparation::prepare(&left)?;
    let mut right_ready = preparation::prepare(&right)?;
    let recording = std::rc::Rc::new(super::replay::Recording::new(authorized(&left, &left_ready), 64));
    let segmented = super::fixture::run(execution(&left, &mut left_ready, Some(recording.clone()))?)?;
    let recorded = std::rc::Rc::new(super::replay::Replay::new(recording.entries()));
    let uninterrupted = super::fixture::run(execution(&right, &mut right_ready, Some(recorded.clone()))?)?;
    recorded.finish()?;
    let replay = super::fixture::compare_replay(segmented, uninterrupted)?;
    let value = super::status::replay_value(&replay, None);
    publish(output, &value)?;
    Ok(value)
}
