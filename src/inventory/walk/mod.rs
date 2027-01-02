//! Catalog operations over the artifact registry, the ledger and the chunk store, returning the
//! kernel's `PackedValue` results. The facade (`super`) bridges them to `IOValue`.

pub(crate) mod chunks;
mod probes;
mod reach;
mod render;
mod summaries;

use molten_catalog_upgrades_core::inventory::*;

type IoValue = preserves::IOValue;
type Packed = molten_preserves_core::model::PackedValue;
type Path = std::path::Path;
type QueryResult = molten_catalog_upgrades_core::inventory::QueryResult;
type Result<T, E = crate::failures::Failure> = core::result::Result<T, E>;
type ShortIdResolution = molten_catalog_upgrades_core::inventory::ShortIdResolution;
type Summary = molten_catalog_upgrades_core::inventory::Summary;

pub(crate) fn packed(value: &IoValue) -> Result<Packed> {
    crate::codec::packed_from_iovalue(value)
}

pub(crate) fn io(value: Packed) -> Result<IoValue> {
    crate::codec::iovalue_from_packed(&value)
}

fn finish(operation: &str, query: &Packed, items: Vec<Packed>, diagnostics: Vec<String>) -> Result<QueryResult> {
    Ok(molten_catalog_upgrades_core::inventory::finish_query(operation, query, items, diagnostics)?)
}

/// The artifact registry and the optional ledger one catalog operation reads.
#[derive(Clone, Copy)]
pub(crate) struct Stores<'a> {
    pub registry_root: &'a Path,
    pub ledger_root: Option<&'a Path>,
}

