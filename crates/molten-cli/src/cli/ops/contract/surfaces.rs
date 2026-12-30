//! Operational surface envelope schemas derived live from real Rust structs and Preserves
//! records for `rising-tide`, `mantle-coord`, `source-gate-trust`, `fabric-time`, and
//! `node-runtime-ops`.
// r[impl molten.contracts.locked_cli_and_json_export]

const SAMPLE_HEX: &str = "0000000000000000000000000000000000000000000000000000000000000000";
const SAMPLE_REF: &str = "blake3:0000000000000000000000000000000000000000000000000000000000000000";

pub(super) fn build_surface_contracts()
-> molten::failures::Result<std::collections::BTreeMap<String, super::schema::SurfaceContract>> {
    let mut surfaces = std::collections::BTreeMap::new();
    surfaces.insert(String::from("rising-tide"), build_rising_tide_surface()?);
    surfaces.insert(String::from("mantle-coord"), build_mantle_coord_surface()?);
    surfaces.insert(String::from("source-gate-trust"), build_source_gate_trust_surface()?);
    surfaces.insert(String::from("fabric-time"), build_fabric_time_surface()?);
    surfaces.insert(String::from("node-runtime-ops"), build_node_runtime_surface()?);
    Ok(surfaces)
}

fn json_env_schema<T: serde::Serialize>(
    schema_id: &str,
    sample: &T,
    trust_boundary: &str,
) -> molten::failures::Result<super::schema::EnvelopeSchemaSpec> {
    Ok(super::schema::EnvelopeSchemaSpec {
        schema_id: String::from(schema_id),
        format: String::from(super::schema::CURRENT_JSON_ENVELOPE_ENCODING),
        required_fields: super::schema::derive_serialized_object_keys(sample)?,
        trust_boundary: String::from(trust_boundary),
    })
}

fn kamacite_v2_env_schema<T: serde::Serialize>(
    schema_id: &str,
    sample: &T,
    trust_boundary: &str,
) -> molten::failures::Result<super::schema::EnvelopeSchemaSpec> {
    Ok(super::schema::EnvelopeSchemaSpec {
        schema_id: String::from(schema_id),
        format: String::from(super::schema::KAMACITE_PRESERVES_V2_ENVELOPE_ENCODING),
        required_fields: super::schema::derive_serialized_object_keys(sample)?,
        trust_boundary: String::from(trust_boundary),
    })
}

fn preserves_record_schema(
    value: &preserves::IOValue,
    trust_boundary: &str,
) -> molten::failures::Result<super::schema::EnvelopeSchemaSpec> {
    if !value.is_record() {
        return Err(molten::failures::Failure::invalid_harness(
            "fabric-time contract sample must be a Preserves record",
        ));
    }
    let schema_id = value.label().as_symbol().map(|symbol| symbol.as_ref().to_owned()).ok_or_else(|| {
        molten::failures::Failure::invalid_harness("fabric-time Preserves record label must be a symbol")
    })?;
    let mut fields = std::collections::BTreeSet::new();
    for entry in value.iter() {
        if entry.is_record() && entry.label().as_symbol().as_deref() == Some("field") && entry.len() >= 1 {
            let name = entry.index(0);
            if let Some(symbol) = name.as_symbol() {
                fields.insert(symbol.as_ref().to_owned());
            } else if let Some(text) = name.as_string() {
                fields.insert(text.as_ref().to_owned());
            }
        }
    }
    Ok(super::schema::EnvelopeSchemaSpec {
        schema_id,
        format: String::from(super::schema::CURRENT_PRESERVES_TEXT_ENCODING),
        required_fields: fields.into_iter().collect(),
        trust_boundary: String::from(trust_boundary),
    })
}

