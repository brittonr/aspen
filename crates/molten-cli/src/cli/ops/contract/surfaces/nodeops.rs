fn insert_dev_runtime_schemas(
    schemas: &mut std::collections::BTreeMap<String, super::super::model::EnvelopeSchemaSpec>,
) -> molten::failures::Result<()> {
    let dev_startup = crate::cli_dev::receipts::DevClusterStartupReceipt {
        schema: String::from(molten::delegation::isolation::DEV_EPHEMERAL_RECEIPT_SCHEMA),
        trust: String::from(molten::delegation::isolation::DEV_RECEIPT_TRUST_LABEL),
        wire_domain: String::from(molten::delegation::isolation::DEV_TRUST_WIRE_DOMAIN),
        cluster_id: String::from("sample"),
        anchor_ref: String::from(super::SAMPLE_REF),
        state_root_ref: String::from(super::SAMPLE_REF),
        keyring_ref: String::from(super::SAMPLE_REF),
        ca_key_ref: String::from(super::SAMPLE_REF),
        listener_addr: String::from("127.0.0.1:0"),
        session_subject_ref: String::from(super::SAMPLE_REF),
        startup_elapsed_ms: 0,
        nodes: Vec::new(),
        receipt_digest_blake3: String::from(super::SAMPLE_HEX),
    };
    let dev_build = crate::cli_dev::receipts::DevBuildReceipt {
        schema: String::from(crate::cli_dev::receipts::DEV_MANTLE_BUILD_RECEIPT_SCHEMA),
        bundle_schema: String::from("mantle-wasm-component-materialization-bundle-v1"),
        bundle_name: String::from("sample"),
        bundle_ref: String::from(super::SAMPLE_REF),
        manifest_blake3: String::from(super::SAMPLE_HEX),
        cohort_blake3: String::from(super::SAMPLE_HEX),
        final_portable_path: String::from("sample.wasm"),
        final_portable_digest_blake3: String::from(super::SAMPLE_HEX),
        final_portable_bytes: 0,
        wit_input_count: 0,
        stage_receipt_count: 0,
        verified_local_members: 0,
        cross_build_invoked: false,
    };
    schemas.insert(
        String::from("dev_startup_receipt"),
        super::json_env_schema(
            molten::delegation::isolation::DEV_EPHEMERAL_RECEIPT_SCHEMA,
            &dev_startup,
            super::Boundary("dev-ephemeral-non-production"),
        )?,
    );
    schemas.insert(
        String::from("dev_mantle_build_receipt"),
        super::json_env_schema(
            crate::cli_dev::receipts::DEV_MANTLE_BUILD_RECEIPT_SCHEMA,
            &dev_build,
            super::Boundary("dev-ephemeral-non-production"),
        )?,
    );
    debug_assert!(schemas.contains_key("dev_startup_receipt"));
    debug_assert!(schemas.contains_key("dev_mantle_build_receipt"));
    Ok(())
}

fn insert_dev_deploy_and_shutdown_schemas(
    schemas: &mut std::collections::BTreeMap<String, super::super::model::EnvelopeSchemaSpec>,
) -> molten::failures::Result<()> {
    let dev_deploy = crate::cli_dev::receipts::DevDeployReceipt {
        schema: String::from(crate::cli_dev::receipts::DEV_DEPLOY_RECEIPT_SCHEMA),
        trust: String::from(molten::delegation::isolation::DEV_RECEIPT_TRUST_LABEL),
        wire_domain: String::from(molten::delegation::isolation::DEV_TRUST_WIRE_DOMAIN),
        cluster_id: String::from("sample"),
        anchor_ref: String::from(super::SAMPLE_REF),
        actor_name: String::from("sample"),
        bundle_ref: String::from(super::SAMPLE_REF),
        component_digest_blake3: String::from(super::SAMPLE_HEX),
        target_nodes: Vec::new(),
        deployment_dir: String::from("sample"),
        admission_nonce_ref: String::from(super::SAMPLE_REF),
    };
    let dev_shutdown = crate::cli_dev::receipts::DevShutdownReceipt {
        schema: String::from(crate::cli_dev::receipts::DEV_SHUTDOWN_RECEIPT_SCHEMA),
        trust: String::from(molten::delegation::isolation::DEV_RECEIPT_TRUST_LABEL),
        cluster_id: String::from("sample"),
        anchor_ref: String::from(super::SAMPLE_REF),
        stopped_nodes: Vec::new(),
    };
    schemas.insert(
        String::from("dev_deploy_receipt"),
        super::json_env_schema(
            crate::cli_dev::receipts::DEV_DEPLOY_RECEIPT_SCHEMA,
            &dev_deploy,
            super::Boundary("dev-ephemeral-non-production"),
        )?,
    );
    schemas.insert(
        String::from("dev_shutdown_receipt"),
        super::json_env_schema(
            crate::cli_dev::receipts::DEV_SHUTDOWN_RECEIPT_SCHEMA,
            &dev_shutdown,
            super::Boundary("dev-ephemeral-non-production"),
        )?,
    );
    debug_assert!(schemas.contains_key("dev_deploy_receipt"));
    debug_assert!(schemas.contains_key("dev_shutdown_receipt"));
    Ok(())
}

