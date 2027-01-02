fn build_source_gate_trust_schemas()
-> molten::failures::Result<std::collections::BTreeMap<String, super::super::model::EnvelopeSchemaSpec>> {
    let mantle_trust = molten::daemon_core::MantleTrust {
        schema: String::from(molten::daemon_core::MANTLE_TRUST_SCHEMA),
        host: String::from("sample"),
        molten_bin_path: String::from("/run/current-system/sw/bin/molten"),
        molten_bin_blake3: String::from(super::SAMPLE_HEX),
        fleet_tcb_ca_dir: String::from("/etc/onixos/fleet-tcb-ca-path"),
        fleet_tcb_pins_blake3: String::from(super::SAMPLE_HEX),
        ed25519_public_key: String::from(super::SAMPLE_HEX),
        signature_hex: String::from(super::SAMPLE_HEX),
    };
    let fleet_pins = molten::daemon_core::FleetTcbPinsManifest {
        schema: String::from(molten::daemon_core::FLEET_TCB_PINS_SCHEMA),
        total_dual_isa_kernels: Some(0),
        bundles: Vec::new(),
        lms_pubkey_blake3: Some(String::from(super::SAMPLE_HEX)),
    };
    let pubkeys = molten::daemon_core::TrustedSourceGatePubkeysFile {
        schema: String::from(molten::daemon_core::TRUSTED_SOURCE_GATE_PUBKEYS_SCHEMA),
        ed25519_public_keys: Vec::new(),
    };

    let mut schemas = std::collections::BTreeMap::new();
    schemas.insert(String::from("source_gate_trust_v2"), super::super::model::EnvelopeSchemaSpec {
        schema_id: String::from(molten::delegation::noble_admit::SOURCE_GATE_TRUST_ENVELOPE_SCHEMA),
        format: String::from(super::super::model::KAMACITE_PRESERVES_V2_ENVELOPE_ENCODING),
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
        super::json_env_schema(
            molten::daemon_core::MANTLE_TRUST_SCHEMA,
            &mantle_trust,
            super::Boundary("pinned-tcb-trust-root"),
        )?,
    );
    schemas.insert(
        String::from("fleet_tcb_pins"),
        super::json_env_schema(
            molten::daemon_core::FLEET_TCB_PINS_SCHEMA,
            &fleet_pins,
            super::Boundary("pinned-tcb-manifest"),
        )?,
    );
    schemas.insert(
        String::from("trusted_source_gate_pubkeys"),
        super::json_env_schema(
            molten::daemon_core::TRUSTED_SOURCE_GATE_PUBKEYS_SCHEMA,
            &pubkeys,
            super::Boundary("pinned-tcb-trust-root"),
        )?,
    );
    debug_assert_eq!(schemas.len(), 4);
    debug_assert!(schemas.contains_key("source_gate_trust_v2"));
    Ok(schemas)
}

pub(super) fn build_source_gate_trust_surface() -> molten::failures::Result<super::super::model::SurfaceContract> {
    Ok(super::super::model::SurfaceContract {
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
        envelope_encoding: String::from(super::super::model::CURRENT_JSON_ENVELOPE_ENCODING),
        non_claims: vec![String::from(
            "seal-mantle-trust emits sibling kamacite-preserves-packed-canonical-v2 aspen.source-gate-trust.v2 \
             envelopes alongside legacy-json-v1 source-gate-trust.json for node daemon compatibility; node daemon \
             (src/node/source-binding/mantle/admission.rs) and production compiled PinnedTrustRoot anchor tables \
             are NOT yet migrated off legacy-json-v1",
        )],
        envelope_schemas: build_source_gate_trust_schemas()?,
    })
}

pub(super) fn build_fabric_time_surface() -> molten::failures::Result<super::super::model::SurfaceContract> {
    let run = molten::fabric_time::run_executable(molten::fabric_time::Selection::DeterministicSimulation)?;
    let mut schemas = std::collections::BTreeMap::new();
    schemas.insert(
        String::from("profile"),
        super::preserves_record_schema(&run.simulation_profile.value, "admitted-time-profile")?,
    );
    schemas.insert(
        String::from("run_report"),
        super::preserves_record_schema(&run.report.value, "fabric-time-evidence-report")?,
    );
    if let Some(sample_event) = run.events.first() {
        schemas
            .insert(String::from("event"), super::preserves_record_schema(&sample_event.value, "causal-time-event")?);
    }

    debug_assert!(schemas.contains_key("profile"));
    debug_assert!(schemas.contains_key("run_report"));
    Ok(super::super::model::SurfaceContract {
        cli_roots: vec![String::from("molten fabric-time")],
        subcommands: vec![String::from("run-fixture"), String::from("show")],
        envelope_encoding: String::from(super::super::model::CURRENT_PRESERVES_TEXT_ENCODING),
        non_claims: vec![String::from(
            "Currently emits preserves-text-v1 records; Kamacite tasks t1 and t2 will migrate fabric-time \
             records onto kamacite-preserves-packed-canonical-v2 envelopes",
        )],
        envelope_schemas: schemas,
    })
}

fn insert_mantle_coord_gc_schemas(
    schemas: &mut std::collections::BTreeMap<String, super::super::model::EnvelopeSchemaSpec>,
) -> molten::failures::Result<()> {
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
        plan_digest_blake3: String::from(super::SAMPLE_HEX),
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
        plan_digest_blake3: String::from(super::SAMPLE_HEX),
        generation_fence: 1,
        fabric_time_ms: 0,
        evict_paths: Vec::new(),
        decision_digest_blake3: String::from(super::SAMPLE_HEX),
        active_lease_ids: Vec::new(),
        non_claims: Vec::new(),
    };
    schemas.insert(
        String::from("gc_lease"),
        super::kamacite_v2_env_schema(
            molten::mantle_coord::MANTLE_GC_LEASE_SCHEMA,
            &lease,
            super::Boundary("gc-lease-pin"),
        )?,
    );
    schemas.insert(
        String::from("gc_plan"),
        super::kamacite_v2_env_schema(
            molten::mantle_coord::MANTLE_GC_PLAN_SCHEMA,
            &plan,
            super::Boundary("gc-plan-input"),
        )?,
    );
    schemas.insert(
        String::from("gc_decision"),
        super::kamacite_v2_env_schema(
            molten::mantle_coord::MANTLE_GC_DECISION_SCHEMA,
            &decision,
            super::Boundary("fail-closed-gc-safety-decision"),
        )?,
    );
    debug_assert!(schemas.contains_key("gc_lease"));
    debug_assert!(schemas.contains_key("gc_decision"));
    Ok(())
}

