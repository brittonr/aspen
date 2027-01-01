//! Declared crash classes of the node runtime adapters and the unclean-run classification receipt.

/// What a crash of the node process can leave behind for one runtime adapter of this binary.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub(in super::super) enum AdapterCrashClass {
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
    pub(in super::super) fn label(self) -> &'static str {
        match self {
            Self::Stateless => "stateless",
            Self::DurableLocal => "durable-local",
            Self::Unknown => "unknown",
        }
    }

    pub(in super::super) fn is_recoverable(self) -> bool {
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
pub(in super::super) fn adapter_crash_class(name: &str, is_native_hosting_selected: bool) -> AdapterCrashClass {
    match name {
        "ledger" | "registry" | "chunks" | "storage" | "jobs" | "control" => AdapterCrashClass::DurableLocal,
        "cache" | "remote-dataspace" | "coordination" | "plugin-host" | "catalog-mcp" => AdapterCrashClass::Stateless,
        "services" if !is_native_hosting_selected => AdapterCrashClass::Stateless,
        _ => AdapterCrashClass::Unknown,
    }
}

pub(in super::super) struct ClassificationValueInput<'a> {
    pub(in super::super) is_recovered: bool,
    pub(in super::super) startup_receipt_ref: Option<&'a str>,
    pub(in super::super) run_ref: Option<&'a str>,
    pub(in super::super) classifier_binding_ref: &'a str,
    pub(in super::super) evidence_refs: &'a [String],
    pub(in super::super) adapters: &'a [(String, AdapterCrashClass)],
    pub(in super::super) checks: &'a [(&'static str, bool)],
    pub(in super::super) diagnostics: &'a [String],
}

/// `<node-unclean-run-classification-v1 ...>`: the evidence a classifier checked about a run that
/// has a startup but no clean shutdown receipt, and its decision. It is never a shutdown receipt.
// r[impl molten.node.unclean_run_classification]
pub(in super::super) fn unclean_run_classification_value(input: &ClassificationValueInput<'_>) -> preserves::IOValue {
    crate::codec::record("node-unclean-run-classification-v1", vec![
        crate::codec::string(super::super::vocabulary::settings::NODE_UNCLEAN_RUN_CLASSIFICATION_SCHEMA),
        crate::codec::record("decision", vec![crate::codec::string(if input.is_recovered {
            "recovered-after-unclean-stop"
        } else {
            "denied-unclean-stop"
        })]),
        crate::codec::record("startup", vec![super::super::records::fields::optional_string(
            input.startup_receipt_ref,
        )]),
        crate::codec::record("run", vec![super::super::records::fields::optional_string(input.run_ref)]),
        crate::codec::record("classifier", vec![crate::codec::string(input.classifier_binding_ref)]),
        crate::codec::record("evidence", vec![crate::codec::sequence(
            input.evidence_refs.iter().map(crate::codec::string).collect(),
        )]),
        crate::codec::record("adapters", vec![crate::codec::sequence(
            input
                .adapters
                .iter()
                .map(|(name, class)| {
                    crate::codec::record("adapter", vec![
                        crate::codec::string(name),
                        crate::codec::string(class.label()),
                    ])
                })
                .collect(),
        )]),
        crate::codec::record("diagnostics", vec![crate::codec::sequence(
            input.diagnostics.iter().map(crate::codec::string).collect(),
        )]),
        crate::codec::record("checks", vec![crate::codec::sequence(
            input
                .checks
                .iter()
                .map(|(name, holds)| {
                    super::super::stamping::stamps::receipt_check_value(
                        name,
                        super::super::stamping::stamps::pass_if(*holds),
                    )
                })
                .collect(),
        )]),
    ])
}

/// One interrupted pre-effect external intent projected strictly as `Uncertain` by `classify-v2`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UncertainExternalEffectProjection {
    pub intent_id: String,
    pub intent_ref: String,
    pub payload_ref: String,
    pub outcome: String,
}

pub(in super::super) struct ClassificationV2ValueInput<'a> {
    pub(in super::super) is_recovered: bool,
    pub(in super::super) startup_receipt_ref: Option<&'a str>,
    pub(in super::super) run_ref: Option<&'a str>,
    pub(in super::super) classifier_binding_ref: &'a str,
    pub(in super::super) evidence_refs: &'a [String],
    pub(in super::super) adapters: &'a [(String, AdapterCrashClass)],
    pub(in super::super) reconciled_intent_refs: &'a [String],
    pub(in super::super) uncertain_effects: &'a [UncertainExternalEffectProjection],
    pub(in super::super) quarantine_ref: Option<&'a str>,
    pub(in super::super) checks: &'a [(&'static str, bool)],
    pub(in super::super) diagnostics: &'a [String],
}

/// `<node-unclean-run-classification-v2 ...>`: versioned continuous-daemon WAL reconciliation
/// classification receipt. Never writes or substitutes for a shutdown receipt.
// r[impl molten.node.unclean_run_classification_v2]
pub(in super::super) fn unclean_run_classification_v2_value(
    input: &ClassificationV2ValueInput<'_>,
) -> preserves::IOValue {
    crate::codec::record("node-unclean-run-classification-v2", vec![
        crate::codec::string(super::super::vocabulary::settings::NODE_UNCLEAN_RUN_CLASSIFICATION_SCHEMA_V2),
        crate::codec::record("decision", vec![crate::codec::string(if input.is_recovered {
            "recovered-after-unclean-stop"
        } else {
            "quarantined-unclean-stop"
        })]),
        crate::codec::record("startup", vec![super::super::records::fields::optional_string(
            input.startup_receipt_ref,
        )]),
        crate::codec::record("run", vec![super::super::records::fields::optional_string(input.run_ref)]),
        crate::codec::record("classifier", vec![crate::codec::string(input.classifier_binding_ref)]),
        crate::codec::record("evidence", vec![crate::codec::sequence(
            input.evidence_refs.iter().map(crate::codec::string).collect(),
        )]),
        crate::codec::record("adapters", vec![crate::codec::sequence(
            input
                .adapters
                .iter()
                .map(|(name, class)| {
                    crate::codec::record("adapter", vec![
                        crate::codec::string(name),
                        crate::codec::string(class.label()),
                    ])
                })
                .collect(),
        )]),
        crate::codec::record("reconciled-intents", vec![crate::codec::sequence(
            input.reconciled_intent_refs.iter().map(crate::codec::string).collect(),
        )]),
        crate::codec::record("uncertain-effects", vec![crate::codec::sequence(
            input
                .uncertain_effects
                .iter()
                .map(|effect| {
                    crate::codec::record("uncertain-effect", vec![
                        crate::codec::string(&effect.intent_id),
                        crate::codec::string(&effect.intent_ref),
                        crate::codec::string(&effect.payload_ref),
                        crate::codec::string(&effect.outcome),
                    ])
                })
                .collect(),
        )]),
        crate::codec::record("quarantine", vec![super::super::records::fields::optional_string(input.quarantine_ref)]),
        crate::codec::record("diagnostics", vec![crate::codec::sequence(
            input.diagnostics.iter().map(crate::codec::string).collect(),
        )]),
        crate::codec::record("checks", vec![crate::codec::sequence(
            input
                .checks
                .iter()
                .map(|(name, holds)| {
                    super::super::stamping::stamps::receipt_check_value(
                        name,
                        super::super::stamping::stamps::pass_if(*holds),
                    )
                })
                .collect(),
        )]),
    ])
}
