const MAX_DECLARATION_VALUES: usize = 65_536;

pub(super) fn validate_dynamic_declaration(
    decl: &super::DynamicEnvironmentDeclaration,
) -> Result<(), super::super::bundle::DynamicIssue> {
    let is_schema_match = decl.schema == super::super::classes::DYNAMIC_DECLARATION_SCHEMA
        && decl.algorithm_profile == super::super::classes::DYNAMIC_ALGORITHM_PROFILE;
    let is_profile_match = decl.profile_version == super::super::classes::DYNAMIC_PROFILE_VERSION
        && decl.implementation_id == super::super::classes::DYNAMIC_IMPLEMENTATION_ID;
    if !is_schema_match || !is_profile_match || decl.environment.is_empty() {
        return Err(super::super::bundle::DynamicIssue::Declaration);
    }
    validate_membership(decl)?;
    validate_keys_and_addresses(decl)?;
    validate_classes_and_kinds(decl)?;
    validate_rail_invariants(decl)?;
    Ok(())
}

fn validate_membership(decl: &super::DynamicEnvironmentDeclaration) -> Result<(), super::super::bundle::DynamicIssue> {
    let m = &decl.membership;
    let initial_count = decl.hosts.iter().filter(|host| host.initial_role == "voter").count();
    let is_seq_valid = m.reconfiguration_sequence.len() >= 3
        && m.reconfiguration_sequence.first() == Some(&m.initial_voters)
        && m.reconfiguration_sequence.contains(&m.max_voters)
        && m.reconfiguration_sequence.iter().all(|&count| count >= m.min_voters && count <= m.max_voters)
        && m.reconfiguration_sequence.windows(2).all(|pair| pair[0].abs_diff(pair[1]) == 1);
    let has_valid_bounds =
        m.mode == "dynamic-single-server-v1" && m.min_voters >= 3 && m.initial_voters >= m.min_voters;
    let has_valid_counts =
        m.max_voters > m.initial_voters && decl.hosts.len() == m.max_voters && initial_count == m.initial_voters;
    if !has_valid_bounds || !has_valid_counts || !is_seq_valid {
        return Err(super::super::bundle::DynamicIssue::Declaration);
    }
    Ok(())
}

fn validate_keys_and_addresses(
    decl: &super::DynamicEnvironmentDeclaration,
) -> Result<(), super::super::bundle::DynamicIssue> {
    let is_key = |key: &str| key.parse::<iroh::PublicKey>().is_ok_and(|parsed| parsed.to_string() == key);
    let client = decl.topology.controller_client_public_key.as_str();
    if !is_key(client) {
        return Err(super::super::bundle::DynamicIssue::Declaration);
    }
    let mut members = std::collections::BTreeSet::new();
    let mut node_ids = std::collections::BTreeSet::new();
    let mut domains = std::collections::BTreeSet::new();
    let mut addrs = std::collections::BTreeSet::new();
    let mut probes = std::collections::BTreeSet::new();
    for host in &decl.hosts {
        let is_bad_addr = host.address.is_loopback() || host.address.is_unspecified();
        let is_bad_phys = host.physical_address.is_loopback() || host.physical_address.is_unspecified();
        if is_bad_addr || is_bad_phys {
            return Err(super::super::bundle::DynamicIssue::LoopbackPathDenied);
        }
        if !is_key(&host.probe_public_key) || host.probe_public_key == client {
            return Err(super::super::bundle::DynamicIssue::Declaration);
        }
        let is_unique = members.insert(host.member.as_str())
            && node_ids.insert(host.node_id.as_str())
            && domains.insert(host.fault_domain.as_str())
            && addrs.insert(host.address)
            && probes.insert(host.probe_public_key.as_str());
        if !is_unique {
            return Err(super::super::bundle::DynamicIssue::Declaration);
        }
    }
    debug_assert_eq!(members.len(), decl.hosts.len());
    debug_assert_eq!(node_ids.len(), decl.hosts.len());
    Ok(())
}

fn validate_classes_and_kinds(
    decl: &super::DynamicEnvironmentDeclaration,
) -> Result<(), super::super::bundle::DynamicIssue> {
    let has_matching_classes = decl.evidence_classes.len() == super::super::classes::DYNAMIC_EVIDENCE_CLASSES.len()
        && decl
            .evidence_classes
            .iter()
            .zip(super::super::classes::DYNAMIC_EVIDENCE_CLASSES)
            .all(|(a, b)| a == b);
    let has_matching_kinds = decl.admissible_run_kinds.len()
        == super::super::classes::ADMISSIBLE_DYNAMIC_RUN_KINDS.len()
        && decl
            .admissible_run_kinds
            .iter()
            .zip(super::super::classes::ADMISSIBLE_DYNAMIC_RUN_KINDS)
            .all(|(a, b)| a == b);
    let is_rejecting_simulated = super::super::classes::REQUIRED_REJECTED_SIMULATED_BACKENDS
        .iter()
        .all(|backend| decl.placement_readback.reject_simulated_network_backends.iter().any(|b| b == backend));
    let has_valid_policy = decl.placement_readback.reject_loopback_paths
        && is_rejecting_simulated
        && decl.capability_scope.unexecuted_row_status == "not-recorded";
    if !has_matching_classes || !has_matching_kinds || !has_valid_policy {
        return Err(super::super::bundle::DynamicIssue::Declaration);
    }
    debug_assert!(has_matching_classes);
    debug_assert!(has_matching_kinds);
    Ok(())
}

