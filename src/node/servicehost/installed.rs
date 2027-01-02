//! Retained native service-host ownership for the actual node daemon lifetime.

mod actor;

pub struct Owner {
    host: crate::node_service_hosting::Host<
        super::authority::Current<crate::fabric_time::LiveClockAdapter>,
        super::runtime::Native,
    >,
    files: Vec<crate::node_state::Executable>,
    directories: Vec<crate::node_state::Workspace>,
    ready: preserves::IOValue,
    bundle_ref: String,
    groups: std::collections::BTreeMap<String, crate::system_extension::RecoveryGroupDeclaration>,
    observers: std::collections::BTreeMap<String, super::effects::Observer>,
}

impl Owner {
    /// An absent selector means hosting was not selected, not successful hosting.
    /// The caller must retain the returned owner across its complete daemon loop.
    pub fn open_after_source_admission(
        root: &crate::node_state::DirectoryRoot,
        gate: &crate::kernel::ValidatedNodeSourceGate,
    ) -> crate::failures::Result<Option<Self>> {
        let selector = crate::node_state::RelativePath::parse("service-host-startup")?;
        if !root.try_exists(&selector)? {
            return Ok(None);
        }
        let bytes = root.read(&selector, 16_384)?;
        let value = crate::codec::strict_canonical_decode(&bytes)?.value;
        let fields = crate::codec::simple_record_fields(&value, "node-service-host-startup-v1", 2)?;
        let bundle_path = crate::codec::required_string_field(&fields[0], "startup admission bundle locator")?;
        let logical_tick = fields[1]
            .as_u64()
            .ok_or_else(|| super::invalid("startup logical tick requires u64"))?
            .map_err(|_| super::invalid("startup logical tick exceeds u64"))?;
        Self::open(root, gate, &bundle_path, logical_tick).map(Some)
    }

    fn open(
        root: &crate::node_state::DirectoryRoot,
        gate: &crate::kernel::ValidatedNodeSourceGate,
        bundle_path: &str,
        logical_tick: u64,
    ) -> crate::failures::Result<Self> {
        Self::open_with_signing(root, gate, bundle_path, logical_tick, None)
    }

    /// Prepare each exact protected startup request through the supplied credential transport.
    /// Current still validates every grant, policy, revocation, signature and replay boundary.
    /// Omitting a credential or refusing a request fails closed; this never falls back to
    /// admission.
    pub fn open_interactive(
        root: &crate::node_state::DirectoryRoot,
        gate: &crate::kernel::ValidatedNodeSourceGate,
        bundle_path: &str,
        logical_tick: u64,
        signing: &mut dyn crate::addressable_actor::native::SigningPort,
    ) -> crate::failures::Result<Self> {
        Self::open_with_signing(root, gate, bundle_path, logical_tick, Some(signing))
    }

    fn open_with_signing(
        root: &crate::node_state::DirectoryRoot,
        gate: &crate::kernel::ValidatedNodeSourceGate,
        bundle_path: &str,
        logical_tick: u64,
        mut signing: Option<&mut dyn crate::addressable_actor::native::SigningPort>,
    ) -> crate::failures::Result<Self> {
        let bytes =
            root.read(&crate::node_state::RelativePath::parse(bundle_path)?, super::codec::MAX_BUNDLE_BYTES as u64)?;
        let bundle_ref = crate::codec::content_ref_from_bytes(&bytes);
        let bundle = super::codec::decode(&bytes, &bundle_ref)?;
        let clock = crate::world_witness::live_clock()?;
        let mut authority = super::authority::Current::open(root, &bundle_ref, clock)?;
        let load = super::command::load_request(
            super::command::LoadRequestInput {
                bundle_ref: &bundle_ref,
                source_validation_ref: gate.validation_ref(),
            },
            logical_tick,
        )?;
        if let Some(signing) = signing.as_deref_mut() {
            signing.prepare(&load)?;
        }
        crate::node_service_hosting::AuthorityPort::admit(&mut authority, &load)?;
        let mut materialized = super::runtime::materialize(root, bundle, gate)?;
        let mut observers = std::collections::BTreeMap::new();
        if let Some(signing) = signing.as_deref_mut() {
            let selector = crate::node_state::RelativePath::parse(super::effects::config::SELECTOR)?;
            if root.try_exists(&selector)? {
                let bytes = root.read(&selector, super::effects::config::MAX_CONFIG_BYTES as u64)?;
                let reference = crate::codec::content_ref_from_bytes(&bytes);
                super::effects::config::decode(&bytes, &reference)?;
                signing.prepare(&super::effects::authority::install_request(
                    super::effects::authority::InstallRefs {
                        bundle_ref: &bundle_ref,
                        config_ref: &reference,
                        source_ref: gate.validation_ref(),
                    },
                    logical_tick,
                )?)?;
            }
        }
        super::effects::install(super::effects::InstallInput {
            root,
            bundle_ref: &bundle_ref,
            gate,
            logical_tick,
            runtime: &mut materialized.runtime,
            observers: Some(&mut observers),
        })?;
        let mut host = crate::node_service_hosting::Host::open(root, authority, materialized.runtime)?;
        if let Some(signing) = signing {
            signing.prepare(&host.preview(crate::node_service_hosting::preview::Input::Status, logical_tick)?)?;
        }
        let status = host.status(logical_tick)?;
        let ready = crate::codec::record("node-service-host-ready-v1", vec![
            crate::codec::string(&bundle_ref),
            crate::codec::string(gate.validation_ref()),
            crate::codec::u64_value(logical_tick),
            status,
        ]);
        debug_assert!(!bundle_ref.is_empty());
        debug_assert!(ready.is_record());
        Ok(Self {
            host,
            files: materialized.files,
            directories: materialized.directories,
            ready,
            bundle_ref,
            groups: materialized.groups,
            observers,
        })
    }

