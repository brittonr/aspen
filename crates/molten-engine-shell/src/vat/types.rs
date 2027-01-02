use super::*;

pub(super) const RUNTIME_VAT_AMBIENT_AUTHORITY_FIXTURE_SCHEMA: &str =
    molten_preserves_shell::RUNTIME_VAT_AMBIENT_AUTHORITY_FIXTURE_SCHEMA;
pub(super) const RUNTIME_VAT_AUTHORITY_GRAPH_FIXTURE_SCHEMA: &str =
    molten_preserves_shell::RUNTIME_VAT_AUTHORITY_GRAPH_FIXTURE_SCHEMA;
pub(super) const RUNTIME_VAT_DISTRIBUTED_REF_FIXTURE_SCHEMA: &str =
    molten_preserves_shell::RUNTIME_VAT_DISTRIBUTED_REF_FIXTURE_SCHEMA;
pub(super) const RUNTIME_VAT_FIXTURE_RUN_SCHEMA: &str = molten_preserves_shell::RUNTIME_VAT_FIXTURE_RUN_SCHEMA;
pub(super) const RUNTIME_VAT_OBJECT_REF_SCHEMA: &str = molten_preserves_shell::RUNTIME_VAT_OBJECT_REF_SCHEMA;
pub(super) const RUNTIME_VAT_OBJECT_UPGRADE_RECIPE_SCHEMA: &str =
    molten_preserves_shell::RUNTIME_VAT_OBJECT_UPGRADE_RECIPE_SCHEMA;
pub(super) const RUNTIME_VAT_PORTABLE_STORAGE_FIXTURE_SCHEMA: &str =
    molten_preserves_shell::RUNTIME_VAT_PORTABLE_STORAGE_FIXTURE_SCHEMA;
pub(super) const RUNTIME_VAT_PROMISE_FIXTURE_SCHEMA: &str = molten_preserves_shell::RUNTIME_VAT_PROMISE_FIXTURE_SCHEMA;
pub(super) const RUNTIME_VAT_REPLAY_FIXTURE_SCHEMA: &str = molten_preserves_shell::RUNTIME_VAT_REPLAY_FIXTURE_SCHEMA;
pub(super) const RUNTIME_VAT_RESTORE_RECEIPT_SCHEMA: &str = molten_preserves_shell::RUNTIME_VAT_RESTORE_RECEIPT_SCHEMA;
pub(super) const RUNTIME_VAT_RIGHTS_FIXTURE_SCHEMA: &str = molten_preserves_shell::RUNTIME_VAT_RIGHTS_FIXTURE_SCHEMA;
pub(super) const RUNTIME_VAT_SNAPSHOT_SCHEMA: &str = molten_preserves_shell::RUNTIME_VAT_SNAPSHOT_SCHEMA;
pub(super) const RUNTIME_VAT_TIME_TRAVEL_FIXTURE_SCHEMA: &str =
    molten_preserves_shell::RUNTIME_VAT_TIME_TRAVEL_FIXTURE_SCHEMA;

pub(super) fn canonical_hash(value: &IoValue) -> Result<String> {
    molten_preserves_shell::canonical_hash(value)
}

pub(super) fn record(label: &'static str, fields: Vec<IoValue>) -> IoValue {
    molten_preserves_shell::record(label, fields)
}

pub(super) fn sequence(values: Vec<IoValue>) -> IoValue {
    molten_preserves_shell::sequence(values)
}

pub(super) fn string(value: impl AsRef<str>) -> IoValue {
    molten_preserves_shell::string(value)
}

#[cfg(test)]
pub(super) fn to_text(value: &IoValue) -> Result<String> {
    molten_preserves_shell::to_text(value)
}

pub(super) const LOCAL_VAT_ID: &str = "vat:fixture:local";
pub(super) const REMOTE_VAT_ID: &str = "vat:fixture:remote";
pub(super) const ROOT_OBJECT_ID: &str = "object:root";
pub(super) const HELPER_OBJECT_ID: &str = "object:helper";
pub(super) const SPAWNED_OBJECT_ID: &str = "object:spawned";
pub(super) const FAR_OBJECT_ID: &str = "object:remote";
pub(super) const PROXY_OBJECT_ID: &str = "object:proxy";
pub(super) const PIPELINE_MAX_QUEUE: u64 = 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum VatReferenceKind {
    Near,
    Far,
    Proxy,
}

