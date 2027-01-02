pub(crate) fn run(input: super::super::command::live::Apply) -> molten::failures::Result<()> {
    let loaded = Loaded::read(&input)?;
    let applied = execute(&input, &loaded)?;
    write_outputs(&input, &applied)?;
    let dispatch = if input.send {
        LiveDispatchOutcome::Sent
    } else if loaded.request_value.is_some() {
        LiveDispatchOutcome::DryRunWithRequest
    } else {
        LiveDispatchOutcome::NoRequest
    };
    print_next_step(&applied, dispatch);
    Ok(())
}

struct Loaded {
    bundle_value: preserves::IOValue,
    receipt_value: Option<preserves::IOValue>,
    request_value: Option<preserves::IOValue>,
}

impl Loaded {
    fn read(input: &super::super::command::live::Apply) -> molten::failures::Result<Self> {
        let bundle_value = crate::app::shared::io::read_preserves_file(&input.bundle)?;
        let receipt_value = input
            .gate_receipt
            .as_ref()
            .map(|path| crate::app::shared::io::read_preserves_file(path))
            .transpose()?;
        let request_value =
            input.request.as_ref().map(|path| crate::app::shared::io::read_preserves_file(path)).transpose()?;
        Ok(Self {
            bundle_value,
            receipt_value,
            request_value,
        })
    }
}

fn execute(
    input: &super::super::command::live::Apply,
    loaded: &Loaded,
) -> molten::failures::Result<molten::daemon_core::ControlLiveWorkflowBundleApply> {
    let default_profile_alpns = [molten::daemon_core::LIVE_CONTROL_INGRESS_TRANSPORT.to_string()];
    let profile_alpn_values = if input.topology_profile_alpns.is_empty() {
        default_profile_alpns.as_slice()
    } else {
        input.topology_profile_alpns.as_slice()
    };
    let profile_alpn_refs: Vec<&str> = profile_alpn_values.iter().map(String::as_str).collect();
    let topology_ticket_refs: Vec<String> = Vec::new();
    let topology_peer_admission_refs = input.peer_bootstrap_refs.clone();
    let topology_profile =
        topology_profile(input, &profile_alpn_refs, &topology_ticket_refs, &topology_peer_admission_refs)?;
    let transport_profile =
        input.transport_profile_ref.as_deref().map(|profile_ref| molten::daemon_core::LiveTransportProfile {
            profile_ref,
            max_attempts: input.max_attempts,
            join_timeout_ms: input.join_timeout_ms,
            publish_timeout_ms: input.transport_profile_publish_timeout_ms.unwrap_or(input.join_timeout_ms),
            relay_preference: &input.transport_profile_relay,
        });
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .map_err(molten::failures::Failure::from)?;
    debug_assert!(!profile_alpn_refs.is_empty());
    debug_assert!(loaded.bundle_value.is_record());
    runtime.block_on(molten::daemon_core::apply_control_live_workflow_bundle(
        &molten::daemon_core::ControlLiveWorkflowBundleApplyInput {
            state_root: &input.state_root,
            bundle_value: &loaded.bundle_value,
            receipt_value: loaded.receipt_value.as_ref(),
            is_gate_receipt_required: input.require_gate_receipt,
            request_value: loaded.request_value.as_ref(),
            should_send: input.send,
            from_peer: input.from_peer.as_deref(),
            sequence: input.sequence,
            expected_operation_ref: input.operation_id.as_deref(),
            expected_node: input.expected_node.as_deref(),
            expected_topic: input.expected_topic.as_deref(),
            expected_endpoint: input.expected_endpoint.as_deref(),
            expected_peer: input.expected_peer.as_deref(),
            expected_operations: &input.operations,
            expected_target_scope: input.target_scope.as_deref(),
            expected_resource_scope: input.resource_scope.as_deref(),
            as_of_sequence: input.as_of_sequence,
            as_of_epoch: input.as_of_epoch,
            peer_bootstrap_refs: &input.peer_bootstrap_refs,
            authority_refs: &input.authority_refs,
            policy_refs: &input.policy_refs,
            resource_refs: &input.resource_refs,
            evidence_refs: &input.evidence_refs,
            topology_profile: topology_profile.as_ref(),
            transport_profile: transport_profile.as_ref(),
            max_attempts: input.max_attempts,
            join_timeout_ms: input.join_timeout_ms,
            live_bind_addr: input.live_bind,
        },
    ))
}

