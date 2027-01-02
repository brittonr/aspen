//! Run dispatch preparation and completion.

struct PreparedRun {
    admission_ref: String,
    job_ref: String,
    execution_request_value: preserves::IOValue,
}

struct RunStart {
    diagnostics: Vec<String>,
    prepared: PreparedRun,
}

struct CompleteRunInput<'a> {
    state_root: &'a crate::node_state::DirectoryRoot,
    request: &'a crate::kernel::ControlRequest,
    startup_receipt_ref: &'a str,
    prepared: PreparedRun,
    provenance: crate::lineage_meta::Evaluation,
    diagnostics: Vec<String>,
}

type RunStartResult = std::result::Result<RunStart, Box<super::super::vocabulary::outcomes::ControlDispatch>>;

struct RunDenyInput<'a> {
    state_root: &'a crate::node_state::DirectoryRoot,
    request: &'a crate::kernel::ControlRequest,
    startup_receipt_ref: &'a str,
    diagnostics: Vec<String>,
}

fn deny_run_start(input: RunDenyInput<'_>) -> crate::failures::Result<RunStartResult> {
    let dispatch = super::super::route::gating::finalize_operation_dispatch(
        &super::super::route::gating::OperationFinalizeInput {
            state_root: input.state_root,
            request: input.request,
            startup_receipt_ref: input.startup_receipt_ref,
            subreceipt_refs: &[],
            diagnostics: &input.diagnostics,
        },
    )?;
    Ok(Err(Box::new(dispatch)))
}

fn prepare_run(
    state_root: &crate::node_state::DirectoryRoot,
    request: &crate::kernel::ControlRequest,
    startup_receipt_ref: &str,
) -> crate::failures::Result<RunStartResult> {
    let mut diagnostics = super::super::route::gating::side_effect_preflight_diagnostics(request);
    let Some(execution_request_ref) = request.payload_ref.as_deref() else {
        diagnostics.push("node control run requires execution request payload ref".to_string());
        return deny_run_start(RunDenyInput {
            state_root,
            request,
            startup_receipt_ref,
            diagnostics,
        });
    };
    let Some(admission_ref) = request.target_ref.as_deref() else {
        diagnostics.push("node control run requires admission receipt target ref".to_string());
        return deny_run_start(RunDenyInput {
            state_root,
            request,
            startup_receipt_ref,
            diagnostics,
        });
    };
    if !diagnostics.is_empty() {
        return deny_run_start(RunDenyInput {
            state_root,
            request,
            startup_receipt_ref,
            diagnostics,
        });
    }
    let execution_request_value =
        match super::super::store::storage::read_ledger_artifact(state_root, execution_request_ref) {
            Ok(value) => value,
            Err(error) => {
                diagnostics.push(format!("node control run execution request not found in node ledger: {error}"));
                return deny_run_start(RunDenyInput {
                    state_root,
                    request,
                    startup_receipt_ref,
                    diagnostics,
                });
            }
        };
    let execution_request = match crate::workload::parse_job_execution_request_value(&execution_request_value) {
        Ok(execution_request) => execution_request,
        Err(error) => {
            diagnostics.push(format!("node control run execution request malformed: {error}"));
            return deny_run_start(RunDenyInput {
                state_root,
                request,
                startup_receipt_ref,
                diagnostics,
            });
        }
    };
    debug_assert!(diagnostics.is_empty());
    debug_assert!(!execution_request.job_ref.is_empty());
    Ok(Ok(RunStart {
        diagnostics,
        prepared: PreparedRun {
            admission_ref: admission_ref.to_string(),
            job_ref: execution_request.job_ref,
            execution_request_value,
        },
    }))
}

