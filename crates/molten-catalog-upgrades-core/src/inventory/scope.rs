//! Catalog operation inputs, visibility, filters, and filter matching.

use alloc::collections::*;

use molten_preserves_core::build::*;
use molten_preserves_core::model::*;

use crate::failure::*;
use crate::inventory::fields::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct VisibilityInput {
    pub policy_refs: Vec<String>,
    pub capability_refs: Vec<String>,
    pub hidden_refs: Vec<String>,
    pub redaction_profile_ref: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum Filter {
    Ref(String),
    ArtifactKind(String),
    LedgerKind(String),
    SchemaRef(String),
    StructuralFingerprint(String),
    EffectRef(String),
    PolicyRef(String),
    CapabilityRef(String),
    EvidenceRef(String),
    DependencyRef(String),
    DependentRef(String),
    ReceiptOperation(String),
    ReceiptDecision(String),
    TranscriptStatus(String),
    UpgradeStatus(String),
    Text(String),
}

mod requests {
    #[cfg(not(test))]
    #[allow(unused_imports)]
    use crate::prelude::*;

    type Filter = super::Filter;
    type VisibilityInput = super::VisibilityInput;

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct ListInput {
        pub kind: Option<String>,
        pub visibility: VisibilityInput,
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct SearchInput {
        pub root_refs: Vec<String>,
        pub include_dependencies: bool,
        pub include_dependents: bool,
        pub filters: Vec<Filter>,
        pub visibility: VisibilityInput,
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct ViewInput {
        pub reference: String,
        pub include_payload: bool,
        pub redacted: bool,
        pub visibility: VisibilityInput,
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct GraphInput {
        pub reference: String,
        pub transitive: bool,
        pub visibility: VisibilityInput,
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct ShortIdInput {
        pub prefix: String,
        pub min_chars: usize,
        pub visibility: VisibilityInput,
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct ChunkStoreInput {
        pub visibility: VisibilityInput,
    }
}

pub use self::requests::*;

impl Filter {
    /// The filter's wire kind and value.
    pub fn parts(&self) -> (&'static str, &str) {
        match self {
            Self::Ref(value) => ("ref", value.as_str()),
            Self::ArtifactKind(value) => ("artifact-kind", value.as_str()),
            Self::LedgerKind(value) => ("ledger-kind", value.as_str()),
            Self::SchemaRef(value) => ("schema-ref", value.as_str()),
            Self::StructuralFingerprint(value) => ("structural-fingerprint", value.as_str()),
            Self::EffectRef(value) => ("effect-ref", value.as_str()),
            Self::PolicyRef(value) => ("policy-ref", value.as_str()),
            Self::CapabilityRef(value) => ("capability-ref", value.as_str()),
            Self::EvidenceRef(value) => ("evidence-ref", value.as_str()),
            Self::DependencyRef(value) => ("dependency-ref", value.as_str()),
            Self::DependentRef(value) => ("dependent-ref", value.as_str()),
            Self::ReceiptOperation(value) => ("receipt-operation", value.as_str()),
            Self::ReceiptDecision(value) => ("receipt-decision", value.as_str()),
            Self::TranscriptStatus(value) => ("transcript-status", value.as_str()),
            Self::UpgradeStatus(value) => ("upgrade-status", value.as_str()),
            Self::Text(value) => ("text", value.as_str()),
        }
    }

    /// `<filter kind value>`.
    pub fn value(&self) -> PackedValue {
        let (kind, value) = self.parts();
        record("filter", vec![string(kind), string(value)])
    }

    fn holds_ref(&self) -> bool {
        matches!(
            self,
            Self::Ref(_)
                | Self::SchemaRef(_)
                | Self::StructuralFingerprint(_)
                | Self::EffectRef(_)
                | Self::PolicyRef(_)
                | Self::CapabilityRef(_)
                | Self::EvidenceRef(_)
                | Self::DependencyRef(_)
                | Self::DependentRef(_)
        )
    }
}

pub fn validate_filters(filters: &[Filter]) -> Result<()> {
    filters.iter().try_for_each(|filter| {
        let (_, value) = filter.parts();
        if filter.holds_ref() {
            validate_ref(value, molten_preserves_core::view::FieldLabel("catalog filter ref"))
        } else {
            validate_non_empty(value, molten_preserves_core::view::FieldLabel("catalog filter value"))
        }
    })
}

pub fn validate_visibility(visibility: &VisibilityInput) -> Result<()> {
    validate_refs(&visibility.policy_refs, "catalog visibility policy ref")?;
    validate_refs(&visibility.capability_refs, "catalog visibility capability ref")?;
    validate_refs(&visibility.hidden_refs, "catalog visibility hidden ref")?;
    if let Some(redaction_profile_ref) = visibility.redaction_profile_ref.as_ref() {
        validate_ref(redaction_profile_ref, molten_preserves_core::view::FieldLabel("catalog redaction profile ref"))?;
    }
    Ok(())
}

pub fn hidden_set(visibility: &VisibilityInput) -> BTreeSet<String> {
    visibility.hidden_refs.iter().cloned().collect()
}

/// Whether rendered `text` mentions any hidden reference.
pub fn mentions_hidden_ref(text: &str, visibility: &VisibilityInput) -> bool {
    visibility.hidden_refs.iter().any(|hidden_ref| text.contains(hidden_ref))
}

/// Whether `summary` matches every filter; `public_text` is the rendered public text of the
/// summary, its registry record and its redacted payload, which the shell renders.
// r[impl molten.catalog.no_std_catalog_upgrades_and_policy_kernel]
pub fn matches_filters<V>(summary: &crate::inventory::Summary<V>, filters: &[Filter], public_text: &str) -> bool {
    filters.iter().all(|filter| matches_filter(summary, filter, public_text))
}

fn matches_filter<V>(summary: &crate::inventory::Summary<V>, filter: &Filter, public_text: &str) -> bool {
    match filter {
        Filter::Ref(value_ref) => &summary.artifact_ref == value_ref || public_text.contains(value_ref.as_str()),
        Filter::ArtifactKind(kind) => &summary.artifact_kind == kind,
        Filter::LedgerKind(kind) => summary.classifications.iter().any(|item| *item == format!("ledger-kind:{kind}")),
        Filter::SchemaRef(value_ref) => summary.schema_refs.contains(value_ref),
        Filter::EffectRef(value_ref) => summary.effect_manifest_ref.as_deref() == Some(value_ref.as_str()),
        Filter::PolicyRef(value_ref) => {
            summary.policy_refs.contains(value_ref) || public_text.contains(value_ref.as_str())
        }
        Filter::EvidenceRef(value_ref) => {
            summary.evidence_refs.contains(value_ref) || public_text.contains(value_ref.as_str())
        }
        Filter::DependencyRef(value_ref) => summary.dependency_refs.contains(value_ref),
        Filter::DependentRef(value_ref) => summary.dependent_refs.contains(value_ref),
        Filter::ReceiptOperation(operation) => receipt_label_matches(public_text, ReceiptFieldQuery {
            field: "operation",
            value: operation,
        }),
        Filter::ReceiptDecision(decision) => receipt_label_matches(public_text, ReceiptFieldQuery {
            field: "decision",
            value: decision,
        }),
        Filter::TranscriptStatus(status) => public_text.contains(&format!("transcript-status:{status}")),
        Filter::UpgradeStatus(status) => public_text.contains(&format!("upgrade-status:{status}")),
        Filter::Text(term) => !term.is_empty() && public_text.contains(term.as_str()),
        Filter::StructuralFingerprint(value_ref) | Filter::CapabilityRef(value_ref) => {
            public_text.contains(value_ref.as_str())
        }
    }
}

#[derive(Clone, Copy)]
struct ReceiptFieldQuery<'a> {
    field: &'a str,
    value: &'a str,
}

fn receipt_label_matches(text: &str, query: ReceiptFieldQuery<'_>) -> bool {
    receipt_field_matches(text, query) || text.contains(&format!("receipt-{}:{}", query.field, query.value))
}

fn receipt_field_matches(text: &str, query: ReceiptFieldQuery<'_>) -> bool {
    text.contains(&format!("<{} \"{}\">", query.field, query.value))
        || text.contains(&format!("<{} {}", query.field, query.value))
}
