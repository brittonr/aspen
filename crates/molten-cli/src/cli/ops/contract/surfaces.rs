//! Operational surface envelope schemas for `rising-tide`, `mantle-coord`, `source-gate-trust`,
//! `fabric-time`, and `node-runtime-ops`.
// r[impl molten.contracts.locked_cli_and_json_export]

use std::collections::BTreeMap;

use super::schema::EnvelopeSchemaSpec;
use super::schema::KAMACITE_ENVELOPE_ENCODING;
use super::schema::SurfaceContract;

pub(super) fn build_surface_contracts() -> BTreeMap<String, SurfaceContract> {
    let mut surfaces = BTreeMap::new();
    surfaces.insert(String::from("rising-tide"), build_rising_tide_surface());
    surfaces.insert(String::from("mantle-coord"), build_mantle_coord_surface());
    surfaces.insert(String::from("source-gate-trust"), build_source_gate_trust_surface());
    surfaces.insert(String::from("fabric-time"), build_fabric_time_surface());
    surfaces.insert(String::from("node-runtime-ops"), build_node_runtime_surface());
    surfaces
}

fn env_schema(schema_id: &str, format: &str, fields: &[&str], trust_boundary: &str) -> EnvelopeSchemaSpec {
    EnvelopeSchemaSpec {
        schema_id: String::from(schema_id),
        format: String::from(format),
        required_fields: fields.iter().map(|field| String::from(*field)).collect(),
        trust_boundary: String::from(trust_boundary),
    }
}

fn build_rising_tide_surface() -> SurfaceContract {
    let mut schemas = BTreeMap::new();
    schemas.insert(
        String::from("receipt"),
        env_schema(
            molten::rising_tide::RISING_TIDE_RECEIPT_SCHEMA,
            "kamacite-preserves-v2+json",
            &[
                "schema",
                "repo",
                "git_rev",
                "host",
                "arch",
                "generation_blake3",
                "provenance",
                "status",
                "non_claims",
                "ed25519_public_key",
                "ed25519_signature",
            ],
            "signed-provenance-receipt",
        ),
    );
    schemas.insert(
        String::from("schedule"),
        env_schema(
            molten::rising_tide::RISING_TIDE_SCHEDULE_SCHEMA,
            "kamacite-preserves-v2+json",
            &["schema", "schedule_id", "profile", "interval_secs", "next_due_unix"],
            "generation-fenced-schedule",
        ),
    );
    schemas.insert(
        String::from("durable_schedule"),
        env_schema(
            molten::rising_tide::RISING_TIDE_DURABLE_SCHEDULE_SCHEMA,
            "kamacite-preserves-v2+json",
            &["schema", "schedule_id", "generation", "next_due_unix"],
            "generation-fenced-schedule",
        ),
    );
    schemas.insert(
        String::from("matrix"),
        env_schema(
            molten::rising_tide::RISING_TIDE_MATRIX_SCHEMA,
            "json-projection",
            &["schema", "rows"],
            "read-only-capability-projection",
        ),
    );
    schemas.insert(
        String::from("promotion_verdict"),
        env_schema(
            molten::rising_tide::RISING_TIDE_PROMOTION_VERDICT_SCHEMA,
            "kamacite-preserves-v2+json",
            &["schema", "candidate_gen", "admitted", "missing_classes"],
            "fail-closed-promotion-gate",
        ),
    );
    schemas.insert(
        String::from("break_glass"),
        env_schema(
            molten::rising_tide::RISING_TIDE_BREAK_GLASS_SCHEMA,
            "kamacite-preserves-v2+json",
            &["schema", "approver_kind", "ed25519_signature"],
            "hardware-attested-break-glass",
        ),
    );
    SurfaceContract {
        cli_roots: vec![String::from("molten rising-tide")],
        subcommands: vec![
            String::from("emit"),
            String::from("matrix"),
            String::from("promote-check"),
            String::from("schedule-due"),
            String::from("schedule-set"),
        ],
        envelope_encoding: String::from(KAMACITE_ENVELOPE_ENCODING),
        envelope_schemas: schemas,
    }
}