fn build_rising_tide_surface() -> molten::failures::Result<super::schema::SurfaceContract> {
    let receipt = molten::rising_tide::RisingTideReceipt {
        schema: String::from(molten::rising_tide::RISING_TIDE_RECEIPT_SCHEMA),
        repo: String::from("Aspen"),
        git_rev: String::from("0000000000000000000000000000000000000000"),
        host: String::from("contract-sample"),
        arch: String::from("x86_64-linux"),
        generation_blake3: String::from(SAMPLE_HEX),
        provenance_class: molten::rising_tide::RisingTideProvenanceClass::LoopbackUnit,
        status: molten::rising_tide::RisingTideStatus::Verified,
        profile: Some(String::from("sample")),
        replay_digest_blake3: Some(String::from(SAMPLE_HEX)),
        guest_image_closure_digest: Some(String::from(SAMPLE_HEX)),
        non_claims: vec![String::from("sample")],
        recorded_at_unix_secs: 0,
        fabric_logical_tick: 0,
        ttl_secs: 60,
        signer_key_id: String::from(SAMPLE_HEX),
        signature_hex: String::from(SAMPLE_HEX),
    };
    let schedule = molten::rising_tide::RisingTideSchedule {
        schema: String::from(molten::rising_tide::RISING_TIDE_SCHEDULE_SCHEMA),
        schedule_id: String::from("sample"),
        profile: String::from("sample"),
        required_verify_kvm: false,
        required_arch: Some(String::from("x86_64-linux")),
        interval_secs: 60,
        generation_fence: 1,
        next_due_unix_secs: 60,
        last_claimed_by: Some(String::from("sample")),
        last_receipt_blake3: Some(String::from(SAMPLE_HEX)),
    };
    let durable = molten::rising_tide::DurableScheduleV1 {
        schema: String::from(molten::rising_tide::RISING_TIDE_DURABLE_SCHEDULE_SCHEMA),
        schedule_id: String::from("sample"),
        target_job: String::from("sample"),
        every_ticks: 60,
        next_due_tick: 60,
        lease_ttl_ticks: 30,
        catch_up: molten::rising_tide::RisingTideCatchUpPolicy::RunLatestOnce,
        fence_term: 1,
        fence_index: 1,
        holder_node: Some(String::from("sample")),
        last_receipt_ref: Some(String::from(SAMPLE_REF)),
        required_capabilities: std::collections::BTreeSet::new(),
    };
    let matrix = molten::rising_tide::FleetCapabilityMatrix {
        schema: String::from(molten::rising_tide::RISING_TIDE_MATRIX_SCHEMA),
        evaluated_at_unix_secs: 0,
        columns: Vec::new(),
        rows: Vec::new(),
        rejected_receipts: Vec::new(),
        unmapped_receipt_blake3s: Vec::new(),
    };
    let verdict = molten::rising_tide::RisingTidePromotionVerdict {
        schema: String::from(molten::rising_tide::RISING_TIDE_PROMOTION_VERDICT_SCHEMA),
        allowed: false,
        decision: molten::rising_tide::PromotionDecision::Deny,
        candidate_generation_blake3: String::from(SAMPLE_HEX),
        evaluated_at_unix_secs: 0,
        required_classes: Vec::new(),
        satisfied_classes: std::collections::BTreeMap::new(),
        missing_classes: Vec::new(),
        uncovered_repos: Vec::new(),
        rejected_receipts: Vec::new(),
        reasons: Vec::new(),
        break_glass_used: false,
        break_glass_approver_kind: Some(String::from("yubikey-piv")),
        break_glass_non_claims: Vec::new(),
    };
    let break_glass = molten::rising_tide::HardwareBreakGlass {
        schema: String::from(molten::rising_tide::RISING_TIDE_BREAK_GLASS_SCHEMA),
        candidate_generation_blake3: String::from(SAMPLE_HEX),
        approver_kind: String::from("yubikey-piv"),
        reason: String::from("sample"),
        non_claims: vec![String::from("sample")],
        issued_at_unix_secs: 0,
        expires_at_unix_secs: 60,
        signer_key_id: String::from(SAMPLE_HEX),
        signature_hex: String::from(SAMPLE_HEX),
    };

    let mut schemas = std::collections::BTreeMap::new();
    schemas.insert(
        String::from("receipt"),
        kamacite_v2_env_schema(molten::rising_tide::RISING_TIDE_RECEIPT_SCHEMA, &receipt, "signed-provenance-receipt")?,
    );
    schemas.insert(
        String::from("schedule"),
        json_env_schema(molten::rising_tide::RISING_TIDE_SCHEDULE_SCHEMA, &schedule, "generation-fenced-schedule")?,
    );
    schemas.insert(
        String::from("durable_schedule"),
        json_env_schema(
            molten::rising_tide::RISING_TIDE_DURABLE_SCHEDULE_SCHEMA,
            &durable,
            "generation-fenced-schedule",
        )?,
    );
    schemas.insert(
        String::from("matrix"),
        json_env_schema(molten::rising_tide::RISING_TIDE_MATRIX_SCHEMA, &matrix, "read-only-capability-projection")?,
    );
    schemas.insert(
        String::from("promotion_verdict"),
        json_env_schema(
            molten::rising_tide::RISING_TIDE_PROMOTION_VERDICT_SCHEMA,
            &verdict,
            "fail-closed-promotion-gate",
        )?,
    );
    schemas.insert(
        String::from("break_glass"),
        json_env_schema(
            molten::rising_tide::RISING_TIDE_BREAK_GLASS_SCHEMA,
            &break_glass,
            "hardware-attested-break-glass",
        )?,
    );

    Ok(super::schema::SurfaceContract {
        cli_roots: vec![String::from("molten rising-tide")],
        subcommands: vec![
            String::from("emit"),
            String::from("matrix"),
            String::from("promote-check"),
            String::from("schedule-due"),
            String::from("schedule-set"),
        ],
        envelope_encoding: String::from(super::schema::KAMACITE_PRESERVES_V2_ENVELOPE_ENCODING),
        non_claims: vec![String::from(
            "rising-tide receipts persist as canonical kamacite-preserves-packed-canonical-v2 vein_envelope \
             records (.preserves); schedules, matrix/verdict stdout projections, and hardware break-glass records \
             remain legacy-json-v1",
        )],
        envelope_schemas: schemas,
    })
}

