    mod parity_capture {
        use super::*;

        fn r(label: &str) -> String {
            crate::preserves_rail::canonical_hash(&crate::preserves_rail::string(label)).expect("parity ref")
        }

        fn h(value: &IoValue) -> String {
            crate::preserves_rail::canonical_hash(value).expect("parity hash")
        }

        fn emit(name: &str, value: &str) {
            println!("PARITY {name} {value}");
        }

        fn emit_list(name: &str, values: &[String]) {
            println!("PARITY {name} [{}]", values.join(","));
        }

        fn strings(values: &[&str]) -> Vec<String> {
            values.iter().map(|value| (*value).to_string()).collect()
        }

        fn u64s(items: &[u64]) -> IoValue {
            crate::preserves_rail::sequence(items.iter().copied().map(crate::preserves_rail::u64_value).collect())
        }

        fn section(name: &str, body: impl FnOnce() -> Result<()>) {
            match std::panic::catch_unwind(std::panic::AssertUnwindSafe(body)) {
                Ok(Ok(())) => {}
                Ok(Err(error)) => println!("PARITY-FAIL {name} {error:?}"),
                Err(_) => println!("PARITY-FAIL {name} panicked"),
            }
        }

        fn op(name: &str) -> IoValue {
            crate::preserves_rail::record("op", vec![crate::preserves_rail::string(name)])
        }

        fn op_arg(name: &str, argument: &str) -> IoValue {
            crate::preserves_rail::record("op", vec![
                crate::preserves_rail::string(name),
                crate::preserves_rail::string(argument),
            ])
        }

        fn plain_node(id: &str, kind: &str, input_ports: &[String], config: IoValue) -> Result<IoValue> {
            job_node_value(NodeValueInput {
                id,
                kind,
                stage_artifact_ref: None,
                input_ports,
                output_ports: &["out".to_string()],
                config,
                effect_manifest_refs: &[],
                policy_refs: &[],
                evidence_refs: &[],
            })
        }

        fn stream(from_node: &str, to_node: &str) -> Result<IoValue> {
            job_edge_value(EdgeValueInput {
                from_node,
                from_port: "out",
                to_node,
                to_port: "in",
                schema_ref: None,
                partitioning: "single",
                materialization: "stream",
            })
        }

        struct Nodes {
            source: IoValue,
            map: IoValue,
            filter: IoValue,
            reduce: IoValue,
            materialize: IoValue,
        }

        fn nodes() -> Result<Nodes> {
            let input = vec!["in".to_string()];
            Ok(Nodes {
                source: plain_node(
                    "source",
                    "source",
                    &[],
                    crate::preserves_rail::record("source", vec![crate::preserves_rail::record("values", vec![
                        u64s(&[1, 2, 3]),
                    ])]),
                )?,
                map: plain_node("map", "map", &input, op_arg("wrap", "tagged"))?,
                filter: plain_node("filter", "filter", &input, op_arg("match-record", "wrapped"))?,
                reduce: plain_node("sum", "reduce", &input, op("sum-u64"))?,
                materialize: plain_node(
                    "out",
                    "materialize",
                    &input,
                    crate::preserves_rail::record("materialize", vec![crate::preserves_rail::string("inline")]),
                )?,
            })
        }

        /// v1 DAG: source -> map(wrap tagged) -> filter(match-record wrapped) -> out(materialize inline),
        /// with DAG-level schema/policy/evidence refs.
        fn dag_v1_value(nodes: &Nodes) -> Result<IoValue> {
            job_dag_value(DagValueInput {
                nodes: vec![nodes.source.clone(), nodes.map.clone(), nodes.filter.clone(), nodes.materialize.clone()],
                edges: vec![stream("source", "map")?, stream("map", "filter")?, stream("filter", "out")?],
                output_roots: &strings(&["out"]),
                schema_refs: &[r("parity-dag-schema")],
                effect_manifest_refs: &[],
                policy_refs: &[r("parity-dag-policy")],
                evidence_refs: &[r("parity-dag-evidence")],
            })
        }

        /// v1 DAG: source -> sum(reduce sum-u64) -> out(materialize inline), no refs.
        fn dag_sum_value(nodes: &Nodes) -> Result<IoValue> {
            job_dag_value(DagValueInput {
                nodes: vec![nodes.source.clone(), nodes.reduce.clone(), nodes.materialize.clone()],
                edges: vec![stream("source", "sum")?, stream("sum", "out")?],
                output_roots: &strings(&["out"]),
                schema_refs: &[],
                effect_manifest_refs: &[],
                policy_refs: &[],
                evidence_refs: &[],
            })
        }

        fn selected_edge(from: &str, port: &str, to: &str, input: &str) -> Result<IoValue> {
            let schema = if port == "done" { selected_control_schema()? } else { selected_sequence_schema()? };
            job_edge_value(EdgeValueInput {
                from_node: from,
                from_port: port,
                to_node: to,
                to_port: input,
                schema_ref: Some(&schema),
                partitioning: "single",
                materialization: "stream",
            })
        }

        /// v2 DAG: gate(source-u64 []) -done->after-> source(source-u64 [1 2 3]) -> ident(identity-u64) -> total(sum-u64).
        fn selected_value() -> Result<IoValue> {
            selected_dag_value(DagValueInput {
                nodes: vec![
                    selected_node_value("gate", "source-u64", u64s(&[]))?,
                    selected_node_value("source", "source-u64", u64s(&[1, 2, 3]))?,
                    selected_node_value("ident", "identity-u64", u64s(&[]))?,
                    selected_node_value("total", "sum-u64", u64s(&[]))?,
                ],
                edges: vec![
                    selected_edge("gate", "done", "source", "after")?,
                    selected_edge("source", "out", "ident", "in")?,
                    selected_edge("ident", "out", "total", "in")?,
                ],
                output_roots: &strings(&["total"]),
                schema_refs: &[],
                effect_manifest_refs: &[],
                policy_refs: &[],
                evidence_refs: &[],
            })
        }

        fn section_values() -> Result<()> {
            let nodes = nodes()?;
            emit("node.source", &h(&nodes.source));
            emit("node.map_wrap", &h(&nodes.map));
            emit("node.filter_match_record", &h(&nodes.filter));
            emit("node.reduce_sum_u64", &h(&nodes.reduce));
            emit("node.materialize_inline", &h(&nodes.materialize));
            let annotated = job_node_value(NodeValueInput {
                id: "annotated",
                kind: "map",
                stage_artifact_ref: Some(&builtin_stage_operation_ref("identity")?),
                input_ports: &strings(&["in"]),
                output_ports: &strings(&["out"]),
                config: op("identity"),
                effect_manifest_refs: &[r("parity-node-effect")],
                policy_refs: &[r("parity-node-policy")],
                evidence_refs: &[r("parity-node-evidence")],
            })?;
            emit("node.annotated_identity", &h(&annotated));
            emit("edge.stream", &h(&stream("source", "map")?));
            let typed = job_edge_value(EdgeValueInput {
                from_node: "map",
                from_port: "out",
                to_node: "filter",
                to_port: "in",
                schema_ref: Some(&r("parity-edge-schema")),
                partitioning: "partitioned",
                materialization: "typed-ref",
            })?;
            emit("edge.typed_ref_partitioned", &h(&typed));
            let content = job_edge_value(EdgeValueInput {
                from_node: "filter",
                from_port: "out",
                to_node: "out",
                to_port: "in",
                schema_ref: None,
                partitioning: "single",
                materialization: "content-ref",
            })?;
            emit("edge.content_ref_single", &h(&content));
            let v1 = dag_v1_value(&nodes)?;
            emit("dag.v1.value", &h(&v1));
            emit("dag.v1.job_ref", &parse_job_dag_value(&v1)?.job_ref);
            let sum = dag_sum_value(&nodes)?;
            emit("dag.sum.value", &h(&sum));
            emit("dag.sum.job_ref", &parse_job_dag_value(&sum)?.job_ref);
            Ok(())
        }

        fn section_selected() -> Result<()> {
            emit("selected.sequence_schema", &selected_sequence_schema()?);
            emit("selected.control_schema", &selected_control_schema()?);
            for operation in ["source-u64", "identity-u64", "concat-u64", "partition-even-u64", "drop-u64", "sum-u64"] {
                emit(&format!("selected.signature.{operation}"), &selected_stage_signature(operation)?);
            }
            emit("selected.node.source_123", &h(&selected_node_value("source", "source-u64", u64s(&[1, 2, 3]))?));
            emit("selected.node.ident", &h(&selected_node_value("ident", "identity-u64", u64s(&[]))?));
            emit("selected.node.total", &h(&selected_node_value("total", "sum-u64", u64s(&[]))?));
            emit("selected.edge.data", &h(&selected_edge("source", "out", "ident", "in")?));
            emit("selected.edge.control", &h(&selected_edge("gate", "done", "source", "after")?));
            let value = selected_value()?;
            emit("selected.dag.value", &h(&value));
            emit("selected.dag.job_ref", &parse_job_dag_value(&value)?.job_ref);
            Ok(())
        }

        fn section_requests_and_analysis() -> Result<()> {
            let nodes = nodes()?;
            let dag = parse_job_dag_value(&dag_v1_value(&nodes)?)?;
            let sum = parse_job_dag_value(&dag_sum_value(&nodes)?)?;
            let selected = parse_job_dag_value(&selected_value()?)?;
            let request_value = job_output_request_value(OutputRequestValueInput {
                dag_ref: &dag.job_ref,
                roots: &strings(&["out"]),
                materialization: "inline",
                policy_refs: &[r("parity-request-policy")],
                handler_profile_ref: Some(&r("parity-handler-profile")),
                seed_config_ref: Some(&r("parity-seed-config")),
            })?;
            emit("output_request.v1.explicit", &h(&request_value));
            emit("output_request.v1.default.request_ref", &default_output_request(&dag)?.request_ref);
            emit("output_request.sum.default.request_ref", &default_output_request(&sum)?.request_ref);
            emit("output_request.selected.default.request_ref", &default_output_request(&selected)?.request_ref);
            for (label, dag) in [("v1", &dag), ("sum", &sum), ("selected", &selected)] {
                let plan = plan_job_dag(dag, None)?;
                emit(&format!("plan.{label}.plan_ref"), &plan.plan_ref);
                emit(&format!("plan.{label}.receipt"), &h(&plan.receipt_value));
                emit_list(&format!("plan.{label}.stage_order"), &plan.stage_order);
                let profile = profile_job_dag(dag, None, None)?;
                emit(&format!("profile.{label}.profile_ref"), &profile.profile_ref);
                emit(&format!("profile.{label}.receipt"), &h(&profile.receipt_value));
                let fusion = fusion_preview_job_dag(dag, None)?;
                emit(&format!("fusion.{label}.fusion_ref"), &fusion.fusion_ref);
                emit(&format!("fusion.{label}.receipt"), &h(&fusion.receipt_value));
                emit_list(
                    &format!("fusion.{label}.chains"),
                    &fusion.chains.iter().map(|chain| chain.join(">")).collect::<Vec<_>>(),
                );
                let trellis = trellis_execution_plan(&dag.nodes, &dag.edges)?;
                emit_list(&format!("trellis.{label}.order_ids"), &trellis.order_ids);
                emit_list(
                    &format!("trellis.{label}.dependency_indices"),
                    &trellis
                        .dependency_indices
                        .iter()
                        .map(|(id, deps)| {
                            format!("{id}:{}", deps.iter().map(u64::to_string).collect::<Vec<_>>().join("/"))
                        })
                        .collect::<Vec<_>>(),
                );
            }
            let explicit_plan = plan_job_dag(&dag, Some(&request_value))?;
            emit("plan.v1.explicit_request.plan_ref", &explicit_plan.plan_ref);
            emit("plan.v1.explicit_request.receipt", &h(&explicit_plan.receipt_value));
            Ok(())
        }

        struct Flow {
            dag: JobDag,
            sync_value: IoValue,
            admission_request: JobAdmissionRequest,
            admission: JobAdmissionReceipt,
            execution_value: IoValue,
            execution: JobExecutionRequest,
            stage_order: Vec<String>,
        }

        fn flow() -> Result<Flow> {
            let dag = parse_job_dag_value(&dag_v1_value(&nodes()?)?)?;
            let sync_value = job_sync_request_value(SyncRequestValueInput {
                job_ref: &dag.job_ref,
                stage_ids: &strings(&["source", "map"]),
                target_peer: "peer:parity",
                policy_refs: &[r("parity-sync-policy")],
                capability_refs: &[r("parity-sync-capability")],
                evidence_refs: &[r("parity-sync-evidence")],
            })?;
            let admission_request_value = job_admission_request_value(AdmissionRequestValueInput {
                job_ref: &dag.job_ref,
                sync_ref: &r("parity-sync-receipt"),
                stage_ids: &[],
                target_peer: "peer:parity",
                policy_refs: &[r("parity-admission-policy")],
                capability_refs: &[r("parity-admission-capability")],
                evidence_refs: &[r("parity-sync-receipt"), r("parity-source-gate")],
                resource_refs: &[r("parity-resource-a"), r("parity-resource-b")],
            })?;
            let admission_request = parse_job_admission_request_value(&admission_request_value)?;
            let stage_order = strings(&["source", "map", "filter", "out"]);
            let admission_value = job_admission_receipt_value(JobAdmissionReceiptValueInput {
                operation: "admit-loopback",
                decision: "pass",
                request: &admission_request,
                plan_ref: &r("parity-admission-plan"),
                closure_refs: &[r("parity-closure-a"), r("parity-closure-b")],
                stage_order: &stage_order,
                authority_receipt_refs: &[r("parity-authority-receipt")],
                source_gate_validation_refs: &[r("parity-source-gate-validation")],
                resource_verdict: "pass",
                diagnostics: &[],
                checks: &[("loopback-admission", "pass"), ("no-execution", "pass")],
            })?;
            let admission = parse_job_admission_receipt_value(&admission_value)?;
            let execution_value = job_execution_request_value(ExecutionRequestValueInput {
                job_ref: &dag.job_ref,
                admission_ref: &admission.receipt_ref,
                stage_ids: &stage_order,
                target_peer: "peer:parity",
                storage_profile_ref: &r("parity-storage-profile"),
                cache_profile_ref: &r("parity-cache-profile"),
                chunk_profile_ref: &r("parity-chunk-profile"),
                policy_refs: &[r("parity-admission-policy")],
                capability_refs: &[r("parity-admission-capability")],
                resource_refs: &[r("parity-resource-a"), r("parity-resource-b")],
            })?;
            let execution = parse_job_execution_request_value(&execution_value)?;
            Ok(Flow {
                dag,
                sync_value,
                admission_request,
                admission,
                execution_value,
                execution,
                stage_order,
            })
        }

        fn submission_input<'a>(
            schemas: &'a [String],
            outputs: &'a [String],
            effects: &'a [String],
            policy: &'a [String],
            provenance: &'a [String],
            evidence: &'a [String],
            operation_id: &'a str,
            context_ref: &'a str,
        ) -> BlobRefJobSubmissionValueInput<'a> {
            BlobRefJobSubmissionValueInput {
                job_id: "parity-job",
                operation_id,
                executable: JobContentRef {
                    content_ref: r("parity-executable"),
                    size: 4,
                    format: "elf-executable".to_string(),
                    schema_ref: None,
                },
                inputs: vec![JobContentRef {
                    content_ref: r("parity-input"),
                    size: 5,
                    format: "bytes".to_string(),
                    schema_ref: Some(r("parity-input-schema")),
                }],
                output_mode: "chunk-manifest",
                input_schema_refs: schemas,
                output_schema_refs: outputs,
                effect_manifest_refs: effects,
                handler_profile: "local-echo-v1",
                context_ref,
                policy_refs: policy,
                provenance_refs: provenance,
                evidence_refs: evidence,
            }
        }

        fn submission() -> Result<(IoValue, BlobRefJobSubmission)> {
            let schemas = [r("parity-input-schema")];
            let outputs = [r("parity-output-schema")];
            let effects = [r("parity-effect")];
            let policy = [r("parity-policy")];
            let provenance = [r("parity-provenance")];
            let evidence = [r("parity-evidence")];
            let operation_id = r("parity-operation");
            let context_ref = r("parity-authority");
            let value = job_ref_submission_value(submission_input(
                &schemas,
                &outputs,
                &effects,
                &policy,
                &provenance,
                &evidence,
                &operation_id,
                &context_ref,
            ))?;
            let parsed = parse_job_ref_submission_value(&value)?;
            Ok((value, parsed))
        }

        fn section_request_values() -> Result<()> {
            let flow = flow()?;
            emit("sync_request.value", &h(&flow.sync_value));
            emit("sync_request.request_ref", &parse_job_sync_request_value(&flow.sync_value)?.request_ref);
            emit("admission_request.request_ref", &flow.admission_request.request_ref);
            emit("execution_request.request_ref", &flow.execution.request_ref);
            emit("execution_request.value", &h(&flow.execution_value));
            emit(
                "content_ref.executable",
                &h(&job_content_ref_value(&JobContentRef {
                    content_ref: r("parity-executable"),
                    size: 4,
                    format: "elf-executable".to_string(),
                    schema_ref: None,
                })?),
            );
            emit(
                "content_ref.input_with_schema",
                &h(&job_content_ref_value(&JobContentRef {
                    content_ref: r("parity-input"),
                    size: 5,
                    format: "bytes".to_string(),
                    schema_ref: Some(r("parity-input-schema")),
                })?),
            );
            let (value, parsed) = submission()?;
            emit("ref_submission.value", &h(&value));
            emit("ref_submission.submission_ref", &parsed.submission_ref);
            for operation in [
                "source",
                "materialize",
                "identity",
                "wrap",
                "tag-record",
                "project-field",
                "keep-all",
                "drop-all",
                "equals",
                "match-record",
                "count",
                "sum-u64",
                "sum-integers",
                "concat-lists",
            ] {
                emit(&format!("builtin_op.{operation}"), &builtin_stage_operation_ref(operation)?);
            }
            emit("job_tool_ref", &job_tool_ref()?);
            emit("job_tool_version", JOB_TOOL_VERSION);
            emit("local_ref.parity", &local_ref("parity-kind", "parity-label")?);
            Ok(())
        }

        fn job_receipts(flow: &Flow) -> Result<()> {
            let policy = [r("parity-receipt-policy")];
            let outputs = [r("parity-receipt-output")];
            let inputs = [r("parity-receipt-input")];
            let evidence = [r("parity-receipt-evidence")];
            let cache_ref = r("parity-receipt-cache");
            let run = job_receipt_value(JobReceiptInput {
                operation: "run",
                decision: "pass",
                job_ref: Some(&flow.dag.job_ref),
                request_ref: Some(&r("parity-receipt-request")),
                stage_id: None,
                input_refs: &[],
                output_refs: &outputs,
                cache_ref: None,
                effect_refs: &[],
                policy_refs: &policy,
                evidence_refs: &evidence,
                diagnostics: &[],
                checks: &[("stage-receipts-bound", "pass")],
            })?;
            emit("job_receipt.run", &h(&run));
            let stage = job_receipt_value(JobReceiptInput {
                operation: "stage",
                decision: "pass",
                job_ref: Some(&flow.dag.job_ref),
                request_ref: Some(&r("parity-receipt-request")),
                stage_id: Some("map"),
                input_refs: &inputs,
                output_refs: &outputs,
                cache_ref: Some(&cache_ref),
                effect_refs: &[r("parity-receipt-effect")],
                policy_refs: &policy,
                evidence_refs: &evidence,
                diagnostics: &[],
                checks: &[("eval-cache-miss", "pass"), ("stage-executed", "pass"), ("memo-key-bound", "pass")],
            })?;
            emit("job_receipt.stage", &h(&stage));
            let memo = job_receipt_value(JobReceiptInput {
                operation: "memo-hit",
                decision: "pass",
                job_ref: Some(&flow.dag.job_ref),
                request_ref: Some(&r("parity-receipt-request")),
                stage_id: Some("map"),
                input_refs: &inputs,
                output_refs: &outputs,
                cache_ref: Some(&cache_ref),
                effect_refs: &[],
                policy_refs: &policy,
                evidence_refs: std::slice::from_ref(&cache_ref),
                diagnostics: &[],
                checks: &[
                    ("eval-cache-hit", "pass"),
                    ("memo-key-bound", "pass"),
                    ("policy-current-revalidation", "pass"),
                ],
            })?;
            emit("job_receipt.memo_hit", &h(&memo));
            let deny = job_receipt_value(JobReceiptInput {
                operation: "deny",
                decision: "deny",
                job_ref: None,
                request_ref: None,
                stage_id: None,
                input_refs: &[],
                output_refs: &[],
                cache_ref: None,
                effect_refs: &[],
                policy_refs: &[],
                evidence_refs: &[],
                diagnostics: &strings(&["parity denied"]),
                checks: &[("parity-check", "fail")],
            })?;
            emit("job_receipt.deny", &h(&deny));
            let analysis = analysis_receipt_value(AnalysisReceiptValueInput {
                label: "job-plan-receipt-v1",
                schema: crate::preserves_rail::JOB_PLAN_RECEIPT_SCHEMA,
                operation: "plan",
                job_ref: &flow.dag.job_ref,
                request_ref: &r("parity-receipt-request"),
                artifact_ref: &r("parity-plan-artifact"),
                diagnostics: &strings(&["parity note"]),
                checks: &[("trellis-topo-order", "pass")],
            })?;
            emit("analysis_receipt.plan", &h(&analysis));
            Ok(())
        }

        fn admission_execution_receipts(flow: &Flow) -> Result<()> {
            emit("admission_receipt.receipt_ref", &flow.admission.receipt_ref);
            let stage_refs = [r("parity-stage-a"), r("parity-stage-b"), r("parity-stage-c"), r("parity-stage-d")];
            let pass = job_execution_receipt_value(ExecutionReceiptValueInput {
                decision: "pass",
                request: &flow.execution,
                admission: &flow.admission,
                stage_receipt_refs: &stage_refs,
                output_refs: &[r("parity-execution-output")],
                run_receipt_refs: &[r("parity-execution-run")],
                diagnostics: &[],
                checks: &[("admission-ref-binding", "pass"), ("admission-pass", "pass")],
            })?;
            emit("execution_receipt.pass", &h(&pass));
            let deny = job_execution_receipt_value(ExecutionReceiptValueInput {
                decision: "deny",
                request: &flow.execution,
                admission: &flow.admission,
                stage_receipt_refs: &[],
                output_refs: &[],
                run_receipt_refs: &[],
                diagnostics: &strings(&["parity execution denied"]),
                checks: &[("admission-ref-binding", "fail")],
            })?;
            emit("execution_receipt.deny", &h(&deny));
            emit(
                "execution_receipt.missing_admission",
                &h(&missing_admission_execution_receipt_value(&flow.execution_value, "parity missing admission")?),
            );
            let verdicts = vec![
                JobAdmissionStageVerdict {
                    stage_id: "source".to_string(),
                    decision: "pass".to_string(),
                    diagnostics: Vec::new(),
                },
                JobAdmissionStageVerdict {
                    stage_id: "map".to_string(),
                    decision: "deny".to_string(),
                    diagnostics: strings(&["parity stage denied"]),
                },
            ];
            emit("admission.verdict_values", &h(&crate::preserves_rail::sequence(verdict_values(&verdicts))));
            let readiness = Readiness {
                has_target_closure: true,
                has_valid_topology: true,
                has_executable_artifacts: false,
                closure_refs: vec![r("parity-closure-a"), r("parity-closure-b")],
                stage_order: flow.stage_order.clone(),
                stage_verdicts: verdicts,
            };
            let record = plan_record(RecordInput {
                request: &flow.admission_request,
                readiness: &readiness,
                authority_receipt_refs: &[r("parity-authority-receipt")],
                resource_verdict: "pass",
                decision: "deny",
                diagnostics: &strings(&["parity stage denied"]),
                checks: &[("target-closure-present", "pass"), ("executable-artifact-gate", "fail")],
            });
            emit("admission.plan_record", &h(&record));
            Ok(())
        }

        fn blob_and_sync_receipts(flow: &Flow) -> Result<()> {
            let (_, submission) = submission()?;
            let queued = blob_ref_job_status_value(&submission, "queued", &[], &[("submission-valid", "pass")])?;
            emit("blob_status.queued", &h(&queued));
            let complete = blob_ref_job_status_value(&submission, "complete", &[r("parity-output-manifest")], &[(
                "output-ready",
                "pass",
            )])?;
            emit("blob_status.complete", &h(&complete));
            let receipt = blob_ref_job_receipt_value(BlobRefReceiptValueInput {
                decision: "pass",
                submission: &submission,
                status_refs: &[h(&queued), h(&complete)],
                verify_refs: &[r("parity-verify")],
                fetch_refs: &[r("parity-fetch")],
                pin_refs: &[r("parity-pin")],
                cleanup_refs: &[r("parity-cleanup")],
                output_manifest_ref: Some(&r("parity-output-manifest")),
                output_put_ref: Some(&r("parity-output-put")),
                diagnostics: &[],
                checks: &[("content-verified", "pass")],
            })?;
            emit("blob_receipt.pass", &h(&receipt));
            let deny = blob_ref_job_receipt_value(BlobRefReceiptValueInput {
                decision: "deny",
                submission: &submission,
                status_refs: &[h(&queued)],
                verify_refs: &[],
                fetch_refs: &[],
                pin_refs: &[],
                cleanup_refs: &[],
                output_manifest_ref: None,
                output_put_ref: None,
                diagnostics: &strings(&["parity blob denied"]),
                checks: &[("content-verified", "fail")],
            })?;
            emit("blob_receipt.deny", &h(&deny));
            let sync_request = parse_job_sync_request_value(&flow.sync_value)?;
            let plan = JobSyncPlan {
                plan_ref: r("parity-sync-plan"),
                request: sync_request,
                root_refs: vec![r("parity-sync-root")],
                closure_refs: vec![r("parity-closure-a"), r("parity-closure-b")],
                missing_refs: vec![r("parity-closure-b")],
                value: crate::preserves_rail::string("parity-sync-plan-value"),
                receipt_value: crate::preserves_rail::string("parity-sync-plan-receipt"),
            };
            let pass = loopback_receipt(ReceiptInput {
                plan: &plan,
                decision: "pass",
                installed_refs: &[r("parity-closure-b")],
                already_present_refs: &[r("parity-closure-a")],
                provenance_receipt_refs: &[r("parity-provenance-receipt")],
                diagnostics: &[],
            })?;
            emit("sync_loopback_receipt.pass", &h(&pass));
            let deny = loopback_receipt(ReceiptInput {
                plan: &plan,
                decision: "deny",
                installed_refs: &[],
                already_present_refs: &[r("parity-closure-a")],
                provenance_receipt_refs: &[r("parity-provenance-receipt")],
                diagnostics: &strings(&["parity provenance denied"]),
            })?;
            emit("sync_loopback_receipt.deny", &h(&deny));
            Ok(())
        }

        fn worker_values(flow: &Flow) -> Result<()> {
            let stage_ids = strings(&["source", "map"]);
            let worker_value = job_worker_request_value(JobWorkerRequestValueInput {
                job_ref: &flow.dag.job_ref,
                target_peer: "peer:parity",
                stage_ids: &stage_ids,
                sync_ref: &r("parity-sync-receipt"),
                admission_ref: &flow.admission.receipt_ref,
                execution_request_ref: &flow.execution.request_ref,
                authority_refs: &[r("parity-worker-authority")],
                resource_refs: &[r("parity-resource-a")],
                peer_bootstrap_refs: &[r("parity-peer-bootstrap")],
                node_identity_refs: &[r("parity-node-identity")],
                evidence_refs: &[r("parity-sync-receipt"), flow.admission.receipt_ref.clone()],
            })?;
            let request = parse_job_worker_request_value(&worker_value)?;
            emit("worker_request.request_ref", &request.request_ref);
            let envelope = crate::remote_dataspace::incoming_envelope_fixture(crate::remote_dataspace::EnvelopeInput {
                from_peer: "peer:parity-source".to_owned(),
                from_actor: "parity-worker".to_owned(),
                to_peer: "peer:parity".to_owned(),
                topic: "molten.job.worker".to_owned(),
                operation: crate::remote_dataspace::Operation::Message,
                payload: worker_value.clone(),
                content_refs: Vec::new(),
                capability_refs: request.authority_refs.clone(),
                evidence_refs: request.evidence_refs.clone(),
            })?;
            emit("worker_delivery.envelope_ref", &envelope.envelope_ref);
            emit("worker_delivery.operation_ref", &envelope.operation_ref);
            let delivery = crate::remote_dataspace::Delivery {
                envelope,
                receipt_value: crate::preserves_rail::string("parity-delivery-receipt"),
            };
            let assignment = job_worker_assignment_value(&request, &delivery)?;
            emit("worker_assignment", &h(&assignment));
            let received = job_worker_status_value(WorkerStatusValueInput {
                request: &request,
                delivery: &delivery,
                state: "received",
                execution_receipt_ref: None,
                diagnostics: &[],
                checks: &[("delivery-received", "pass")],
            })?;
            emit("worker_status.received", &h(&received));
            let execution_receipt_ref = r("parity-execution-receipt");
            let completed = job_worker_status_value(WorkerStatusValueInput {
                request: &request,
                delivery: &delivery,
                state: "completed",
                execution_receipt_ref: Some(&execution_receipt_ref),
                diagnostics: &[],
                checks: &[("execution-pass", "pass")],
            })?;
            emit("worker_status.completed", &h(&completed));
            let stage_receipts = vec![
                ("source".to_string(), r("parity-worker-stage-source")),
                ("map".to_string(), r("parity-worker-stage-map")),
            ];
            let result_value = job_worker_result_value(WorkerResultValueInput {
                decision: "pass",
                request: &request,
                execution_receipt_ref: Some(&execution_receipt_ref),
                output_refs: &[r("parity-worker-output")],
                stage_receipt_refs: &stage_receipts,
                resource_receipt_refs: &[r("parity-worker-resource-receipt")],
                delivery_log_ref: Some(&r("parity-delivery-log")),
                diagnostics: &[],
                checks: &[("execution-pass", "pass")],
            })?;
            let result = parse_job_worker_result_value(&result_value)?;
            emit("worker_result.result_ref", &result.result_ref);
            let receipt_value = job_worker_receipt_value(WorkerReceiptValueInput {
                decision: "pass",
                request: Some(&request),
                assignment_ref: &h(&assignment),
                status_refs: &[h(&received), h(&completed)],
                result_ref: &result.result_ref,
                execution_receipt_ref: Some(&execution_receipt_ref),
                delivery_log_ref: Some(&r("parity-delivery-log")),
                diagnostics: &[],
                checks: &[("execution-pass", "pass")],
            })?;
            emit("worker_receipt.pass", &h(&receipt_value));
            let no_request = job_worker_receipt_value(WorkerReceiptValueInput {
                decision: "deny",
                request: None,
                assignment_ref: &h(&assignment),
                status_refs: &[h(&received)],
                result_ref: &result.result_ref,
                execution_receipt_ref: None,
                delivery_log_ref: None,
                diagnostics: &strings(&["parity worker denied"]),
                checks: &[("execution-pass", "fail")],
            })?;
            emit("worker_receipt.deny_no_request", &h(&no_request));
            let schedule_refs = [r("parity-sync-receipt"), result.result_ref.clone()];
            let schedule_value = job_worker_schedule_receipt_value(JobWorkerScheduleReceiptValueInput {
                operation: "worker-schedule-local",
                decision: "pass",
                job_ref: &flow.dag.job_ref,
                request_ref: &request.request_ref,
                queue_key: "queue:parity",
                lease_key: "lock:parity",
                worker_session: "worker-parity",
                coordination_report_ref: &r("parity-coordination-report"),
                enqueue_receipt_ref: Some(&r("parity-enqueue")),
                enqueue_duplicate_receipt_ref: Some(&r("parity-enqueue-duplicate")),
                dequeue_receipt_ref: Some(&r("parity-dequeue")),
                lease_receipt_ref: Some(&r("parity-lease")),
                release_receipt_ref: Some(&r("parity-release")),
                token_ref: Some(&r("parity-token")),
                worker_receipt_ref: Some(&h(&receipt_value)),
                result_ref: Some(&result.result_ref),
                diagnostics: &[],
                refs: &schedule_refs,
                checks: &[("worker-result-bound", "pass")],
            })?;
            let schedule = parse_job_worker_schedule_receipt_value(&schedule_value)?;
            emit("worker_schedule.receipt_ref", &schedule.receipt_ref);
            let no_diagnostics = Vec::<String>::new();
            let pass_input = JobWorkerScheduleReplayInput {
                schedule: &schedule,
                request: &request,
                result: Some(&result),
                expected_stage_order: &stage_ids,
                expected_output_refs: &result.output_refs,
                expected_diagnostics: &no_diagnostics,
            };
            let pass = validate_worker_schedule_replay(pass_input)?;
            emit(&format!("worker_replay.pass.{}", pass.decision), &pass.replay_ref);
            let reversed = strings(&["map", "source"]);
            let deny = validate_worker_schedule_replay(JobWorkerScheduleReplayInput {
                expected_stage_order: &reversed,
                ..pass_input
            })?;
            emit(&format!("worker_replay.reordered.{}", deny.decision), &deny.replay_ref);
            let missing = validate_worker_schedule_replay(JobWorkerScheduleReplayInput {
                result: None,
                ..pass_input
            })?;
            emit(&format!("worker_replay.no_result.{}", missing.decision), &missing.replay_ref);
            Ok(())
        }

        fn section_receipts() -> Result<()> {
            let flow = flow()?;
            job_receipts(&flow)?;
            admission_execution_receipts(&flow)?;
            blob_and_sync_receipts(&flow)?;
            worker_values(&flow)
        }

        fn section_remote() -> Result<()> {
            let fixture = remote_execution_fixture("parity");
            emit("remote.descriptor", &h(&fixture.descriptor_value));
            emit("remote.request", &h(&fixture.request_value));
            emit("remote.request.request_ref", &parse_remote_execution_request(&fixture.request_value)?.request_ref);
            emit("remote.plan.missing_dep.plan_ref", &fixture.plan.plan_ref);
            let present = plan_remote_execution_closure(RemoteExecutionClosurePlanInput {
                closure_descriptor: fixture.descriptor_value.clone(),
                receiver_present_refs: vec![fixture.root_ref.clone(), fixture.dependency_ref.clone()],
                sender_payload_refs: Vec::new(),
            })?;
            emit("remote.plan.all_present.plan_ref", &present.plan_ref);
            let extra = plan_remote_execution_closure(RemoteExecutionClosurePlanInput {
                closure_descriptor: fixture.descriptor_value.clone(),
                receiver_present_refs: Vec::new(),
                sender_payload_refs: vec![fixture.dependency_ref.clone(), fixture.extra_ref.clone()],
            })?;
            emit("remote.plan.sender_extra.plan_ref", &extra.plan_ref);
            let pass = admitted_remote_execution(&fixture);
            emit(&format!("remote.admission.pass.{}", pass.decision), &pass.receipt_ref);
            let deny = admit_remote_execution(RemoteExecutionAdmissionInput {
                request: fixture.request_value.clone(),
                closure_plan: fixture.plan.value.clone(),
                fetched_refs: Vec::new(),
                verified_artifact_refs: Vec::new(),
                admitted_capability_refs: vec![fixture.capability_ref.clone()],
                handler_profile_admission_ref: fixture.handler_admission_ref.clone(),
                local_policy_refs: vec![fixture.policy_ref.clone()],
                provenance_receipt_refs: vec![fixture.provenance_ref.clone()],
                source_gate_receipt_refs: vec![fixture.source_gate_ref.clone()],
                resource_receipt_refs: vec![fixture.resource_ref.clone()],
                evidence_refs: vec![fixture.provenance_ref.clone(), fixture.source_gate_ref.clone()],
            })?;
            emit(&format!("remote.admission.unfetched.{}", deny.decision), &deny.receipt_ref);
            Ok(())
        }

        fn emit_run(label: &str, run: &JobRun) {
            emit(&format!("run.{label}.request_ref"), &run.request_ref);
            emit_list(&format!("run.{label}.stage_receipt_refs"), &run.stage_receipt_refs);
            emit_list(&format!("run.{label}.output_refs"), &run.output_refs);
            emit(&format!("run.{label}.receipt"), &h(&run.receipt_value));
            emit(&format!("run.{label}.output"), &h(&run.output_value));
        }

        fn emit_key(label: &str, dag: &JobDag, node_index: usize, inputs: &[IoValue]) -> Result<()> {
            let request = default_output_request(dag)?;
            let key = stage_cache_key_input(dag, &request, &dag.nodes[node_index], inputs)?;
            emit(&format!("memo_key.{label}.input_ref"), &key.input_ref);
            emit(&format!("memo_key.{label}.dependency_closure_hash"), &key.dependency_closure_hash);
            emit(&format!("memo_key.{label}.tool_ref"), &key.tool_ref);
            let parsed = crate::eval_cache::parse_key(&crate::eval_cache::key_value(&key)?)?;
            emit(&format!("memo_key.{label}.key_ref"), &parsed.key_ref);
            Ok(())
        }

        fn section_execution() -> Result<()> {
            let nodes = nodes()?;
            let dag = parse_job_dag_value(&dag_v1_value(&nodes)?)?;
            let sum = parse_job_dag_value(&dag_sum_value(&nodes)?)?;
            let selected = parse_job_dag_value(&selected_value()?)?;
            let workspace = crate::test_support::ProcessWorkspace::new("parity").expect("workspace");
            let registry = workspace.join("registry");
            let storage = workspace.join("storage");
            let cache = workspace.join("cache");
            let chunks = workspace.join("chunks");
            let options = JobRunOptions {
                registry_root: &registry,
                storage_root: &storage,
                cache_root: &cache,
                chunk_root: &chunks,
                ledger_root: None,
                output_request: None,
            };
            emit_run("v1.first", &run_job_dag(&dag, &options)?);
            emit_run("v1.memo", &run_job_dag(&dag, &options)?);
            emit_run("sum.first", &run_job_dag(&sum, &options)?);
            emit_run("selected.first", &run_job_dag(&selected, &options)?);
            emit_run("selected.memo", &run_job_dag(&selected, &options)?);
            let source_out = [
                crate::preserves_rail::u64_value(1),
                crate::preserves_rail::u64_value(2),
                crate::preserves_rail::u64_value(3),
            ];
            emit_key("v1.source", &dag, 0, &[])?;
            emit_key("v1.map", &dag, 1, &source_out)?;
            emit_key("selected.source", &selected, 1, &[])?;
            emit_key("selected.ident", &selected, 2, &source_out)?;
            Ok(())
        }

        fn section_copy_loopbacks() -> Result<()> {
            let case = copy_case();
            emit("loopback.copy.job_ref", &case.installed_job.job_ref);
            emit("loopback.copy.artifact_ref", &case.installed_job.artifact_ref);
            let denied = sync_loopback(SyncLoopbackInput {
                source_registry: &case.source,
                target_registry: &case.target,
                request_value: &case.request,
                provenance_values: &[],
                build_verification_values: &[],
            })?;
            emit("loopback.copy.sync.plan_ref", &denied.plan.plan_ref);
            emit(&format!("loopback.copy.sync.no_provenance.{}", denied.decision), &denied.receipt_ref);
            let provenance = reviewed_provenance_values(&[
                case.base.artifact_ref.clone(),
                case.source_stage.artifact_ref.clone(),
                case.stage.artifact_ref.clone(),
                case.installed_job.artifact_ref.clone(),
            ]);
            let synced = sync_loopback(SyncLoopbackInput {
                source_registry: &case.source,
                target_registry: &case.target,
                request_value: &case.request,
                provenance_values: &provenance,
                build_verification_values: &[],
            })?;
            emit(&format!("loopback.copy.sync.install.{}", synced.decision), &synced.receipt_ref);
            let second = sync_loopback(SyncLoopbackInput {
                source_registry: &case.source,
                target_registry: &case.target,
                request_value: &case.request,
                provenance_values: &provenance,
                build_verification_values: &[],
            })?;
            emit(&format!("loopback.copy.sync.noop.{}", second.decision), &second.receipt_ref);
            let flow = passing_flow(&case, h(&synced.receipt_value));
            emit("loopback.copy.admission.plan_ref", &flow.admission.plan.plan_ref);
            emit(
                &format!("loopback.copy.admission.{}", flow.admission.plan.decision),
                &flow.admission.receipt_ref,
            );
            let (_, execution) = passing_execution(&case, &flow);
            emit(&format!("loopback.copy.execution.{}", execution.decision), &execution.receipt_ref);
            if let Some(run) = execution.run.as_ref() {
                emit_list("loopback.copy.execution.run.output_refs", &run.output_refs);
            }
            Ok(())
        }

        fn section_worker_loopbacks() -> Result<()> {
            let fixture = worker_fixture("parity-worker");
            emit("loopback.worker.job_ref", &fixture.installed_job.job_ref);
            emit("loopback.worker.sync_ref", &fixture.sync_ref);
            emit("loopback.worker.admission_ref", &fixture.admission_ref);
            emit("loopback.worker.execution_request_ref", &fixture.execution_request_ref);
            emit("loopback.worker.delivery.envelope_ref", &fixture.delivery.envelope.envelope_ref);
            let worker = execute_worker_delivery(JobWorkerExecuteInput {
                target_registry: &fixture.target,
                storage_root: &fixture.root.join("parity-storage"),
                cache_root: &fixture.root.join("parity-cache"),
                chunk_root: &fixture.root.join("parity-chunks"),
                delivery: &fixture.delivery,
                delivery_log: Some(&fixture.delivery_log),
                admission_receipt_value: &fixture.admission.receipt_value,
                execution_request_value: &fixture.execution_request,
                ledger_root: Some(&fixture.ledger),
            })?;
            emit(&format!("loopback.worker.result.{}", worker.result.decision), &worker.result.result_ref);
            emit("loopback.worker.receipt_ref", &worker.receipt_ref);
            let request = parse_job_worker_request_value(&fixture.worker_request)?;
            let schedule = local_schedule_receipt(&fixture, &request, &worker);
            emit("loopback.worker.schedule.receipt_ref", &schedule.receipt_ref);
            let no_diagnostics = Vec::<String>::new();
            let pass_input = JobWorkerScheduleReplayInput {
                schedule: &schedule,
                request: &request,
                result: Some(&worker.result),
                expected_stage_order: &fixture.admission.plan.stage_order,
                expected_output_refs: &worker.result.output_refs,
                expected_diagnostics: &no_diagnostics,
            };
            let pass = validate_worker_schedule_replay(pass_input)?;
            emit(&format!("loopback.worker.replay.{}", pass.decision), &pass.replay_ref);
            let mut reordered = fixture.admission.plan.stage_order.clone();
            reordered.reverse();
            let deny = validate_worker_schedule_replay(JobWorkerScheduleReplayInput {
                expected_stage_order: &reordered,
                ..pass_input
            })?;
            emit(&format!("loopback.worker.replay_reordered.{}", deny.decision), &deny.replay_ref);
            Ok(())
        }

        #[test]
        fn job_dag_parity_capture() {
            section("values", section_values);
            section("selected", section_selected);
            section("requests_and_analysis", section_requests_and_analysis);
            section("request_values", section_request_values);
            section("receipts", section_receipts);
            section("remote", section_remote);
            section("execution", section_execution);
            section("copy_loopbacks", section_copy_loopbacks);
            section("worker_loopbacks", section_worker_loopbacks);
        }
    }