    /// This observation was produced only after current status authorization.
    /// A caller may publish it as the daemon's hosting readiness observation.
    pub fn ready(&self) -> &preserves::IOValue {
        &self.ready
    }

    /// A fresh observation requires fresh exact current-operation authority.
    pub fn status(&mut self, logical_tick: u64) -> crate::failures::Result<preserves::IOValue> {
        self.host.status(logical_tick)
    }

    /// Pure exact current request for the independent signing producer.
    pub fn preview(
        &self,
        operation: &super::operation::Invocation,
        logical_tick: u64,
    ) -> crate::failures::Result<crate::node_service_hosting::OperationRequest> {
        self.host.preview(super::command::hosting_input(operation, &self.groups)?, logical_tick)
    }

    /// Project metadata-only authority for an independent current operator signer.
    pub fn preview_scope(
        &self,
        service: &str,
        read: &crate::collaboration_scope::RequestRef,
        logical_tick: u64,
    ) -> crate::failures::Result<crate::node_service_hosting::OperationRequest> {
        let observer = self.observers.get(service).ok_or_else(|| super::invalid("scope observer unavailable"))?;
        let actual = self.host.active_instance(service, logical_tick)?;
        if actual.manifest_ref != observer.manifest_ref || actual.lifecycle.generation.get() != observer.generation {
            return Err(super::invalid("scope effect runtime is stale, uncertain, or bound to another native service"));
        }
        let input_ref =
            crate::codec::canonical_hash(&crate::codec::record("node-service-host-scope-observation-input-v1", vec![
                crate::codec::string(service),
                crate::codec::string(&observer.config_ref),
                crate::codec::string(&observer.binding_ref),
                crate::codec::string(&actual.instance_id),
                crate::codec::u64_value(actual.lifecycle.generation.get()),
                crate::codec::u64_value(actual.lifecycle.incarnation.get()),
                crate::codec::string(read.as_str()),
            ]))?;
        debug_assert_eq!(actual.manifest_ref, observer.manifest_ref);
        debug_assert!(!input_ref.is_empty());
        self.host.request(
            crate::node_service_hosting::OperationSpec {
                operation: "scope-observe",
                subject: service,
                input_ref: &input_ref,
            },
            logical_tick,
        )
    }

    /// Observe the retained quorum without granting effect or CurrentState authority.
    pub fn observe_scope(
        &mut self,
        service: &str,
        read: &crate::collaboration_scope::RequestRef,
        logical_tick: u64,
    ) -> crate::failures::Result<preserves::IOValue> {
        let request = self.preview_scope(service, read, logical_tick)?;
        let admission = self.host.admit(
            crate::node_service_hosting::OperationSpec {
                operation: "scope-observe",
                subject: service,
                input_ref: &request.input_ref,
            },
            logical_tick,
        )?;
        let observer = self.observers.get(service).ok_or_else(|| super::invalid("scope observer unavailable"))?;
        let observation = observer.client.observe(read.clone())?;
        let outcome = crate::codec::record("node-service-host-scope-observed-v1", vec![
            crate::codec::string(service),
            crate::codec::string(read.as_str()),
            crate::codec::string(&observer.config_ref),
            crate::codec::string(admission),
            observation.value(),
        ]);
        debug_assert!(!request.input_ref.is_empty());
        debug_assert!(outcome.is_record());
        Ok(crate::codec::record("node-service-host-receipt-v1", vec![
            crate::codec::string(&request.operation),
            crate::codec::string(&self.bundle_ref),
            crate::codec::u64_value(logical_tick),
            crate::codec::string(super::authority::request_ref(&self.bundle_ref, &request)?),
            outcome,
        ]))
    }

    /// Execute against the already retained actual native/scope runtimes.
    /// Every operation still passes the owning Host's exact current authority.
    // r[impl molten.system_extension.native_effect_consumer]
    pub fn execute(
        &mut self,
        operation: super::operation::Invocation,
        logical_tick: u64,
    ) -> crate::failures::Result<preserves::IOValue> {
        let request = self.preview(&operation, logical_tick)?;
        let outcome = super::command::execute(&mut self.host, operation, &self.groups, logical_tick)?;
        Ok(crate::codec::record("node-service-host-receipt-v1", vec![
            crate::codec::string(&request.operation),
            crate::codec::string(&self.bundle_ref),
            crate::codec::u64_value(logical_tick),
            crate::codec::string(super::authority::request_ref(&self.bundle_ref, &request)?),
            outcome,
        ]))
    }

    /// Bounded canonical operation boundary for an admitted daemon/application caller.
    pub fn execute_packed(
        &mut self,
        command: &str,
        bytes: &[u8],
        logical_tick: u64,
    ) -> crate::failures::Result<preserves::IOValue> {
        self.execute(super::operation::decode(bytes, command, logical_tick)?, logical_tick)
    }

    /// Explicitly release host/journal locks before measured execution handles.
    pub fn close(self) {
        drop(self.host);
        drop(self.files);
        drop(self.directories);
    }
}
