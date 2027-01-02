pub(super) struct Ready {
    pub bytes: Vec<u8>,
    pub input: Vec<u8>,
    pub source: std::rc::Rc<super::super::fixtureauthority::Authority>,
    pub binding: super::super::continuation::Binding,
    pub verified: super::super::evidence::Verified,
    pub contexts: Vec<super::super::continuation::ResumeContext>,
}

pub(super) fn prepare(request: &super::Request<'_>) -> Result<Ready, String> {
    validate_scenario(request.name, &request.scenario)?;
    request.profile.validate()?;
    let verified = super::super::evidence::verify(request.trust, &request.sources)?;
    let bytes = super::read(request.sources.root, request.sources.module, 65536)?;
    let input = super::read(request.sources.root, request.sources.input, 64512)?;
    let input_value = molten_preserves_shell::parse_canonical_bytes(&input).map_err(|e| e.to_string())?;
    let binding = super::super::continuation::Binding {
        actor: "fixture".into(),
        generation: 1,
        artifact: molten_preserves_shell::content_ref_from_bytes(&bytes),
        profile: request.profile.content_ref()?,
        input: molten_preserves_shell::canonical_hash(&input_value).map_err(|e| e.to_string())?,
        authority: molten_preserves_shell::content_ref_from_bytes(b"unissued-fixture-authority"),
        resource: resource(&request.profile)?,
        effects: effects(request.name, &request.scenario)?,
    };
    let source = std::rc::Rc::new(super::super::fixtureauthority::Authority::new(binding)?);
    let binding = super::super::continuation::CurrentAdmission::current(&*source)?;
    let count = request
        .profile
        .limits
        .total_fuel
        .checked_div(request.profile.limits.segment_fuel)
        .and_then(|value| value.checked_add(72))
        .ok_or("fixture segment bound")?;
    if count > 1_100_000 {
        return Err("fixture harness context bound".into());
    }
    let resolver: std::rc::Rc<dyn super::super::continuation::CurrentAdmission> =
        if request.scenario == super::super::fixture::Scenario::StaleGeneration {
            std::rc::Rc::new(super::Stale {
                source: source.clone(),
                advanced: std::cell::Cell::new(false),
            })
        } else {
            source.clone()
        };
    let contexts: Vec<_> = (0..count)
        .map(|_| super::super::continuation::ResumeContext {
            current: resolver.clone(),
            logical_turn: 1,
        })
        .collect();
    debug_assert!(!contexts.is_empty());
    debug_assert!(count <= 1_100_000);
    Ok(Ready {
        bytes,
        input,
        source,
        binding,
        verified,
        contexts,
    })
}

fn validate_scenario(name: &str, scenario: &super::super::fixture::Scenario) -> Result<(), String> {
    if !super::super::fixture::NAMES.contains(&name) {
        return Err("unknown materialized fixture".into());
    }
    if matches!(
        scenario,
        super::super::fixture::Scenario::HostPause
            | super::super::fixture::Scenario::HostTrap { .. }
            | super::super::fixture::Scenario::HostUncertain { .. }
    ) && name != "molten-abi-hostcall"
    {
        return Err("host scenario requires declared-hostcall fixture".into());
    }
    Ok(())
}

fn resource(profile: &super::super::profile::Profile) -> Result<String, String> {
    let l = &profile.limits;
    let bounds = [
        l.allocation_bytes,
        l.ir_bytes,
        l.stack_bytes,
        u64::from(l.memory_pages),
        u64::from(l.table_elements),
        l.total_fuel,
        l.hostcall_bytes,
        l.input_bytes,
        l.output_bytes,
        u64::from(l.continuation_count),
        l.continuation_bytes,
        l.retention_turns,
    ];
    debug_assert_eq!(bounds.len(), 12);
    debug_assert!(l.memory_pages > 0);
    molten_preserves_shell::canonical_hash(&molten_preserves_shell::record("spacewasm-fixture-resource-v1", vec![
        molten_preserves_shell::sequence(bounds.into_iter().map(molten_preserves_shell::u64_value).collect()),
    ]))
    .map_err(|e| e.to_string())
}

fn effects(name: &str, scenario: &super::super::fixture::Scenario) -> Result<String, String> {
    let scenario = match scenario {
        super::super::fixture::Scenario::Standard => molten_preserves_shell::record("standard", Vec::new()),
        super::super::fixture::Scenario::StaleGeneration => {
            molten_preserves_shell::record("stale-generation", Vec::new())
        }
        super::super::fixture::Scenario::HostPause => molten_preserves_shell::record("host-pause", Vec::new()),
        super::super::fixture::Scenario::HostTrap { reason } => {
            molten_preserves_shell::record("host-trap", vec![molten_preserves_shell::string(reason)])
        }
        super::super::fixture::Scenario::HostUncertain { reason } => {
            molten_preserves_shell::record("host-uncertain", vec![molten_preserves_shell::string(reason)])
        }
        super::super::fixture::Scenario::Cancel { after_segments, reason } => {
            molten_preserves_shell::record("cancel", vec![
                molten_preserves_shell::u64_value(*after_segments as u64),
                molten_preserves_shell::string(reason),
            ])
        }
    };
    debug_assert!(!name.is_empty());
    debug_assert!(scenario.is_record());
    molten_preserves_shell::canonical_hash(&molten_preserves_shell::record("spacewasm-fixture-effect-plan-v1", vec![
        molten_preserves_shell::string(name),
        scenario,
    ]))
    .map_err(|e| e.to_string())
}

