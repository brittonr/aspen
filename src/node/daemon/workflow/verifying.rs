//! Live workflow bundle verify and gate with their input checks.

pub fn verify_control_live_workflow_bundle(
    input: &super::super::vocabulary::bundling::ControlLiveWorkflowBundleVerifyInput<'_>,
) -> crate::failures::Result<super::super::vocabulary::artifacts::ControlLiveWorkflowBundleVerify> {
    validate_live_workflow_bundle_verify_input(input)?;
    let bundle_ref = crate::codec::canonical_hash(input.bundle_value)?;
    let expected = live_workflow_bundle_expected_input_from_verify(input);
    let parsed = super::super::records::manifests::parse_control_live_workflow_bundle(input.bundle_value);
    let (ticket_ref, peer_admission_ref, authority_grant_ref, receipt_refs, diagnostics) = match parsed {
        Ok(bundle) => {
            let ticket = super::super::access::issuance::parse_control_live_ticket(&bundle.ticket_value)?;
            let admission =
                super::super::access::peering::parse_control_live_peer_admission(&bundle.peer_admission_value)?;
            let authority =
                super::super::access::issuance::parse_control_authority_grant(&bundle.authority_grant_value)?;
            let receipt_value_refs = bundle.receipt_values.iter().collect::<Vec<_>>();
            let mut diagnostics = live_workflow_bundle_expected_diagnostics(&expected, &ticket, &admission, &authority);
            diagnostics
                .extend(super::super::flows::exporting::live_workflow_bundle_receipt_diagnostics(&receipt_value_refs));
            (
                Some(bundle.ticket_ref),
                Some(bundle.peer_admission_ref),
                Some(bundle.authority_grant_ref),
                bundle.receipt_refs,
                diagnostics,
            )
        }
        Err(error) => (None, None, None, Vec::new(), vec![format!(
            "node control live workflow bundle parse failed: {error}"
        )]),
    };
    let decision = if diagnostics.is_empty() { "pass" } else { "deny" };
    let receipt_value = super::super::encoding::exports::live_workflow_bundle_verify_receipt_value(
        &super::super::encoding::exports::LiveWorkflowBundleVerifyReceiptValueInput {
            decision,
            bundle_ref: &bundle_ref,
            ticket_ref: ticket_ref.as_deref(),
            peer_admission_ref: peer_admission_ref.as_deref(),
            authority_grant_ref: authority_grant_ref.as_deref(),
            receipt_refs: &receipt_refs,
            expected: &expected,
            diagnostics: &diagnostics,
        },
    )?;
    let receipt_ref = crate::codec::canonical_hash(&receipt_value)?;
    debug_assert!(!receipt_ref.is_empty());
    debug_assert_eq!(decision == "pass", diagnostics.is_empty());
    Ok(super::super::vocabulary::artifacts::ControlLiveWorkflowBundleVerify {
        bundle_ref,
        ticket_ref,
        peer_admission_ref,
        authority_grant_ref,
        receipt_refs,
        diagnostics,
        receipt_ref,
        receipt_value,
        decision: decision.to_string(),
    })
}

pub fn gate_control_live_workflow_bundle(
    input: &super::super::vocabulary::bundling::ControlLiveWorkflowBundleGateInput<'_>,
) -> crate::failures::Result<super::super::vocabulary::artifacts::ControlLiveWorkflowBundleGate> {
    let verify_input = live_workflow_bundle_verify_input_from_gate(input);
    let verified = verify_control_live_workflow_bundle(&verify_input)?;
    let expected = live_workflow_bundle_expected_input_from_verify(&verify_input);
    let mut diagnostics = verified.diagnostics.clone();
    let verify_receipt_ref = match input.verify_receipt_value {
        Some(value) => match super::super::records::manifests::parse_control_live_workflow_bundle_verify_receipt(value)
        {
            Ok(receipt) => {
                if receipt.receipt_ref != verified.receipt_ref {
                    diagnostics.push(format!(
                        "node control live workflow bundle gate verify receipt {} does not match recomputed {}",
                        receipt.receipt_ref, verified.receipt_ref
                    ));
                }
                Some(receipt.receipt_ref)
            }
            Err(error) => {
                let receipt_ref = crate::codec::canonical_hash(value)?;
                diagnostics
                    .push(format!("node control live workflow bundle gate verify receipt parse failed: {error}"));
                Some(receipt_ref)
            }
        },
        None => {
            if input.require_verify_receipt {
                diagnostics
                    .push("node control live workflow bundle gate requires a current verify receipt".to_string());
            }
            None
        }
    };
    let decision = if diagnostics.is_empty() { "pass" } else { "deny" };
    let receipt_value = super::super::encoding::gates::live_workflow_bundle_gate_receipt_value(
        &super::super::encoding::gates::LiveWorkflowBundleGateReceiptValueInput {
            decision,
            bundle_ref: &verified.bundle_ref,
            verify_receipt_ref: verify_receipt_ref.as_deref(),
            recomputed_verify_receipt_ref: &verified.receipt_ref,
            ticket_ref: verified.ticket_ref.as_deref(),
            peer_admission_ref: verified.peer_admission_ref.as_deref(),
            authority_grant_ref: verified.authority_grant_ref.as_deref(),
            receipt_refs: &verified.receipt_refs,
            expected: &expected,
            diagnostics: &diagnostics,
        },
    )?;
    let receipt_ref = crate::codec::canonical_hash(&receipt_value)?;
    debug_assert!(!receipt_ref.is_empty());
    debug_assert_eq!(decision == "pass", diagnostics.is_empty());
    Ok(super::super::vocabulary::artifacts::ControlLiveWorkflowBundleGate {
        bundle_ref: verified.bundle_ref,
        verify_receipt_ref,
        recomputed_verify_receipt_ref: verified.receipt_ref,
        ticket_ref: verified.ticket_ref,
        peer_admission_ref: verified.peer_admission_ref,
        authority_grant_ref: verified.authority_grant_ref,
        receipt_refs: verified.receipt_refs,
        diagnostics,
        receipt_ref,
        receipt_value,
        decision: decision.to_string(),
    })
}