fn build_mantle_coord_surface() -> molten::failures::Result<super::schema::SurfaceContract> {
    let lease = molten::mantle_coord::MantleGcLease {
        schema: String::from(molten::mantle_coord::MANTLE_GC_LEASE_SCHEMA),
        lease_id: String::from("sample"),
        host: String::from("sample"),
        pinned_store_paths: vec![String::from("/nix/store/sample")],
        created_at_ms: 0,
        expires_at_ms: 1_000,
    };
    let plan = molten::mantle_coord::MantleGcPlan {
        host: String::from("sample"),
        store_dir: String::from("/nix/store"),
        plan_digest_blake3: String::from(SAMPLE_HEX),
        evict_paths: Vec::new(),
        generation_fence: 1,
        fabric_time_ms: 0,
        override_reason: Some(String::from("sample")),
        non_claims: Vec::new(),
    };
    let decision = molten::mantle_coord::GcSafetyDecision::Allow {
        schema: String::from(molten::mantle_coord::MANTLE_GC_DECISION_SCHEMA),
        host: String::from("sample"),
        store_dir: String::from("/nix/store"),
        plan_digest_blake3: String::from(SAMPLE_HEX),
        generation_fence: 1,
        fabric_time_ms: 0,
        evict_paths: Vec::new(),
        decision_digest_blake3: String::from(SAMPLE_HEX),
        active_lease_ids: Vec::new(),
        non_claims: Vec::new(),
    };
    let host_fence = crate::cli_mantle_coord::args::HostGcFenceState {
        schema: String::from(crate::cli_mantle_coord::args::HOST_GC_FENCE_SCHEMA),
        host: String::from("sample"),
        generation_fence: 1,
        last_plan_digest_blake3: String::from(SAMPLE_HEX),
        last_decision_digest_blake3: String::from(SAMPLE_HEX),
        updated_at_ms: 0,
    };
    let replay_record = molten::mantle_coord::FlakeReplayRecord {
        replay_id: String::from("sample"),
        schema: String::from(molten::mantle_coord::FLAKE_REPLAY_V1_SCHEMA),
        host: String::from("sample"),
        repo: String::from("brittonr/aspen"),
        rev: String::from("0000000000000000000000000000000000000000"),
        target: String::from("x86_64-linux"),
        bundle_blake3: String::from(SAMPLE_HEX),
        iroh_blob_ticket: String::from("blobaaaa"),
        fabric_time_ms: 0,
        non_claims: Vec::new(),
    };
    let replay_index = molten::mantle_coord::FlakeReplayIndex::new();

    let mut schemas = std::collections::BTreeMap::new();
    schemas.insert(
        String::from("gc_lease"),
        kamacite_v2_env_schema(molten::mantle_coord::MANTLE_GC_LEASE_SCHEMA, &lease, "gc-lease-pin")?,
    );
    schemas.insert(
        String::from("gc_plan"),
        kamacite_v2_env_schema(molten::mantle_coord::MANTLE_GC_PLAN_SCHEMA, &plan, "gc-plan-input")?,
    );
    schemas.insert(
        String::from("gc_decision"),
        kamacite_v2_env_schema(
            molten::mantle_coord::MANTLE_GC_DECISION_SCHEMA,
            &decision,
            "fail-closed-gc-safety-decision",
        )?,
    );
    schemas.insert(
        String::from("gc_host_fence"),
        kamacite_v2_env_schema(
            crate::cli_mantle_coord::args::HOST_GC_FENCE_SCHEMA,
            &host_fence,
            "monotonic-generation-fence",
        )?,
    );
    schemas.insert(
        String::from("flake_replay_entry"),
        kamacite_v2_env_schema(
            molten::mantle_coord::FLAKE_REPLAY_V1_SCHEMA,
            &replay_record,
            "content-addressed-replay-index",
        )?,
    );
    schemas.insert(
        String::from("flake_replay_index"),
        kamacite_v2_env_schema(
            molten::mantle_coord::FLAKE_REPLAY_INDEX_SCHEMA,
            &replay_index,
            "read-only-replay-index",
        )?,
    );

    Ok(super::schema::SurfaceContract {
        cli_roots: vec![String::from("molten mantle-coord")],
        subcommands: vec![
            String::from("gc-plan-check"),
            String::from("lease-pin"),
            String::from("replay-list"),
            String::from("replay-record"),
        ],
        envelope_encoding: String::from(super::schema::KAMACITE_PRESERVES_V2_ENVELOPE_ENCODING),
        non_claims: vec![String::from(
            "Persisted mantle-coord GC leases, host fences, GC decision receipts, and Flake-Replay entries use \
             canonical kamacite-preserves-packed-canonical-v2 vein_envelope records (.preserves); --json stdout is a \
             lossless inspection projection",
        )],
        envelope_schemas: schemas,
    })
}