fn build_mantle_coord_surface() -> SurfaceContract {
    let mut schemas = BTreeMap::new();
    schemas.insert(
        String::from("gc_lease"),
        env_schema(
            molten::mantle_coord::MANTLE_GC_LEASE_SCHEMA,
            "kamacite-preserves-v2+json",
            &["schema", "lease_id", "host", "paths", "issued_at_ms", "expires_at_ms"],
            "gc-lease-pin",
        ),
    );
    schemas.insert(
        String::from("gc_plan"),
        env_schema(
            molten::mantle_coord::MANTLE_GC_PLAN_SCHEMA,
            "kamacite-preserves-v2+json",
            &["schema", "host", "plan_digest_blake3", "evict_paths"],
            "gc-plan-input",
        ),
    );
    schemas.insert(
        String::from("gc_decision"),
        env_schema(
            molten::mantle_coord::MANTLE_GC_DECISION_SCHEMA,
            "kamacite-preserves-v2+json",
            &["schema", "admitted", "plan_digest_blake3", "blocked_paths"],
            "fail-closed-gc-safety-decision",
        ),
    );
    schemas.insert(
        String::from("gc_host_fence"),
        env_schema(
            crate::cli_mantle_coord::HOST_GC_FENCE_SCHEMA,
            "kamacite-preserves-v2+json",
            &[
                "schema",
                "host",
                "generation_fence",
                "last_plan_digest_blake3",
                "last_decision_digest_blake3",
                "updated_at_ms",
            ],
            "monotonic-generation-fence",
        ),
    );
    schemas.insert(
        String::from("flake_replay_entry"),
        env_schema(
            molten::mantle_coord::FLAKE_REPLAY_V1_SCHEMA,
            "kamacite-preserves-v2+json",
            &[
                "schema",
                "replay_id",
                "host",
                "repo",
                "rev",
                "target",
                "bundle_blake3",
                "ticket",
                "recorded_at_ms",
            ],
            "content-addressed-replay-index",
        ),
    );
    schemas.insert(
        String::from("flake_replay_index"),
        env_schema(
            molten::mantle_coord::FLAKE_REPLAY_INDEX_SCHEMA,
            "json-projection",
            &["schema", "count", "index_digest_blake3", "records"],
            "read-only-replay-index",
        ),
    );
    SurfaceContract {
        cli_roots: vec![String::from("molten mantle-coord")],
        subcommands: vec![
            String::from("gc-plan-check"),
            String::from("lease-pin"),
            String::from("replay-list"),
            String::from("replay-record"),
        ],
        envelope_encoding: String::from(KAMACITE_ENVELOPE_ENCODING),
        envelope_schemas: schemas,
    }
}

fn build_source_gate_trust_surface() -> SurfaceContract {
    let mut schemas = BTreeMap::new();
    schemas.insert(
        String::from("mantle_trust"),
        env_schema(
            molten::daemon_core::MANTLE_TRUST_SCHEMA,
            "kamacite-preserves-v2+json",
            &[
                "schema",
                "host",
                "molten_bin_blake3",
                "fleet_tcb_pins_blake3",
                "ed25519_public_key",
                "ed25519_signature",
            ],
            "pinned-tcb-trust-root",
        ),
    );
    schemas.insert(
        String::from("fleet_tcb_pins"),
        env_schema(
            molten::daemon_core::FLEET_TCB_PINS_SCHEMA,
            "kamacite-preserves-v2+json",
            &["schema"],
            "pinned-tcb-manifest",
        ),
    );
    schemas.insert(
        String::from("trusted_source_gate_pubkeys"),
        env_schema(
            molten::daemon_core::TRUSTED_SOURCE_GATE_PUBKEYS_SCHEMA,
            "kamacite-preserves-v2+json",
            &["schema", "pubkeys"],
            "pinned-tcb-trust-root",
        ),
    );
    SurfaceContract {
        cli_roots: vec![
            String::from("aspen node seal-mantle-trust"),
            String::from("aspen verify attestation"),
            String::from("molten node seal-mantle-trust"),
            String::from("molten source-binding verify-attestation"),
        ],
        subcommands: vec![String::from("seal-mantle-trust"), String::from("verify-attestation")],
        envelope_encoding: String::from(KAMACITE_ENVELOPE_ENCODING),
        envelope_schemas: schemas,
    }
}