fn validate_rail_invariants(
    decl: &super::DynamicEnvironmentDeclaration,
) -> Result<(), super::super::bundle::DynamicIssue> {
    let pr = &decl.placement_readback;
    let scope = &decl.capability_scope;
    let allowed: std::collections::BTreeSet<&str> = scope.allowed_families.iter().map(String::as_str).collect();
    let forbidden: std::collections::BTreeSet<&str> = scope.forbidden_families.iter().map(String::as_str).collect();
    if allowed.is_empty() || !allowed.is_disjoint(&forbidden) {
        return Err(super::super::bundle::DynamicIssue::Declaration);
    }
    match decl.execution_rail {
        super::ExecutionRail::MultiHostLan => {
            let phys_hosts: std::collections::BTreeSet<&str> =
                decl.hosts.iter().map(|h| h.physical_host.as_str()).collect();
            let phys_addrs: std::collections::BTreeSet<std::net::Ipv4Addr> =
                decl.hosts.iter().map(|h| h.physical_address).collect();
            let is_allowed_valid =
                allowed.iter().all(|family| super::super::classes::CROSS_HOST_FAMILIES.contains(family));
            let is_forbidden_valid =
                super::super::classes::NIXOS_VM_FAMILIES.iter().all(|family| forbidden.contains(family));
            let has_distinct_hosts = phys_hosts.len() == decl.hosts.len() && phys_addrs.len() == decl.hosts.len();
            let has_host_layer_pr =
                pr.required && pr.distinct_physical_hosts_required && pr.independent_of_guest_endpoint_signature;
            let has_strict_pr_mode = pr.mode == super::super::classes::PLACEMENT_MODE_HOST_LAYER
                && pr.reject_guest_signature_only
                && pr.reject_same_physical_host_endpoints;
            let has_valid_pr = has_host_layer_pr && has_strict_pr_mode;
            let has_cross_host_scope = scope.cross_host_admissible && is_allowed_valid && is_forbidden_valid;
            if !has_distinct_hosts || !has_valid_pr || !has_cross_host_scope {
                return Err(super::super::bundle::DynamicIssue::Declaration);
            }
        }
        super::ExecutionRail::HermeticNixosVm => {
            let is_allowed_valid =
                allowed.iter().all(|family| super::super::classes::NIXOS_VM_FAMILIES.contains(family));
            let is_forbidden_valid =
                super::super::classes::CROSS_HOST_FAMILIES.iter().all(|family| forbidden.contains(family));
            let has_host_pr =
                pr.required || pr.distinct_physical_hosts_required || pr.independent_of_guest_endpoint_signature;
            let has_vm_scope =
                pr.mode == super::super::classes::PLACEMENT_MODE_NIXOS_VM_LOCAL && !scope.cross_host_admissible;
            let has_valid_families = is_allowed_valid && is_forbidden_valid;
            if has_host_pr || !has_vm_scope || !has_valid_families {
                return Err(super::super::bundle::DynamicIssue::Declaration);
            }
        }
    }
    debug_assert!(!allowed.is_empty());
    debug_assert!(allowed.is_disjoint(&forbidden));
    Ok(())
}

#[octet::sealed_enum]
enum Step<'a> {
    Visit(&'a serde_json::Value),
    Array(usize),
    Object(Vec<String>),
}

pub(super) fn canonical_json(
    value: &serde_json::Value,
) -> Result<serde_json::Value, super::super::bundle::DynamicIssue> {
    let mut steps = vec![Step::Visit(value)];
    let mut built: Vec<serde_json::Value> = Vec::new();
    while let Some(step) = steps.pop() {
        let rebuilt = match step {
            Step::Visit(serde_json::Value::Number(number)) if number.is_f64() => {
                return Err(super::super::bundle::DynamicIssue::Declaration);
            }
            Step::Visit(serde_json::Value::Array(items)) => {
                steps.push(Step::Array(items.len()));
                steps.extend(items.iter().rev().map(Step::Visit));
                continue;
            }
            Step::Visit(serde_json::Value::Object(fields)) => {
                let sorted: std::collections::BTreeMap<_, _> = fields.iter().collect();
                steps.push(Step::Object(sorted.keys().map(|key| (*key).clone()).collect()));
                steps.extend(sorted.values().rev().map(|field| Step::Visit(field)));
                continue;
            }
            Step::Visit(scalar) => scalar.clone(),
            Step::Array(len) => serde_json::Value::Array(built.split_off(built.len().saturating_sub(len))),
            Step::Object(keys) => {
                let values = built.split_off(built.len().saturating_sub(keys.len()));
                serde_json::Value::Object(keys.into_iter().zip(values).collect())
            }
        };
        if built.len() >= MAX_DECLARATION_VALUES {
            return Err(super::super::bundle::DynamicIssue::Declaration);
        }
        built.push(rebuilt);
    }
    debug_assert!(steps.is_empty());
    debug_assert!(built.len() <= MAX_DECLARATION_VALUES);
    built.pop().ok_or(super::super::bundle::DynamicIssue::Declaration)
}