impl VatReferenceKind {
    fn as_str(self) -> &'static str {
        match self {
            Self::Near => "near",
            Self::Far => "far",
            Self::Proxy => "proxy",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VatObjectRef {
    pub vat_id: String,
    pub object_id: String,
    pub kind: VatReferenceKind,
    pub authority_refs: Vec<String>,
}

impl VatObjectRef {
    pub fn new(
        vat_id: impl Into<String>,
        object_id: impl Into<String>,
        kind: VatReferenceKind,
        authority_refs: Vec<String>,
    ) -> Self {
        let mut sorted_authority_refs = authority_refs;
        sorted_authority_refs.sort();
        sorted_authority_refs.dedup();
        Self {
            vat_id: vat_id.into(),
            object_id: object_id.into(),
            kind,
            authority_refs: sorted_authority_refs,
        }
    }

    pub fn value(&self) -> IoValue {
        record("vat-object-ref-v1", vec![
            string(RUNTIME_VAT_OBJECT_REF_SCHEMA),
            string(&self.vat_id),
            string(&self.object_id),
            string(self.kind.as_str()),
            sequence(self.authority_refs.iter().map(string).collect()),
        ])
    }

    pub fn object_ref(&self) -> Result<String> {
        canonical_hash(&self.value())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VatCallEvidence {
    pub name: String,
    pub receipt: crate::RuntimePredicateReceipt,
}

impl VatCallEvidence {
    pub(super) fn value(&self) -> IoValue {
        record("vat-call-evidence-v1", vec![
            string(&self.name),
            record("receipt-ref", vec![string(&self.receipt.receipt_ref)]),
        ])
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VatFixtureRun {
    pub value: IoValue,
    pub run_ref: String,
    pub receipts: Vec<crate::RuntimePredicateReceipt>,
    pub diagnostics: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VatSnapshotFixture {
    pub value: IoValue,
    pub snapshot_ref: String,
    pub fixture_ref: String,
    pub receipts: Vec<crate::RuntimePredicateReceipt>,
    pub diagnostics: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VatRestoreFixture {
    pub value: IoValue,
    pub fixture_ref: String,
    pub receipts: Vec<IoValue>,
    pub diagnostics: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VatPromiseFixture {
    pub value: IoValue,
    pub fixture_ref: String,
    pub receipts: Vec<crate::RuntimePredicateReceipt>,
    pub diagnostics: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VatAmbientAuthorityFixture {
    pub value: IoValue,
    pub fixture_ref: String,
    pub receipts: Vec<crate::RuntimePredicateReceipt>,
    pub diagnostics: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VatRightsFixture {
    pub value: IoValue,
    pub fixture_ref: String,
    pub receipts: Vec<crate::RuntimePredicateReceipt>,
    pub diagnostics: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VatDistributedRefFixture {
    pub value: IoValue,
    pub fixture_ref: String,
    pub receipts: Vec<crate::RuntimePredicateReceipt>,
    pub diagnostics: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VatDebugFixture {
    pub value: IoValue,
    pub fixture_ref: String,
    pub receipts: Vec<IoValue>,
    pub diagnostics: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VatReplayFixture {
    pub value: IoValue,
    pub fixture_ref: String,
    pub receipts: Vec<IoValue>,
    pub diagnostics: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct VatReplayRun {
    pub(super) value: IoValue,
    pub(super) run_ref: String,
    pub(super) trace_ref: String,
    pub(super) effect_request_ref: String,
    pub(super) effect_response_ref: String,
    pub(super) random_request_ref: String,
    pub(super) random_response_ref: String,
    pub(super) policy_decision_ref: String,
    pub(super) final_state_hash: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub(super) enum VatReplayDivergenceKind {
    None,
    Input,
    EffectRequest,
    EffectResponse,
    PolicyDecision,
    StateHash,
}

impl VatReplayDivergenceKind {
    pub(super) fn as_str(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Input => "input",
            Self::EffectRequest => "effect-request",
            Self::EffectResponse => "effect-response",
            Self::PolicyDecision => "policy-decision",
            Self::StateHash => "state-hash",
        }
    }
}

pub(super) struct FixtureObjects {
    pub(super) root: VatObjectRef,
    pub(super) helper: VatObjectRef,
    pub(super) spawned: VatObjectRef,
    pub(super) far: VatObjectRef,
    pub(super) proxy: VatObjectRef,
    pub(super) root_ref: String,
    pub(super) helper_ref: String,
    pub(super) spawned_ref: String,
    pub(super) far_ref: String,
    pub(super) proxy_ref: String,
}

impl FixtureObjects {
    pub(super) fn object_values(&self) -> Vec<IoValue> {
        [&self.root, &self.helper, &self.spawned, &self.far, &self.proxy]
            .iter()
            .map(|object| object.value())
            .collect()
    }
}

pub(super) fn fixture_objects() -> Result<FixtureObjects> {
    let root = VatObjectRef::new(LOCAL_VAT_ID, ROOT_OBJECT_ID, VatReferenceKind::Near, Vec::new());
    let helper = VatObjectRef::new(LOCAL_VAT_ID, HELPER_OBJECT_ID, VatReferenceKind::Near, vec![root.object_ref()?]);
    let spawned =
        VatObjectRef::new(LOCAL_VAT_ID, SPAWNED_OBJECT_ID, VatReferenceKind::Near, vec![helper.object_ref()?]);
    let far = VatObjectRef::new(REMOTE_VAT_ID, FAR_OBJECT_ID, VatReferenceKind::Far, Vec::new());
    let proxy = VatObjectRef::new(LOCAL_VAT_ID, PROXY_OBJECT_ID, VatReferenceKind::Proxy, vec![helper.object_ref()?]);

    let root_ref = root.object_ref()?;
    let helper_ref = helper.object_ref()?;
    debug_assert_ne!(root_ref, helper_ref);
    debug_assert!(!root_ref.is_empty());
    Ok(FixtureObjects {
        root_ref,
        helper_ref,
        spawned_ref: spawned.object_ref()?,
        far_ref: far.object_ref()?,
        proxy_ref: proxy.object_ref()?,
        root,
        helper,
        spawned,
        far,
        proxy,
    })
}