fn complete_run(
    input: CompleteRunInput<'_>,
) -> crate::failures::Result<super::super::vocabulary::outcomes::ControlDispatch> {
    let mut diagnostics = input.diagnostics;
    let provenance_receipt_refs = [input.provenance.receipt_ref.clone()];
    let admission_receipt_value =
        match super::super::store::storage::read_ledger_artifact(input.state_root, &input.prepared.admission_ref) {
            Ok(value) => value,
            Err(error) => {
                diagnostics.push(format!("node control run admission receipt not found in node ledger: {error}"));
                return super::super::route::gating::finalize_operation_dispatch(
                    &super::super::route::gating::OperationFinalizeInput {
                        state_root: input.state_root,
                        request: input.request,
                        startup_receipt_ref: input.startup_receipt_ref,
                        subreceipt_refs: &provenance_receipt_refs,
                        diagnostics: &diagnostics,
                    },
                );
            }
        };
    let execution = crate::workload::execution_loopback_with_node_state(
        input.state_root,
        &admission_receipt_value,
        &input.prepared.execution_request_value,
    )?;
    super::super::store::storage::write_preserves(
        input.state_root,
        &super::super::store::paths::control_operation_subreceipt_path(
            &input.request.request_ref,
            crate::codec::FieldLabel("job-execution"),
        )?,
        &execution.receipt_value,
    )?;
    super::super::store::storage::import_artifact(input.state_root, &execution.receipt_value)?;
    let mut subreceipt_refs = Vec::with_capacity(3);
    subreceipt_refs.push(input.provenance.receipt_ref);
    subreceipt_refs.push(execution.receipt_ref.clone());
    if let Some(run) = execution.run.as_ref() {
        let run_ref = crate::codec::canonical_hash(&run.receipt_value)?;
        super::super::store::storage::write_preserves(
            input.state_root,
            &super::super::store::paths::control_operation_subreceipt_path(
                &input.request.request_ref,
                crate::codec::FieldLabel("job-run"),
            )?,
            &run.receipt_value,
        )?;
        super::super::store::storage::import_artifact(input.state_root, &run.receipt_value)?;
        subreceipt_refs.push(run_ref);
    }
    diagnostics.extend(execution.diagnostics.iter().cloned());
    if execution.decision != "pass" && diagnostics.is_empty() {
        diagnostics.push("node control run execution denied".to_string());
    }
    debug_assert!(subreceipt_refs.len() >= 2);
    debug_assert!(execution.decision == "pass" || !diagnostics.is_empty());
    super::super::route::gating::finalize_operation_dispatch(&super::super::route::gating::OperationFinalizeInput {
        state_root: input.state_root,
        request: input.request,
        startup_receipt_ref: input.startup_receipt_ref,
        subreceipt_refs: &subreceipt_refs,
        diagnostics: &diagnostics,
    })
}

pub(in super::super) fn dispatch_run_request(
    state_root: &crate::node_state::DirectoryRoot,
    request: &crate::kernel::ControlRequest,
) -> crate::failures::Result<super::super::vocabulary::outcomes::ControlDispatch> {
    let startup = super::super::store::leases::current_startup_receipt(state_root)?;
    let start = match prepare_run(state_root, request, &startup.receipt_ref)? {
        Ok(start) => start,
        Err(dispatch) => return Ok(*dispatch),
    };
    let mut diagnostics = start.diagnostics;
    let provenance = super::super::route::handlers::evaluate_control_provenance(
        &super::super::route::handlers::ControlProvenanceInput {
            state_root,
            request,
            artifact_ref: &start.prepared.job_ref,
            operation: "run",
            subreceipt_kind: "job-provenance",
        },
    )?;
    let provenance_receipt_refs = [provenance.receipt_ref.clone()];
    diagnostics.extend(provenance.diagnostics.iter().cloned());
    if provenance.decision != "pass" {
        return super::super::route::gating::finalize_operation_dispatch(
            &super::super::route::gating::OperationFinalizeInput {
                state_root,
                request,
                startup_receipt_ref: &startup.receipt_ref,
                subreceipt_refs: &provenance_receipt_refs,
                diagnostics: &diagnostics,
            },
        );
    }
    debug_assert_eq!(provenance.decision, "pass");
    debug_assert!(!start.prepared.job_ref.is_empty());
    complete_run(CompleteRunInput {
        state_root,
        request,
        startup_receipt_ref: &startup.receipt_ref,
        prepared: start.prepared,
        provenance,
        diagnostics,
    })
}