fn build_fabric_time_surface() -> SurfaceContract {
    let mut schemas = BTreeMap::new();
    schemas.insert(
        String::from("runnable"),
        env_schema(
            molten::fabric_time::FABRIC_RUNNABLE_SCHEMA,
            "kamacite-preserves-v2",
            &["schema", "runnable_id", "generation"],
            "deterministic-scheduler-runnable",
        ),
    );
    schemas.insert(
        String::from("profile"),
        env_schema(
            "fabric-time-profile-v1",
            "kamacite-preserves-v2",
            &["profile_ref", "kind"],
            "admitted-time-profile",
        ),
    );
    schemas.insert(
        String::from("event"),
        env_schema(
            "fabric-time-event-v2",
            "kamacite-preserves-v2",
            &["profile_ref", "kind", "generation", "subject", "action"],
            "causal-time-event",
        ),
    );
    schemas.insert(
        String::from("run_report"),
        env_schema(
            "fabric-time-run-v1",
            "kamacite-preserves-v2",
            &["profile_ref", "evidence_refs"],
            "fabric-time-evidence-report",
        ),
    );
    SurfaceContract {
        cli_roots: vec![String::from("molten fabric-time")],
        subcommands: vec![String::from("run-fixture"), String::from("show")],
        envelope_encoding: String::from(KAMACITE_ENVELOPE_ENCODING),
        envelope_schemas: schemas,
    }
}

fn build_node_runtime_surface() -> SurfaceContract {
    let mut schemas = BTreeMap::new();
    schemas.insert(
        String::from("dev_startup_receipt"),
        env_schema(
            molten::delegation::isolation::DEV_EPHEMERAL_RECEIPT_SCHEMA,
            "json",
            &[
                "schema",
                "trust",
                "wire_domain",
                "cluster_id",
                "anchor_ref",
                "nodes",
                "startup_elapsed_ms",
            ],
            "dev-ephemeral-non-production",
        ),
    );
    schemas.insert(
        String::from("dev_mantle_build_receipt"),
        env_schema(
            crate::cli_dev::DEV_MANTLE_BUILD_RECEIPT_SCHEMA,
            "json",
            &["schema", "bundle_name", "verified_local_members", "cross_build_invoked"],
            "dev-ephemeral-non-production",
        ),
    );
    schemas.insert(
        String::from("dev_deploy_receipt"),
        env_schema(
            crate::cli_dev::DEV_DEPLOY_RECEIPT_SCHEMA,
            "json",
            &["schema", "trust", "cluster_id", "actor", "target_nodes"],
            "dev-ephemeral-non-production",
        ),
    );
    schemas.insert(
        String::from("dev_shutdown_receipt"),
        env_schema(
            crate::cli_dev::DEV_SHUTDOWN_RECEIPT_SCHEMA,
            "json",
            &["schema", "cluster_id", "stopped_nodes"],
            "dev-ephemeral-non-production",
        ),
    );
    schemas.insert(
        String::from("cluster_topology_init_receipt"),
        env_schema(
            crate::cli_cluster::CLUSTER_TOPOLOGY_RECEIPT_SCHEMA,
            "json",
            &["schema", "cluster_id", "initialized_nodes", "authority_fabricated"],
            "bounded-nickel-topology-init",
        ),
    );
    schemas.insert(
        String::from("cluster_learner_onboarding_receipt"),
        env_schema(
            crate::cli_cluster::LEARNER_ONBOARDING_RECEIPT_SCHEMA,
            "json",
            &["schema", "node_id", "admitted_role", "is_voter_promotion_admitted"],
            "single-use-durable-nonce-learner-join",
        ),
    );
    schemas.insert(
        String::from("readonly_node_status"),
        env_schema(
            "aspen.readonly-node-status.v1",
            "json",
            &[
                "state_root",
                "lifecycle",
                "has_config",
                "has_startup_receipt",
                "has_shutdown_receipt",
                "present_namespaces",
                "namespace_entry_counts",
            ],
            "read-only-node-state-view",
        ),
    );
    SurfaceContract {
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
        envelope_encoding: String::from(KAMACITE_ENVELOPE_ENCODING),
        envelope_schemas: schemas,
    }
}