impl Stores<'_> {
    fn summaries(&self, visibility: &VisibilityInput) -> Result<Vec<Summary>> {
        summaries::collect(self.registry_root, self.ledger_root, visibility)
    }

    fn resolve_reference(&self, reference: &str, visibility: &VisibilityInput) -> Result<String> {
        molten_catalog_upgrades_core::inventory::validate_visibility(visibility)?;
        reach::resolve_reference(self.registry_root, self.ledger_root, reference, visibility)
    }

    pub(crate) fn list(&self, input: &ListInput) -> Result<QueryResult> {
        let query = molten_catalog_upgrades_core::inventory::list_query(input)?;
        let mut items = Vec::new();
        for summary in self.summaries(&input.visibility)? {
            if input.kind.as_ref().is_none_or(|kind| &summary.artifact_kind == kind) {
                crate::bounded::push(&mut items, summary.value, MAX_CATALOG_ITEMS, "catalog list items")?;
            }
        }
        finish("list", &query, items, Vec::new())
    }

    pub(crate) fn search(&self, input: &SearchInput) -> Result<QueryResult> {
        let query = molten_catalog_upgrades_core::inventory::search_query(input)?;
        let edges = reach::TraversalEdges {
            is_including_dependencies: input.include_dependencies,
            is_including_dependents: input.include_dependents,
        };
        let scoped = reach::scoped_refs(self.registry_root, &input.root_refs, edges)?;
        let mut items = Vec::new();
        for summary in self.summaries(&input.visibility)? {
            let is_in_scope = scoped.is_empty() || scoped.contains(&summary.artifact_ref);
            if is_in_scope && self.matches_filters(&summary, &input.filters, &input.visibility)? {
                crate::bounded::push(&mut items, summary.value, MAX_CATALOG_ITEMS, "catalog search items")?;
            }
        }
        finish("search", &query, items, Vec::new())
    }

    fn matches_filters(&self, summary: &Summary, filters: &[Filter], visibility: &VisibilityInput) -> Result<bool> {
        if filters.is_empty() {
            return Ok(true);
        }
        let public_text = render::public_text(self.registry_root, self.ledger_root, summary, visibility)?;
        Ok(molten_catalog_upgrades_core::inventory::matches_filters(summary, filters, &public_text))
    }

    pub(crate) fn view(&self, input: &ViewInput) -> Result<QueryResult> {
        let full_ref = self.resolve_reference(&input.reference, &input.visibility)?;
        let operation = SubjectOperation::View {
            include_payload: input.include_payload,
            redacted: input.redacted,
        };
        let query = molten_catalog_upgrades_core::inventory::subject_query(operation, &full_ref, &input.visibility)?;
        let item = render::view_item(self.registry_root, self.ledger_root, &full_ref, input)?;
        finish("view", &query, vec![item], Vec::new())
    }

    pub(crate) fn dependencies(&self, input: &GraphInput) -> Result<QueryResult> {
        self.graph_query(input, SubjectOperation::Dependencies {
            transitive: input.transitive,
        })
    }

    pub(crate) fn dependents(&self, input: &GraphInput) -> Result<QueryResult> {
        self.graph_query(input, SubjectOperation::Dependents {
            transitive: input.transitive,
        })
    }

    fn graph_query(&self, input: &GraphInput, operation: SubjectOperation) -> Result<QueryResult> {
        let full_ref = self.resolve_reference(&input.reference, &input.visibility)?;
        let query = molten_catalog_upgrades_core::inventory::subject_query(operation, &full_ref, &input.visibility)?;
        let refs = reach::graph_refs(self.registry_root, &full_ref, operation)?;
        let hidden = molten_catalog_upgrades_core::inventory::hidden_set(&input.visibility);
        let summaries = self.summaries(&input.visibility)?;
        let items = refs
            .into_iter()
            .filter(|item| !hidden.contains(item))
            .filter_map(|reference| summaries.iter().find(|summary| summary.artifact_ref == reference))
            .map(|summary| summary.value.clone())
            .collect::<Vec<_>>();
        let name = if matches!(operation, SubjectOperation::Dependencies { .. }) {
            "deps"
        } else {
            "dependents"
        };
        finish(name, &query, items, Vec::new())
    }

    pub(crate) fn impact(&self, input: &GraphInput) -> Result<QueryResult> {
        let full_ref = self.resolve_reference(&input.reference, &input.visibility)?;
        let operation = SubjectOperation::Impact {
            transitive: input.transitive,
        };
        let query = molten_catalog_upgrades_core::inventory::subject_query(operation, &full_ref, &input.visibility)?;
        let impact = crate::objects::impact_query(self.registry_root, &crate::objects::ArtifactImpactQueryInput {
            subject_ref: full_ref,
            relation_filters: Vec::new(),
            include_transitive: input.transitive,
            hidden_refs: input.visibility.hidden_refs.clone(),
        })?;
        let mut items = vec![packed(&impact.receipt_value)?];
        let summaries = self.summaries(&input.visibility)?;
        for reference in impact.direct_dependents.iter().chain(impact.transitive_dependents.iter()) {
            if let Some(summary) = summaries.iter().find(|summary| &summary.artifact_ref == reference) {
                crate::bounded::push(&mut items, summary.value.clone(), MAX_CATALOG_ITEMS, "catalog impact items")?;
            }
        }
        debug_assert!(!items.is_empty());
        debug_assert!(items.len() <= MAX_CATALOG_ITEMS);
        finish("impact", &query, items, impact.diagnostics)
    }

    pub(crate) fn receipts(&self, input: &GraphInput) -> Result<QueryResult> {
        let full_ref = self.resolve_reference(&input.reference, &input.visibility)?;
        let operation = SubjectOperation::Receipts;
        let query = molten_catalog_upgrades_core::inventory::subject_query(operation, &full_ref, &input.visibility)?;
        let mut items = Vec::new();
        render::append_registry_receipt_views(self.registry_root, &full_ref, &input.visibility, &mut items)?;
        if let Some(ledger_root) = self.ledger_root {
            render::append_ledger_receipt_views(ledger_root, &full_ref, &input.visibility, &mut items)?;
        }
        finish("receipts", &query, items, Vec::new())
    }

    pub(crate) fn resolve_short_id(&self, input: &ShortIdInput) -> Result<ShortIdResolution> {
        reach::resolve_short_id(self.registry_root, self.ledger_root, input)
    }
}