fn insert_mantle_coord_fence_and_replay_schemas(
    schemas: &mut std::collections::BTreeMap<String, super::super::model::EnvelopeSchemaSpec>,
) -> molten::failures::Result<()> {
    let host_fence = crate::cli_mantle_coord::input::HostGcFenceState {
        schema: String::from(crate::cli_mantle_coord::input::HOST_GC_FENCE_SCHEMA),
        host: String::from("sample"),
        generation_fence: 1,
        last_plan_digest_blake3: String::from(super::SAMPLE_HEX),
        last_decision_digest_blake3: String::from(super::SAMPLE_HEX),
        updated_at_ms: 0,
    };
    let replay_record = molten::mantle_coord::FlakeReplayRecord {
        replay_id: String::from("sample"),
        schema: String::from(molten::mantle_coord::FLAKE_REPLAY_V1_SCHEMA),
        host: String::from("sample"),
        repo: String::from("brittonr/aspen"),
        rev: String::from("0000000000000000000000000000000000000000"),
        target: String::from("x86_64-linux"),
        bundle_blake3: String::from(super::SAMPLE_HEX),
        iroh_blob_ticket: String::from("blobaaaa"),
        fabric_time_ms: 0,
        non_claims: Vec::new(),
    };
    let replay_index = molten::mantle_coord::FlakeReplayIndex::new();
    schemas.insert(
        String::from("gc_host_fence"),
        super::kamacite_v2_env_schema(
            crate::cli_mantle_coord::input::HOST_GC_FENCE_SCHEMA,
            &host_fence,
            super::Boundary("monotonic-generation-fence"),
        )?,
    );
    schemas.insert(
        String::from("flake_replay_entry"),
        super::kamacite_v2_env_schema(
            molten::mantle_coord::FLAKE_REPLAY_V1_SCHEMA,
            &replay_record,
            super::Boundary("content-addressed-replay-index"),
        )?,
    );
    schemas.insert(
        String::from("flake_replay_index"),
        super::kamacite_v2_env_schema(
            molten::mantle_coord::FLAKE_REPLAY_INDEX_SCHEMA,
            &replay_index,
            super::Boundary("read-only-replay-index"),
        )?,
    );
    debug_assert!(schemas.contains_key("gc_host_fence"));
    debug_assert!(schemas.contains_key("flake_replay_index"));
    Ok(())
}

pub(super) fn build_mantle_coord_surface() -> molten::failures::Result<super::super::model::SurfaceContract> {
    let mut schemas = std::collections::BTreeMap::new();
    insert_mantle_coord_gc_schemas(&mut schemas)?;
    insert_mantle_coord_fence_and_replay_schemas(&mut schemas)?;
    debug_assert_eq!(schemas.len(), 6);
    debug_assert!(schemas.contains_key("gc_lease"));
    Ok(super::super::model::SurfaceContract {
        cli_roots: vec![String::from("molten mantle-coord")],
        subcommands: ["gc-plan-check", "lease-pin", "replay-list", "replay-record"]
            .into_iter()
            .map(String::from)
            .collect(),
        envelope_encoding: String::from(super::super::model::KAMACITE_PRESERVES_V2_ENVELOPE_ENCODING),
        non_claims: vec![String::from(
            "Persisted mantle-coord GC leases, host fences, GC decision receipts, and Flake-Replay entries use \
             canonical kamacite-preserves-packed-canonical-v2 vein_envelope records (.preserves); --json stdout is a \
             lossless inspection projection",
        )],
        envelope_schemas: schemas,
    })
}
