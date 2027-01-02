#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
#[octet::sealed_enum]
pub enum RuntimeHostcall {
    Send,
    Subscribe,
    BlobGet,
    BlobPut,
}

impl RuntimeHostcall {
    pub fn capability_name(self) -> &'static str {
        match self {
            Self::Send => "hostcall:send",
            Self::Subscribe => "hostcall:subscribe",
            Self::BlobGet => "hostcall:blob-get",
            Self::BlobPut => "hostcall:blob-put",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct HostcallAdmission {
    pub hostcall: RuntimeHostcall,
    pub envelope_ref: String,
    pub capability: String,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct WasiCapabilityProfile {
    pub filesystem: bool,
    pub clock: bool,
    pub environment: bool,
    pub sockets: bool,
}

impl WasiCapabilityProfile {
    pub fn deny_all() -> Self {
        Self {
            filesystem: false,
            clock: false,
            environment: false,
            sockets: false,
        }
    }

    pub fn admits_no_ambient_access(&self) -> bool {
        !self.filesystem && !self.clock && !self.environment && !self.sockets
    }
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ComponentInspection {
    pub imports: Vec<String>,
    pub admitted: bool,
    pub diagnostics: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct SteelOrchestrationRecord {
    pub script_ref: String,
    pub operation: String,
    pub envelope_ref: String,
}

pub fn admit_hostcall(
    envelope: &super::Envelope,
    hostcall: RuntimeHostcall,
) -> std::result::Result<HostcallAdmission, super::RuntimeBoundaryError> {
    let required = hostcall.capability_name();
    let has_capability = envelope.capabilities.iter().any(|capability| capability.as_str() == required);
    if !has_capability {
        return Err(super::RuntimeBoundaryError::denied_operation(
            "wasmtime-hostcall",
            format!("missing capability {required}"),
        ));
    }
    Ok(HostcallAdmission {
        hostcall,
        envelope_ref: envelope.canonical_hash(),
        capability: required.to_string(),
    })
}

pub fn inspect_component_imports(imports: &[String], allowed: &[RuntimeHostcall]) -> ComponentInspection {
    let allowed_names: Vec<&str> = allowed.iter().map(|hostcall| hostcall.capability_name()).collect();
    let mut diagnostics = Vec::with_capacity(imports.len());
    for import in imports {
        if !allowed_names.contains(&import.as_str()) {
            diagnostics.push(format!("unsupported component import {import}"));
        }
    }
    ComponentInspection {
        imports: imports.to_vec(),
        admitted: diagnostics.is_empty(),
        diagnostics,
    }
}

pub fn steel_orchestration_record(
    script_ref: impl Into<String>,
    operation: impl Into<String>,
    envelope: &super::Envelope,
) -> SteelOrchestrationRecord {
    SteelOrchestrationRecord {
        script_ref: script_ref.into(),
        operation: operation.into(),
        envelope_ref: envelope.canonical_hash(),
    }
}

impl SteelOrchestrationRecord {
    pub const V2_SCHEMA: &'static str = "aspen.steel.orchestration.v2";
    pub const V2_DOMAIN: &'static str = "aspen.steel.envelope.v2";

    /// Parses Preserves text and seals it inside a canonical
    /// `kamacite-preserves-packed-canonical-v2` `vein_envelope` via `molten-preserves-core`.
    // r[impl molten.preserves.steel_rust_nickel_blake3_parity]
    pub fn seal_kamacite_v2_preserves_text(
        schema_id: &str,
        domain_tag: &str,
        preserves_text: &str,
    ) -> std::result::Result<molten_preserves_shell::kamacite_v2::IoVeinEnvelope, super::RuntimeBoundaryError> {
        let payload = molten_preserves_shell::parse_text(preserves_text)
            .map_err(|error| super::RuntimeBoundaryError::invalid_input("kamacite-v2-parse", error.to_string()))?;
        molten_preserves_shell::kamacite_v2::seal_iovalue_vein_envelope(
            molten_preserves_shell::kamacite_v2::EnvelopeScope { schema_id, domain_tag },
            &payload,
        )
        .map_err(|error| super::RuntimeBoundaryError::invalid_input("kamacite-v2-seal", error.to_string()))
    }

    /// Strictly decodes and verifies a canonical `kamacite-preserves-packed-canonical-v2`
    /// `vein_envelope` requiring exact `expected_schema` and `expected_domain` matches.
    // r[impl molten.preserves.steel_rust_nickel_blake3_parity]
    pub fn decode_kamacite_v2_envelope_bytes(
        bytes: &[u8],
        expected_schema: &str,
        expected_domain: &str,
    ) -> std::result::Result<molten_preserves_shell::kamacite_v2::IoVeinEnvelope, super::RuntimeBoundaryError> {
        molten_preserves_shell::kamacite_v2::decode_iovalue_vein_envelope_for_schema(
            bytes,
            molten_preserves_shell::kamacite_v2::EnvelopeScope {
                schema_id: expected_schema,
                domain_tag: expected_domain,
            },
        )
        .map_err(|error| super::RuntimeBoundaryError::invalid_input("kamacite-v2-decode", error.to_string()))
    }

    /// Seals this Steel orchestration record into a canonical
    /// `kamacite-preserves-packed-canonical-v2` `vein_envelope` bound to canonical Preserves bytes.
    // r[impl molten.preserves.steel_rust_nickel_blake3_parity]
    pub fn seal_kamacite_v2_envelope(
        &self,
    ) -> std::result::Result<molten_preserves_shell::kamacite_v2::IoVeinEnvelope, super::RuntimeBoundaryError> {
        let payload = molten_preserves_shell::record("steel-orchestration-v2", vec![
            molten_preserves_shell::string(&self.script_ref),
            molten_preserves_shell::string(&self.operation),
            molten_preserves_shell::string(&self.envelope_ref),
        ]);
        let scope = molten_preserves_shell::kamacite_v2::EnvelopeScope {
            schema_id: Self::V2_SCHEMA,
            domain_tag: Self::V2_DOMAIN,
        };
        molten_preserves_shell::kamacite_v2::seal_iovalue_vein_envelope(scope, &payload)
            .map_err(|error| super::RuntimeBoundaryError::invalid_input("steel-orchestration-v2", error.to_string()))
    }
}

pub fn hostcall_capability(
    value: RuntimeHostcall,
) -> std::result::Result<super::Capability, super::RuntimeBoundaryError> {
    super::Capability::parse(value.capability_name())
        .map_err(|error| super::RuntimeBoundaryError::invalid_input("hostcall-capability", error.shell_display()))
}

#[cfg(test)]
mod tests {
    fn envelope_with_caps(caps: Vec<crate::Capability>) -> crate::Envelope {
        crate::Envelope::new(crate::EnvelopeInput {
            sender: crate::ActorId::parse("actor:wasm").expect("sender"),
            subject: crate::RuntimeValue::string("service.ready"),
            body: crate::RuntimeValue::string("ready"),
            blob_refs: vec![
                crate::ContentRef::parse(&molten_preserves_shell::content_ref_from_bytes(b"blob")).expect("blob"),
            ],
            capabilities: caps,
            evidence_refs: vec![
                crate::EvidenceRef::parse(molten_preserves_shell::content_ref_from_bytes(b"evidence"))
                    .expect("evidence"),
            ],
        })
        .expect("envelope")
    }

    #[test]
    fn wasmtime_hostcall_requires_matching_capability() {
        let envelope =
            envelope_with_caps(vec![super::hostcall_capability(super::RuntimeHostcall::Send).expect("hostcall cap")]);
        let admission = super::admit_hostcall(&envelope, super::RuntimeHostcall::Send).expect("send admitted");
        assert_eq!(admission.capability, "hostcall:send");

        let error = super::admit_hostcall(&envelope, super::RuntimeHostcall::BlobGet).expect_err("blob get denied");
        assert_eq!(error.category(), crate::RuntimeErrorCategory::DeniedOperation);
    }

    #[test]
    fn wasi_profile_denies_ambient_access_by_default() {
        let profile = super::WasiCapabilityProfile::deny_all();
        assert!(profile.admits_no_ambient_access());
    }

    #[test]
    fn component_inspection_rejects_unadmitted_import() {
        let imports = vec!["hostcall:send".to_string(), "hostcall:socket".to_string()];
        let inspection = super::inspect_component_imports(&imports, &[super::RuntimeHostcall::Send]);
        assert!(!inspection.admitted);
        assert!(inspection.diagnostics[0].contains("hostcall:socket"));
    }

    #[test]
    fn steel_orchestration_binds_script_operation_and_envelope() {
        let envelope = envelope_with_caps(vec![
            super::hostcall_capability(super::RuntimeHostcall::Subscribe).expect("hostcall cap"),
        ]);
        let record = super::steel_orchestration_record(
            molten_preserves_shell::content_ref_from_bytes(b"script"),
            "spawn-inspect",
            &envelope,
        );
        assert_eq!(record.operation, "spawn-inspect");
        assert_eq!(record.envelope_ref, envelope.canonical_hash());
    }

    // r[verify molten.preserves.steel_rust_nickel_blake3_parity]
    #[test]
    fn kamacite_v2_bridge_matches_core_bytes_and_fails_closed_on_tamper() {
        let envelope = envelope_with_caps(vec![
            super::hostcall_capability(super::RuntimeHostcall::Subscribe).expect("hostcall cap"),
        ]);
        let script_ref = molten_preserves_shell::content_ref_from_bytes(b"steel-actor-script");
        let record = super::steel_orchestration_record(script_ref.clone(), "spawn-inspect", &envelope);
        let sealed = record.seal_kamacite_v2_envelope().expect("seal orchestration v2 envelope");

        let core_payload = molten_preserves_core::model::PackedValue::symbol_record("steel-orchestration-v2", vec![
            molten_preserves_core::model::PackedValue::string(&script_ref),
            molten_preserves_core::model::PackedValue::string("spawn-inspect"),
            molten_preserves_core::model::PackedValue::string(&envelope.canonical_hash()),
        ]);
        let core_env = molten_preserves_core::kamacite_v2::VeinEnvelope::seal(
            molten_preserves_core::kamacite_v2::EnvelopeScope {
                schema_id: super::SteelOrchestrationRecord::V2_SCHEMA,
                domain_tag: super::SteelOrchestrationRecord::V2_DOMAIN,
            },
            core_payload,
        )
        .expect("core seal");

        assert_eq!(sealed.canonical_bytes, core_env.canonical_bytes());
        assert_eq!(sealed.payload_digest, *core_env.payload_digest());
        assert_eq!(sealed.envelope_digest, *core_env.envelope_digest());

        // Dictionary keys in unsorted Preserves text canonicalize identically to core PackedDictionary.
        let from_text = super::SteelOrchestrationRecord::seal_kamacite_v2_preserves_text(
            "aspen.kamacite.corpus.v2",
            "aspen.kamacite.domain.v2",
            r#"<world-receipt "aspen.world.receipt.v2" {zeta: 2, alpha: "canonical"} #t>"#,
        )
        .expect("seal from preserves text");
        let decoded = super::SteelOrchestrationRecord::decode_kamacite_v2_envelope_bytes(
            &from_text.canonical_bytes,
            "aspen.kamacite.corpus.v2",
            "aspen.kamacite.domain.v2",
        )
        .expect("decode canonical");
        assert_eq!(decoded.canonical_bytes, from_text.canonical_bytes);
        assert_eq!(decoded.envelope_digest, from_text.envelope_digest);

        // Trailing garbage byte and schema mismatch fail closed.
        let mut with_trailing = from_text.canonical_bytes.clone();
        with_trailing.push(0x00);
        assert!(
            super::SteelOrchestrationRecord::decode_kamacite_v2_envelope_bytes(
                &with_trailing,
                "aspen.kamacite.corpus.v2",
                "aspen.kamacite.domain.v2",
            )
            .is_err()
        );
        assert!(
            super::SteelOrchestrationRecord::decode_kamacite_v2_envelope_bytes(
                &from_text.canonical_bytes,
                "aspen.wrong.schema",
                "aspen.kamacite.domain.v2",
            )
            .is_err()
        );
    }
}