fn insert_cluster_and_status_schemas(
    schemas: &mut std::collections::BTreeMap<String, super::super::model::EnvelopeSchemaSpec>,
) -> molten::failures::Result<()> {
    let topo_init = crate::cli_cluster::ops::graph::ClusterTopologyInitReceipt {
        schema: String::from(crate::cli_cluster::ops::graph::CLUSTER_TOPOLOGY_RECEIPT_SCHEMA),
        cluster_id: String::from("sample"),
        config_epoch: 1,
        algorithm_profile: String::from("raft"),
        quorum_nodes: 3,
        state_root: String::from("sample"),
        topology_digest_blake3: String::from(super::SAMPLE_HEX),
        initialized_nodes: Vec::new(),
        authority_fabricated: false,
    };
    let learner_join = crate::cli_cluster::ops::enroll::LearnerOnboardingReceipt {
        schema: String::from(crate::cli_cluster::ops::enroll::LEARNER_ONBOARDING_RECEIPT_SCHEMA),
        token_id: String::from("sample"),
        audience: String::from("sample"),
        target_endpoint: String::from("127.0.0.1:7400"),
        node_id: String::from("node-1"),
        admitted_role: String::from("learner"),
        config_epoch: 1,
        nonce_blake3: String::from(super::SAMPLE_REF),
        token_digest_blake3: String::from(super::SAMPLE_REF),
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
    schemas.insert(
        String::from("cluster_topology_init_receipt"),
        super::json_env_schema(
            crate::cli_cluster::ops::graph::CLUSTER_TOPOLOGY_RECEIPT_SCHEMA,
            &topo_init,
            super::Boundary("bounded-nickel-topology-init"),
        )?,
    );
    schemas.insert(
        String::from("cluster_learner_onboarding_receipt"),
        super::json_env_schema(
            crate::cli_cluster::ops::enroll::LEARNER_ONBOARDING_RECEIPT_SCHEMA,
            &learner_join,
            super::Boundary("single-use-durable-nonce-learner-join"),
        )?,
    );
    schemas.insert(
        String::from("readonly_node_status"),
        super::json_env_schema(
            "aspen.readonly-node-status.v1",
            &readonly_status,
            super::Boundary("read-only-node-state-view"),
        )?,
    );
    debug_assert!(schemas.contains_key("cluster_topology_init_receipt"));
    debug_assert!(schemas.contains_key("readonly_node_status"));
    Ok(())
}

pub(super) fn build_node_runtime_surface() -> molten::failures::Result<super::super::model::SurfaceContract> {
    let mut schemas = std::collections::BTreeMap::new();
    insert_dev_runtime_schemas(&mut schemas)?;
    insert_dev_deploy_and_shutdown_schemas(&mut schemas)?;
    insert_cluster_and_status_schemas(&mut schemas)?;
    debug_assert_eq!(schemas.len(), 7);
    debug_assert!(schemas.contains_key("dev_startup_receipt"));
    Ok(super::super::model::SurfaceContract {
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
        envelope_encoding: String::from(super::super::model::CURRENT_JSON_ENVELOPE_ENCODING),
        non_claims: vec![String::from(
            "Dev receipts are strictly non-production and never satisfy ProductionTrustAnchor admission",
        )],
        envelope_schemas: schemas,
    })
}