fn build_source_gate_trust_surface() -> molten::failures::Result<super::schema::SurfaceContract> {
    let mantle_trust = molten::daemon_core::MantleTrust {
        schema: String::from(molten::daemon_core::MANTLE_TRUST_SCHEMA),
        host: String::from("sample"),
        molten_bin_path: String::from("/run/current-system/sw/bin/molten"),
        molten_bin_blake3: String::from(SAMPLE_HEX),
        fleet_tcb_ca_dir: String::from("/etc/onixos/fleet-tcb-ca-path"),
        fleet_tcb_pins_blake3: String::from(SAMPLE_HEX),
        ed25519_public_key: String::from(SAMPLE_HEX),
        signature_hex: String::from(SAMPLE_HEX),
    };
    let fleet_pins = molten::daemon_core::FleetTcbPinsManifest {
        schema: String::from(molten::daemon_core::FLEET_TCB_PINS_SCHEMA),
        total_dual_isa_kernels: Some(0),
        bundles: Vec::new(),
        lms_pubkey_blake3: Some(String::from(SAMPLE_HEX)),
    };
    let pubkeys = molten::daemon_core::TrustedSourceGatePubkeysFile {
        schema: String::from(molten::daemon_core::TRUSTED_SOURCE_GATE_PUBKEYS_SCHEMA),
        ed25519_public_keys: Vec::new(),
    };

    let mut schemas = std::collections::BTreeMap::new();
    schemas.insert(String::from("source_gate_trust_v2"), super::schema::EnvelopeSchemaSpec {
        schema_id: String::from(molten::delegation::noble_admit::SOURCE_GATE_TRUST_ENVELOPE_SCHEMA),
        format: String::from(super::schema::KAMACITE_PRESERVES_V2_ENVELOPE_ENCODING),
        required_fields: vec![
            String::from("claimed_signer_pubkey"),
            String::from("fleet_tcb_ca_dir"),
            String::from("fleet_tcb_pins_blake3"),
            String::from("host"),
            String::from("molten_bin_blake3"),
            String::from("molten_bin_path"),
            String::from("signature"),
        ],
        trust_boundary: String::from("pinned-tcb-trust-root"),
    });
    schemas.insert(
        String::from("mantle_trust"),
        json_env_schema(molten::daemon_core::MANTLE_TRUST_SCHEMA, &mantle_trust, "pinned-tcb-trust-root")?,
    );
    schemas.insert(
        String::from("fleet_tcb_pins"),
        json_env_schema(molten::daemon_core::FLEET_TCB_PINS_SCHEMA, &fleet_pins, "pinned-tcb-manifest")?,
    );
    schemas.insert(
        String::from("trusted_source_gate_pubkeys"),
        json_env_schema(molten::daemon_core::TRUSTED_SOURCE_GATE_PUBKEYS_SCHEMA, &pubkeys, "pinned-tcb-trust-root")?,
    );

    Ok(super::schema::SurfaceContract {
        cli_roots: vec![
            String::from("aspen node seal-mantle-trust"),
            String::from("aspen verify attestation"),
            String::from("molten node seal-mantle-trust"),
            String::from("molten node verify-mantle-trust"),
            String::from("molten source-binding verify-attestation"),
        ],
        subcommands: vec![
            String::from("seal-mantle-trust"),
            String::from("verify-attestation"),
            String::from("verify-mantle-trust"),
        ],
        envelope_encoding: String::from(super::schema::CURRENT_JSON_ENVELOPE_ENCODING),
        non_claims: vec![String::from(
            "seal-mantle-trust emits sibling kamacite-preserves-packed-canonical-v2 aspen.source-gate-trust.v2 \
             envelopes alongside legacy-json-v1 source-gate-trust.json for node daemon compatibility; node daemon \
             (src/node/source-binding/mantle/admission.rs) and production compiled PinnedTrustRoot anchor tables \
             are NOT yet migrated off legacy-json-v1",
        )],
        envelope_schemas: schemas,
    })
}

