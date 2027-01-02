//! Hostcall admission: a primitive hostcall is admitted by its manifest-declared ref; an extension
//! hostcall by a manifest-bound contract descriptor, its specific evidence, and a matching grant.
//! Ambient operations are denied before any side effect unless declared.

use molten_preserves_core::bounded::*;

use super::probe::*;
use super::ticket::*;
use crate::extension::docket::charter::*;
use crate::extension::pact::terms::*;
use crate::extension::vocab::*;
use crate::extension::wire::*;
use crate::failure::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// Operation families a plugin never reaches without a declaration.
const AMBIENT_PREFIXES: [&str; 6] = ["network", "filesystem", "env", "clock", "process", "node-control"];

/// What admission found for one hostcall request, and its diagnostics.
pub(crate) struct Admission {
    pub(crate) diagnostics: Vec<String>,
    pub(crate) is_declared_hostcall: bool,
    pub(crate) is_operation_ref_bound: bool,
    pub(crate) has_authority: bool,
    pub(crate) has_typed_capability_grant: bool,
    pub(crate) has_matching_capability_grant: bool,
    pub(crate) is_attenuation_valid: bool,
    pub(crate) is_revocation_valid: bool,
    pub(crate) has_resources: bool,
    pub(crate) has_descriptor_requirements: bool,
    pub(crate) has_ambient_request: bool,
    pub(crate) capability_grant_refs: Vec<String>,
}

fn is_ambient_operation(operation: &str) -> bool {
    AMBIENT_PREFIXES
        .iter()
        .any(|prefix| operation.strip_prefix(prefix).is_some_and(|rest| rest.is_empty() || rest.starts_with('.')))
}

/// The descriptor of `query` in the first supplied contract the manifest binds.
fn bound_descriptor<'a>(
    manifest: &PluginManifest,
    contracts: &'a [PluginContract],
    query: DescriptorQuery<'_>,
) -> Option<BoundDescriptor<'a>> {
    contracts
        .iter()
        .filter(|contract| manifest.extension_contract_refs.contains(&contract.contract_ref))
        .find_map(|contract| {
            find_descriptor(contract, query).map(|descriptor| BoundDescriptor {
                contract_ref: contract.contract_ref.as_str(),
                descriptor,
            })
        })
}

/// The descriptor's schemas, authority, resources, and effects are all supplied, and a usable
/// grant matched.
fn descriptor_requirements_pass(
    manifest: &PluginManifest,
    bound: &BoundDescriptor<'_>,
    grant_match: &GrantMatch<'_>,
    input: &HostcallReceiptInput<'_>,
) -> bool {
    let descriptor = bound.descriptor;
    let is_schema_bound = input.input_schema_ref == Some(descriptor.input_schema_ref.as_str())
        && input.output_schema_ref == Some(descriptor.output_schema_ref.as_str());
    let is_evidence_bound = rule::contains_all(input.authority_refs, &descriptor.authority_refs)
        && rule::contains_all(input.resource_refs, &descriptor.resource_refs)
        && rule::contains_all(&manifest.effect_manifest_refs, &descriptor.effect_manifest_refs);
    let is_grant_usable =
        grant_match.grant.is_some() && grant_match.is_attenuation_valid && grant_match.is_revocation_valid;
    is_schema_bound && is_evidence_bound && is_grant_usable
}