pub(in super::super) fn validate_live_workflow_bundle_verify_input(
    input: &super::super::vocabulary::bundling::ControlLiveWorkflowBundleVerifyInput<'_>,
) -> crate::failures::Result<()> {
    if let Some(node) = input.expected_node {
        super::super::store::storage::validate_node_id(node)?;
    }
    if let Some(topic) = input.expected_topic {
        super::super::store::storage::validate_node_id(topic)?;
    }
    if let Some(endpoint) = input.expected_endpoint {
        super::super::store::storage::validate_node_id(endpoint)?;
    }
    if let Some(peer) = input.expected_peer {
        super::super::store::storage::validate_node_id(peer)?;
    }
    for operation in input.expected_operations {
        super::super::store::storage::validate_node_id(operation)?;
    }
    if let Some(scope) = input.expected_target_scope {
        super::super::store::storage::validate_node_id(scope)?;
    }
    if let Some(scope) = input.expected_resource_scope {
        super::super::store::storage::validate_node_id(scope)?;
    }
    debug_assert!(input.expected_node.is_none_or(|n| !n.is_empty()));
    debug_assert!(input.expected_topic.is_none_or(|t| !t.is_empty()));
    Ok(())
}

pub(in super::super) fn live_workflow_bundle_expected_input_from_verify<'a>(
    input: &'a super::super::vocabulary::bundling::ControlLiveWorkflowBundleVerifyInput<'a>,
) -> super::super::wire::intake::LiveWorkflowBundleExpectedInput<'a> {
    super::super::wire::intake::LiveWorkflowBundleExpectedInput {
        expected_node: input.expected_node,
        expected_topic: input.expected_topic,
        expected_endpoint: input.expected_endpoint,
        expected_peer: input.expected_peer,
        expected_operations: input.expected_operations,
        expected_target_scope: input.expected_target_scope,
        expected_resource_scope: input.expected_resource_scope,
        as_of_sequence: input.as_of_sequence,
        as_of_epoch: input.as_of_epoch,
    }
}

fn live_workflow_bundle_verify_input_from_gate<'a>(
    input: &'a super::super::vocabulary::bundling::ControlLiveWorkflowBundleGateInput<'a>,
) -> super::super::vocabulary::bundling::ControlLiveWorkflowBundleVerifyInput<'a> {
    super::super::vocabulary::bundling::ControlLiveWorkflowBundleVerifyInput {
        bundle_value: input.bundle_value,
        expected_node: input.expected_node,
        expected_topic: input.expected_topic,
        expected_endpoint: input.expected_endpoint,
        expected_peer: input.expected_peer,
        expected_operations: input.expected_operations,
        expected_target_scope: input.expected_target_scope,
        expected_resource_scope: input.expected_resource_scope,
        as_of_sequence: input.as_of_sequence,
        as_of_epoch: input.as_of_epoch,
    }
}

pub(in super::super) fn live_workflow_bundle_expected_diagnostics(
    input: &super::super::wire::intake::LiveWorkflowBundleExpectedInput<'_>,
    ticket: &super::super::access::entitlements::ControlLiveTicket,
    admission: &super::super::access::entitlements::ControlLivePeerAdmission,
    authority: &super::super::access::entitlements::ControlAuthorityGrant,
) -> Vec<String> {
    let mut diagnostics =
        super::super::flows::exporting::live_workflow_bundle_binding_diagnostics(ticket, admission, authority);
    diagnostics.extend(super::super::access::scoping::live_ticket_expected_diagnostics(input, ticket, admission));
    diagnostics.extend(super::super::access::scoping::authority_grant_expected_diagnostics(input, authority));
    diagnostics
}