fn build_fabric_time_surface() -> molten::failures::Result<super::schema::SurfaceContract> {
    let run = molten::fabric_time::run_executable(molten::fabric_time::Selection::DeterministicSimulation)?;
    let mut schemas = std::collections::BTreeMap::new();
    schemas.insert(
        String::from("profile"),
        preserves_record_schema(&run.simulation_profile.value, "admitted-time-profile")?,
    );
    schemas.insert(
        String::from("run_report"),
        preserves_record_schema(&run.report.value, "fabric-time-evidence-report")?,
    );
    if let Some(sample_event) = run.events.first() {
        schemas.insert(String::from("event"), preserves_record_schema(&sample_event.value, "causal-time-event")?);
    }

    Ok(super::schema::SurfaceContract {
        cli_roots: vec![String::from("molten fabric-time")],
        subcommands: vec![String::from("run-fixture"), String::from("show")],
        envelope_encoding: String::from(super::schema::CURRENT_PRESERVES_TEXT_ENCODING),
        non_claims: vec![String::from(
            "Currently emits preserves-text-v1 records; Kamacite tasks t1 and t2 will migrate fabric-time \
             records onto kamacite-preserves-packed-canonical-v2 envelopes",
        )],
        envelope_schemas: schemas,
    })
}

fn build_node_runtime_surface() -> molten::failures::Result<super::schema::SurfaceContract> {
    let dev_startup = crate::cli_dev::receipts::DevClusterStartupReceipt {
        schema: String::from(molten::delegation::isolation::DEV_EPHEMERAL_RECEIPT_SCHEMA),
        trust: String::from(molten::delegation::isolation::DEV_RECEIPT_TRUST_LABEL),
        wire_domain: String::from(molten::delegation::isolation::DEV_TRUST_WIRE_DOMAIN),
        cluster_id: String::from("sample"),
        anchor_ref: String::from(SAMPLE_REF),
        state_root_ref: String::from(SAMPLE_REF),
        keyring_ref: String::from(SAMPLE_REF),
        ca_key_ref: String::from(SAMPLE_REF),
        listener_addr: String::from("127.0.0.1:0"),
        session_subject_ref: String::from(SAMPLE_REF),
        startup_elapsed_ms: 0,
        nodes: Vec::new(),
        receipt_digest_blake3: String::from(SAMPLE_HEX),
    };
    let dev_build = crate::cli_dev::receipts::DevBuildReceipt {
        schema: String::from(crate::cli_dev::receipts::DEV_MANTLE_BUILD_RECEIPT_SCHEMA),
        bundle_schema: String::from("mantle-wasm-component-materialization-bundle-v1"),
        bundle_name: String::from("sample"),
        bundle_ref: String::from(SAMPLE_REF),
        manifest_blake3: String::from(SAMPLE_HEX),
        cohort_blake3: String::from(SAMPLE_HEX),
        final_portable_path: String::from("sample.wasm"),
        final_portable_digest_blake3: String::from(SAMPLE_HEX),
        final_portable_bytes: 0,
        wit_input_count: 0,
        stage_receipt_count: 0,
        verified_local_members: 0,
        cross_build_invoked: false,
    };
    let dev_deploy = crate::cli_dev::receipts::DevDeployReceipt {
        schema: String::from(crate::cli_dev::receipts::DEV_DEPLOY_RECEIPT_SCHEMA),
        trust: String::from(molten::delegation::isolation::DEV_RECEIPT_TRUST_LABEL),
        wire_domain: String::from(molten::delegation::isolation::DEV_TRUST_WIRE_DOMAIN),
        cluster_id: String::from("sample"),
        anchor_ref: String::from(SAMPLE_REF),
        actor_name: String::from("sample"),
        bundle_ref: String::from(SAMPLE_REF),
        component_digest_blake3: String::from(SAMPLE_HEX),
        target_nodes: Vec::new(),
        deployment_dir: String::from("sample"),
        admission_nonce_ref: String::from(SAMPLE_REF),
    };
    let dev_shutdown = crate::cli_dev::receipts::DevShutdownReceipt {
        schema: String::from(crate::cli_dev::receipts::DEV_SHUTDOWN_RECEIPT_SCHEMA),
        trust: String::from(molten::delegation::isolation::DEV_RECEIPT_TRUST_LABEL),
        cluster_id: String::from("sample"),
        anchor_ref: String::from(SAMPLE_REF),
        stopped_nodes: Vec::new(),
    };
    let topo_init = crate::cli_cluster::ops::topology::ClusterTopologyInitReceipt {
        schema: String::from(crate::cli_cluster::ops::topology::CLUSTER_TOPOLOGY_RECEIPT_SCHEMA),
        cluster_id: String::from("sample"),
        config_epoch: 1,
        algorithm_profile: String::from("raft"),
        quorum_size: 3,
        state_root: String::from("sample"),
        topology_digest_blake3: String::from(SAMPLE_HEX),
        initialized_nodes: Vec::new(),
        authority_fabricated: false,
    };
    let learner_join = crate::cli_cluster::ops::bound_join::LearnerOnboardingReceipt {
        schema: String::from(crate::cli_cluster::ops::bound_join::LEARNER_ONBOARDING_RECEIPT_SCHEMA),
        token_id: String::from("sample"),
        audience: String::from("sample"),
        target_endpoint: String::from("127.0.0.1:7400"),
        node_id: String::from("node-1"),
        admitted_role: String::from("learner"),
        config_epoch: 1,
        nonce_blake3: String::from(SAMPLE_REF),
        token_digest_blake3: String::from(SAMPLE_REF),
        committed_at_epoch: 0,
        is_voter_promotion_admitted: false,
    };
    let readonly_status = crate::cli_status::ReadonlyNodeStatus {
        state_root: String::from("sample"),
        lifecycle: String::from("initialized"),
        has_config: true,
        has_startup_receipt: false,
        has_shutdown_receipt: false,
        present_namespaces: Vec::new(),
        namespace_entry_counts: std::collections::BTreeMap::new(),
    };

    let mut schemas = std::collections::BTreeMap::new();
    schemas.insert(
        String::from("dev_startup_receipt"),
        json_env_schema(
            molten::delegation::isolation::DEV_EPHEMERAL_RECEIPT_SCHEMA,
            &dev_startup,
            "dev-ephemeral-non-production",
        )?,
    );
    schemas.insert(
        String::from("dev_mantle_build_receipt"),
        json_env_schema(
            crate::cli_dev::receipts::DEV_MANTLE_BUILD_RECEIPT_SCHEMA,
            &dev_build,
            "dev-ephemeral-non-production",
        )?,
    );
    schemas.insert(
        String::from("dev_deploy_receipt"),
        json_env_schema(
            crate::cli_dev::receipts::DEV_DEPLOY_RECEIPT_SCHEMA,
            &dev_deploy,
            "dev-ephemeral-non-production",
        )?,
    );
    schemas.insert(
        String::from("dev_shutdown_receipt"),
        json_env_schema(
            crate::cli_dev::receipts::DEV_SHUTDOWN_RECEIPT_SCHEMA,
            &dev_shutdown,
            "dev-ephemeral-non-production",
        )?,
    );
    schemas.insert(
        String::from("cluster_topology_init_receipt"),
        json_env_schema(
            crate::cli_cluster::ops::topology::CLUSTER_TOPOLOGY_RECEIPT_SCHEMA,
            &topo_init,
            "bounded-nickel-topology-init",
        )?,
    );
    schemas.insert(
        String::from("cluster_learner_onboarding_receipt"),
        json_env_schema(
            crate::cli_cluster::ops::bound_join::LEARNER_ONBOARDING_RECEIPT_SCHEMA,
            &learner_join,
            "single-use-durable-nonce-learner-join",
        )?,
    );
    schemas.insert(
        String::from("readonly_node_status"),
        json_env_schema("aspen.readonly-node-status.v1", &readonly_status, "read-only-node-state-view")?,
    );

    Ok(super::schema::SurfaceContract {
        cli_roots: vec![
            String::from("aspen cluster"),
            String::from("aspen dev"),
            String::from("aspen node"),
            String::from("aspen policy"),
            String::from("molten cluster"),
            String::from("molten dev"),
            String::from("molten node"),
            String::from("molten status"),
        ],
        subcommands: vec![
            String::from("build"),
            String::from("deploy"),
            String::from("down"),
            String::from("init"),
            String::from("join"),
            String::from("status"),
            String::from("up"),
        ],
        envelope_encoding: String::from(super::schema::CURRENT_JSON_ENVELOPE_ENCODING),
        non_claims: vec![String::from(
            "Dev receipts are strictly non-production and never satisfy ProductionTrustAnchor admission",
        )],
        envelope_schemas: schemas,
    })
}