impl Admission {
    pub(crate) fn of(manifest: &PluginManifest, input: &HostcallReceiptInput<'_>) -> Result<Self> {
        let is_primitive_ref_matches = primitive_hostcall_ref(input.operation) == input.hostcall_ref;
        let is_primitive_declared =
            is_primitive_ref_matches && manifest.hostcall_refs.iter().any(|value| value == input.hostcall_ref);
        let bound = bound_descriptor(manifest, input.extension_contracts, DescriptorQuery {
            operation: input.operation,
            descriptor_ref: input.hostcall_ref,
        });
        let grant_match =
            bound.as_ref().map_or_else(GrantMatch::unneeded, |bound| matching_grant(manifest, bound, input));
        let is_extension = bound.is_some();
        let mut admission = Self {
            diagnostics: Vec::new(),
            is_declared_hostcall: is_primitive_declared || is_extension,
            is_operation_ref_bound: is_primitive_ref_matches || is_extension,
            has_authority: !input.authority_refs.is_empty(),
            has_typed_capability_grant: !is_extension || !input.capability_grants.is_empty(),
            has_matching_capability_grant: !is_extension || grant_match.grant.is_some(),
            is_attenuation_valid: !is_extension || grant_match.is_attenuation_valid,
            is_revocation_valid: !is_extension || grant_match.is_revocation_valid,
            has_resources: !input.resource_refs.is_empty(),
            has_descriptor_requirements: bound.as_ref().map_or(is_primitive_declared, |bound| {
                descriptor_requirements_pass(manifest, bound, &grant_match, input)
            }),
            has_ambient_request: is_ambient_operation(input.operation),
            capability_grant_refs: grant_refs(input.capability_grants),
        };
        admission.diagnose(manifest, bound.as_ref(), input)?;
        debug_assert_eq!(admission.capability_grant_refs.len(), input.capability_grants.len());
        debug_assert!(!manifest.plugin_ref.is_empty());
        Ok(admission)
    }

    /// One diagnostic per gap, in the order the shell reported them.
    fn diagnose(
        &mut self,
        manifest: &PluginManifest,
        bound: Option<&BoundDescriptor<'_>>,
        input: &HostcallReceiptInput<'_>,
    ) -> Result<()> {
        let operation = input.operation;
        let is_extension = bound.is_some();
        let mut sink = DiagnosticSink::new(&mut self.diagnostics, MAX_PLUGIN_DIAGNOSTICS, DIAGNOSTICS_LABEL);
        if !self.is_declared_hostcall {
            sink.push(format!(
                "plugin hostcall {operation} is not declared by active manifest or extension contracts"
            ))?;
        }
        if !self.is_operation_ref_bound {
            sink.push(format!("plugin hostcall operation/ref binding mismatch for {operation}"))?;
        }
        if self.has_ambient_request && !self.is_declared_hostcall {
            sink.push(format!("ambient plugin hostcall {operation} denied before side effects"))?;
        }
        if !self.has_authority {
            sink.push("plugin hostcall requires authority evidence")?;
        }
        if !self.has_resources {
            sink.push("plugin hostcall requires resource evidence")?;
        }
        if is_extension && input.capability_grants.is_empty() {
            sink.push(format!("plugin hostcall {operation} missing typed capability grant"))?;
        }
        if let Some(bound) = bound
            && !self.has_matching_capability_grant
            && !input.capability_grants.is_empty()
        {
            collect_mismatch_diagnostics(manifest, bound, input, &mut self.diagnostics)?;
            DiagnosticSink::new(&mut self.diagnostics, MAX_PLUGIN_DIAGNOSTICS, DIAGNOSTICS_LABEL)
                .push(format!("plugin hostcall {operation} has no matching capability grant"))?;
        }
        debug_assert!(!operation.is_empty());
        debug_assert!(self.is_declared_hostcall || !self.diagnostics.is_empty());
        self.diagnose_grant_validity(is_extension, operation)
    }

    fn diagnose_grant_validity(&mut self, is_extension: bool, operation: &str) -> Result<()> {
        let mut sink = DiagnosticSink::new(&mut self.diagnostics, MAX_PLUGIN_DIAGNOSTICS, DIAGNOSTICS_LABEL);
        if is_extension && !self.is_attenuation_valid {
            sink.push(format!("plugin hostcall {operation} capability grant attenuation is invalid"))?;
        }
        if is_extension && !self.is_revocation_valid {
            sink.push(format!("plugin hostcall {operation} capability grant is revoked"))?;
        }
        if !self.has_descriptor_requirements {
            sink.push(format!("plugin hostcall {operation} missing descriptor-specific requirements"))?;
        }
        Ok(())
    }
}