pub(super) fn expected_output(
    request: &super::Request<'_>,
    ready: &Ready,
) -> Result<super::super::fixture::ExpectedOutput, String> {
    if !matches!(
        request.scenario,
        super::super::fixture::Scenario::Standard | super::super::fixture::Scenario::HostPause
    ) {
        return Ok(super::super::fixture::ExpectedOutput::Absent);
    }
    debug_assert!(matches!(
        request.scenario,
        super::super::fixture::Scenario::Standard | super::super::fixture::Scenario::HostPause
    ));
    debug_assert!(!request.name.is_empty());
    match request.name {
        "molten-abi-roundtrip" | "molten-abi-hostcall" => {
            Ok(super::super::fixture::ExpectedOutput::Canonical(ready.input.clone()))
        }
        "molten-abi-invalid-output" => {
            // The same report has passed pinned external verification and exact module/input binding.
            let report: serde_json::Value =
                serde_json::from_slice(&super::read(request.sources.root, request.sources.chaos_report, 1_048_576)?)
                    .map_err(|e| e.to_string())?;
            if report.pointer("/reference/outcome").and_then(serde_json::Value::as_str) != Some("invalid-output") {
                return Err("invalid-output fixture lacks verified rejected bytes".into());
            }
            let hex = report
                .pointer("/reference/output_hex")
                .and_then(serde_json::Value::as_str)
                .ok_or("verified rejected bytes missing")?;
            Ok(super::super::fixture::ExpectedOutput::Rejected(rejected_bytes(hex)?))
        }
        _ => Ok(super::super::fixture::ExpectedOutput::Absent),
    }
}

fn rejected_bytes(hex: &str) -> Result<Vec<u8>, String> {
    if hex.len() > 131072 || !hex.len().is_multiple_of(2) {
        return Err("invalid bounded rejected output hex".into());
    }
    let bytes = hex
        .as_bytes()
        .chunks_exact(2)
        .map(|pair| {
            let high = (pair[0] as char).to_digit(16).ok_or("invalid rejected output hex")?;
            let low = (pair[1] as char).to_digit(16).ok_or("invalid rejected output hex")?;
            u8::try_from(high.saturating_mul(16).saturating_add(low))
                .map_err(|_| "invalid rejected output hex".to_string())
        })
        .collect::<Result<Vec<_>, String>>()?;
    if molten_preserves_shell::parse_canonical_bytes(&bytes).is_ok() {
        return Err("rejected output is canonical".into());
    }
    Ok(bytes)
}

#[cfg(test)]
mod tests {

    #[test]
    fn replay_resource_ignores_slicing_but_not_total_budget() {
        let left = super::super::super::profile::Profile::default();
        let mut right = left.clone();
        right.limits.segment_fuel = 1;
        assert_eq!(super::resource(&left).unwrap(), super::resource(&right).unwrap());
        right.limits.total_fuel += 1;
        assert_ne!(super::resource(&left).unwrap(), super::resource(&right).unwrap());
    }

    #[test]
    fn cancellation_and_uncertainty_reasons_bind_effect_plan() {
        let left = super::super::super::fixture::Scenario::Cancel {
            after_segments: 1,
            reason: "stop".into(),
        };
        let right = super::super::super::fixture::Scenario::Cancel {
            after_segments: 2,
            reason: "stop".into(),
        };
        assert_ne!(
            super::effects("molten-abi-out-of-fuel", &left).unwrap(),
            super::effects("molten-abi-out-of-fuel", &right).unwrap()
        );
        let left = super::super::super::fixture::Scenario::HostUncertain {
            reason: "committed".into(),
        };
        let right = super::super::super::fixture::Scenario::HostUncertain { reason: "other".into() };
        assert_ne!(
            super::effects("molten-abi-hostcall", &left).unwrap(),
            super::effects("molten-abi-hostcall", &right).unwrap()
        );
    }

    #[test]
    fn rejected_bytes_deny_malformed_hex_and_canonical_values() {
        assert!(super::rejected_bytes("0").is_err());
        assert!(super::rejected_bytes("zz").is_err());
        let canonical = molten_preserves_shell::canonical_bytes(&molten_preserves_shell::string("accepted")).unwrap();
        let hex: String = canonical.iter().map(|byte| format!("{byte:02x}")).collect();
        assert!(super::rejected_bytes(&hex).is_err());
    }
}
