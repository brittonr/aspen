//! Extension contract inputs and parsed contracts: the hostcall descriptors a plugin may call and
//! the conformance suites that back them.

use molten_preserves_core::model::*;

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PluginHostcallDescriptorInput<'a> {
    pub operation: &'a str,
    pub descriptor_ref: &'a str,
    pub input_schema_ref: &'a str,
    pub output_schema_ref: &'a str,
    pub authority_refs: &'a [String],
    pub resource_refs: &'a [String],
    pub effect_manifest_refs: &'a [String],
    pub replay_class: &'a str,
    pub error_class_refs: &'a [String],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PluginConformanceInput<'a> {
    pub positive_suite_ref: &'a str,
    pub negative_suite_ref: &'a str,
    pub property_suite_ref: &'a str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PluginContractInput<'a> {
    pub extension_id: &'a str,
    pub version: &'a str,
    pub compatible_host_abi: &'a str,
    pub lifecycle_callbacks: &'a [String],
    pub hostcall_descriptors: &'a [PluginHostcallDescriptorInput<'a>],
    pub conformance: PluginConformanceInput<'a>,
    pub policy_refs: &'a [String],
    pub supply_chain_refs: &'a [String],
    pub production_profile: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PluginHostcallDescriptor {
    pub operation: String,
    pub descriptor_ref: String,
    pub input_schema_ref: String,
    pub output_schema_ref: String,
    pub authority_refs: Vec<String>,
    pub resource_refs: Vec<String>,
    pub effect_manifest_refs: Vec<String>,
    pub replay_class: String,
    pub error_class_refs: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PluginConformance {
    pub positive_suite_ref: String,
    pub negative_suite_ref: String,
    pub property_suite_ref: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PluginContract {
    pub contract_ref: String,
    pub extension_id: String,
    pub version: String,
    pub compatible_host_abi: String,
    pub lifecycle_callbacks: Vec<String>,
    pub hostcall_descriptors: Vec<PluginHostcallDescriptor>,
    pub conformance: PluginConformance,
    pub policy_refs: Vec<String>,
    pub supply_chain_refs: Vec<String>,
    pub production_profile: bool,
    pub value: PackedValue,
}

/// The contract with ref `reference`, if supplied.
pub(crate) fn contract_for_ref<'a>(contracts: &'a [PluginContract], reference: &str) -> Option<&'a PluginContract> {
    contracts.iter().find(|contract| contract.contract_ref == reference)
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct DescriptorQuery<'a> {
    pub(crate) operation: &'a str,
    pub(crate) descriptor_ref: &'a str,
}

/// The descriptor of `query.operation` with ref `query.descriptor_ref` in `contract`.
pub(crate) fn find_descriptor<'a>(
    contract: &'a PluginContract,
    query: DescriptorQuery<'_>,
) -> Option<&'a PluginHostcallDescriptor> {
    contract
        .hostcall_descriptors
        .iter()
        .find(|descriptor| descriptor.operation == query.operation && descriptor.descriptor_ref == query.descriptor_ref)
}

/// A supplied contract that production use may select: production conformance when required.
pub(crate) fn production_profile_ok(contract: Option<&PluginContract>, production_profile: bool) -> bool {
    contract.is_some_and(|contract| !production_profile || contract.production_profile)
}