/// The live topology profile named by `--topology-profile-ref`, which requires the expected node,
/// peer, and topic.
fn topology_profile<'a>(
    input: &'a super::super::command::live::Apply,
    allowed_alpns: &'a [&'a str],
    ticket_refs: &'a [String],
    peer_admission_refs: &'a [String],
) -> molten::failures::Result<Option<molten::daemon_core::LiveTopologyProfile<'a>>> {
    input
        .topology_profile_ref
        .as_deref()
        .map(|profile_ref| {
            Ok::<_, molten::failures::Failure>(molten::daemon_core::LiveTopologyProfile {
                profile_ref,
                expected_node: input.expected_node.as_deref().ok_or_else(|| {
                    molten::failures::Failure::invalid_harness("--topology-profile-ref requires --expected-node")
                })?,
                expected_peer: input.from_peer.as_deref().or(input.expected_peer.as_deref()).ok_or_else(|| {
                    molten::failures::Failure::invalid_harness(
                        "--topology-profile-ref requires --from-peer or --expected-peer",
                    )
                })?,
                expected_topic: input.expected_topic.as_deref().ok_or_else(|| {
                    molten::failures::Failure::invalid_harness("--topology-profile-ref requires --expected-topic")
                })?,
                expected_endpoint: input.expected_endpoint.as_deref(),
                allowed_alpns,
                ticket_refs,
                peer_admission_refs,
                role: input.topology_profile_role.as_deref(),
            })
        })
        .transpose()
}

fn write_outputs(
    input: &super::super::command::live::Apply,
    applied: &molten::daemon_core::ControlLiveWorkflowBundleApply,
) -> molten::failures::Result<()> {
    if let (Some(path), Some(value)) = (input.send_receipt_out.as_ref(), applied.send_receipt_value.as_ref()) {
        crate::app::shared::io::write_file(path, &molten::codec::to_text(value)?)?;
    }
    crate::app::shared::io::emit_named_receipt(
        input.receipt_out.as_ref(),
        "node control live workflow bundle apply receipt",
        &applied.receipt_value,
    )?;
    println!(
        "node live workflow bundle apply decision={} bundle={} gate={} import={} imported={} send={} diagnostics={}",
        applied.decision,
        applied.bundle_ref,
        applied.gate_receipt_ref.as_deref().unwrap_or("none"),
        applied.import_receipt_ref.as_deref().unwrap_or("none"),
        applied.imported_refs.len(),
        applied.send_receipt_ref.as_deref().unwrap_or("none"),
        applied.diagnostics.len()
    );
    debug_assert!(!applied.bundle_ref.is_empty());
    debug_assert!(!applied.decision.is_empty());
    Ok(())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
enum LiveDispatchOutcome {
    Sent,
    DryRunWithRequest,
    NoRequest,
}

fn print_next_step(applied: &molten::daemon_core::ControlLiveWorkflowBundleApply, dispatch: LiveDispatchOutcome) {
    debug_assert!(!applied.decision.is_empty());
    debug_assert!(!applied.bundle_ref.is_empty());
    if applied.decision == "pass" {
        match dispatch {
            LiveDispatchOutcome::Sent => {
                println!("next-step=inspect-live-send-receipt command=\"molten node show <send-receipt>\"");
            }
            LiveDispatchOutcome::DryRunWithRequest => {
                println!(
                    "next-step=send-live-workflow-bundle command=\"molten node live-workflow-bundle-apply ... --send\""
                );
            }
            LiveDispatchOutcome::NoRequest => {
                println!(
                    "next-step=dry-run-or-send-request command=\"molten node live-workflow-bundle-apply ... --request <request> [--send]\""
                );
            }
        }
        return;
    }
    let has_gate_problem = applied.diagnostics.iter().any(|diagnostic| {
        diagnostic.contains("gate receipt")
            || diagnostic.contains("requires a current gate receipt")
            || diagnostic.contains("recomputed verify")
    });
    if has_gate_problem {
        println!("next-step=rerun-gate command=\"molten node live-workflow-bundle-gate ... --receipt-out ...\"");
        return;
    }
    let has_address_problem = applied
        .diagnostics
        .iter()
        .any(|diagnostic| diagnostic.contains("no endpoint addresses") || diagnostic.contains("unsupported address"));
    if has_address_problem {
        println!("next-step=refresh-bound-live-ticket command=\"molten node serve --live-iroh --live-ticket-out ...\"");
        return;
    }
    println!("next-step=inspect-apply-diagnostics command=\"molten node show <apply-receipt>\"");
}
