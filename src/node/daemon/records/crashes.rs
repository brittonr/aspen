//! Declared crash classes of the node runtime adapters and the unclean-run classification receipt.

/// What a crash of the node process can leave behind for one runtime adapter of this binary.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum AdapterCrashClass {
    /// The node process keeps no state and performs no effect for the adapter, so a crash leaves
    /// nothing of it pending.
    Stateless,
    /// Every effect lands in the state root, ordered as persist-then-publish, and readers verify
    /// content refs or parse the bytes, so an interrupted write is complete, absent, or refused
    /// when read. State-root writes are not individually synced: power loss can drop recent writes,
    /// which a later read then refuses rather than trusts.
    DurableLocal,
    /// The adapter can act outside the state root, or its crash outcome is not established.
    Unknown,
}

impl AdapterCrashClass {
    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Stateless => "stateless",
            Self::DurableLocal => "durable-local",
            Self::Unknown => "unknown",
        }
    }

    pub(super) fn is_recoverable(self) -> bool {
        !matches!(self, Self::Unknown)
    }
}

/// The crash class of one adapter a node runtime starts. Starting an adapter only writes its start
/// receipt; the classes describe the effects this binary performs under each adapter's name.
///
/// - `ledger`, `registry`, `chunks`, `jobs`, `control`: content-addressed or state-root-confined
///   writes from control dispatch (install, run, gate, status, shutdown) and the service loop.
/// - `storage`: addressable-actor stores in the state root, used only under native hosting.
/// - `cache`, `remote-dataspace`, `coordination`, `plugin-host`, `catalog-mcp`: the node daemon
///   performs no effect for them; coordination runs in its own unit over its own durable log.
/// - `services`: nothing without native hosting; with it, hosted services perform collaboration
///   effects outside the state root, so the class is unknown.
// r[impl molten.node.unclean_run_classification]
pub(super) fn adapter_crash_class(name: &str, is_native_hosting_selected: bool) -> AdapterCrashClass {
    match name {
        "ledger" | "registry" | "chunks" | "storage" | "jobs" | "control" => AdapterCrashClass::DurableLocal,
        "cache" | "remote-dataspace" | "coordination" | "plugin-host" | "catalog-mcp" => AdapterCrashClass::Stateless,
        "services" if !is_native_hosting_selected => AdapterCrashClass::Stateless,
        _ => AdapterCrashClass::Unknown,
    }
}

pub(super) struct ClassificationValueInput<'a> {
    pub(super) is_recovered: bool,
    pub(super) startup_receipt_ref: Option<&'a str>,
    pub(super) run_ref: Option<&'a str>,
    pub(super) classifier_binding_ref: &'a str,
    pub(super) evidence_refs: &'a [String],
    pub(super) adapters: &'a [(String, AdapterCrashClass)],
    pub(super) checks: &'a [(&'static str, bool)],
    pub(super) diagnostics: &'a [String],
}

/// `<node-unclean-run-classification-v1 ...>`: the evidence a classifier checked about a run that
/// has a startup but no clean shutdown receipt, and its decision. It is never a shutdown receipt.
// r[impl molten.node.unclean_run_classification]
pub(super) fn unclean_run_classification_value(input: &ClassificationValueInput<'_>) -> preserves::IOValue {
    crate::preserves_rail::record("node-unclean-run-classification-v1", vec![
        crate::preserves_rail::string(super::settings::NODE_UNCLEAN_RUN_CLASSIFICATION_SCHEMA),
        crate::preserves_rail::record("decision", vec![crate::preserves_rail::string(if input.is_recovered {
            "recovered-after-unclean-stop"
        } else {
            "denied-unclean-stop"
        })]),
        crate::preserves_rail::record("startup", vec![super::fields::optional_string(input.startup_receipt_ref)]),
        crate::preserves_rail::record("run", vec![super::fields::optional_string(input.run_ref)]),
        crate::preserves_rail::record("classifier", vec![crate::preserves_rail::string(input.classifier_binding_ref)]),
        crate::preserves_rail::record("evidence", vec![crate::preserves_rail::sequence(
            input.evidence_refs.iter().map(crate::preserves_rail::string).collect(),
        )]),
        crate::preserves_rail::record("adapters", vec![crate::preserves_rail::sequence(
            input
                .adapters
                .iter()
                .map(|(name, class)| {
                    crate::preserves_rail::record("adapter", vec![
                        crate::preserves_rail::string(name),
                        crate::preserves_rail::string(class.label()),
                    ])
                })
                .collect(),
        )]),
        crate::preserves_rail::record("diagnostics", vec![crate::preserves_rail::sequence(
            input.diagnostics.iter().map(crate::preserves_rail::string).collect(),
        )]),
        crate::preserves_rail::record("checks", vec![crate::preserves_rail::sequence(
            input
                .checks
                .iter()
                .map(|(name, holds)| super::stamps::receipt_check_value(name, super::stamps::pass_if(*holds)))
                .collect(),
        )]),
    ])
}
