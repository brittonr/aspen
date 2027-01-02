//! Service-level acceleration profiles: a group manifest's selection of one descriptor, bound to
//! the live Raft replica profile, static membership, fencing, and placement it runs on.
//!
//! The Rust mirror of `ServiceProfile` in `config/consensus-fastpath/acceleration-contracts.ncl`.
//! A three-replica profile composes with `live-raft-static-v1` and a five-replica profile with
//! `live-raft-static-5-v1`. Every profile declares the capabilities the initial fast path denies;
//! admission denies a profile whose declaration, descriptor, or running replica disagree.

pub const SERVICE_PROFILE_SCHEMA: &str = "molten.consensus.fastpath-acceleration-service-profile.v1";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum SelectionSource {
    GroupManifest,
    /// A registry or inherited default; acceleration is opt-in only, so this always denies.
    RegistryDefault,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ManifestSelection {
    pub acceleration: crate::acceleration::blueprint::ProfileIdentity,
    pub generation: u64,
    pub source: SelectionSource,
}

/// The refs of one live Raft replica binding: its exact implementation profile, the
/// `ReplicaProfile` refs and the `StaticMembership` of `molten-raft-core`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReplicaBinding {
    pub implementation_profile: alloc::string::String,
    pub replica_profile_ref: alloc::string::String,
    pub group_binding_ref: alloc::string::String,
    pub placement_ref: alloc::string::String,
    pub fencing_ref: alloc::string::String,
    pub membership: crate::acceleration::blueprint::MembershipMode,
    pub membership_ref: alloc::string::String,
    pub config_epoch: u64,
    pub voters: alloc::collections::BTreeSet<alloc::string::String>,
}

// r[impl molten.consensus.fast_path_acceleration.compatibility]
// r[impl molten.consensus.fast_path_acceleration.nonclaims]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServiceProfile {
    pub schema: alloc::string::String,
    pub profile_id: alloc::string::String,
    pub group_ref: alloc::string::String,
    pub selection: ManifestSelection,
    pub replica: ReplicaBinding,
    /// Capabilities this service declares unsupported; it must name every [`denied_capabilities`].
    pub denied: alloc::collections::BTreeSet<super::Capability>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[octet::sealed_enum]
pub enum BindingIssue {
    /// The declared replica runs another base than the descriptor or its voter count requires.
    BaseMismatch,
    ConfigEpochMismatch,
    DenialUndeclared(super::Capability),
    EmptyField(&'static str),
    FencingMismatch,
    GroupBindingMismatch,
    MembershipMismatch,
    PlacementMismatch,
    ReplicaProfileMismatch,
    SelectionMismatch,
    UnsupportedSchema,
}

impl core::fmt::Display for BindingIssue {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        let code = match self {
            Self::DenialUndeclared(capability) => return write!(formatter, "denial-undeclared:{capability:?}"),
            Self::EmptyField(field) => return write!(formatter, "empty-field:{field}"),
            Self::BaseMismatch => "base-mismatch",
            Self::ConfigEpochMismatch => "config-epoch-mismatch",
            Self::FencingMismatch => "fencing-mismatch",
            Self::GroupBindingMismatch => "group-binding-mismatch",
            Self::MembershipMismatch => "membership-mismatch",
            Self::PlacementMismatch => "placement-mismatch",
            Self::ReplicaProfileMismatch => "replica-profile-mismatch",
            Self::SelectionMismatch => "selection-mismatch",
            Self::UnsupportedSchema => "unsupported-schema",
        };
        formatter.write_str(code)
    }
}

impl core::error::Error for BindingIssue {}

/// Capabilities every service profile must declare denied.
// r[impl molten.consensus.fast_path_acceleration.nonclaims]
pub fn denied_capabilities() -> &'static [super::Capability] {
    &[
        super::Capability::DynamicMembership,
        super::Capability::LeadershipTransfer,
        super::Capability::ByzantineFaults,
        super::Capability::InteractiveTransactions,
        super::Capability::CrossGroupAtomicity,
        super::Capability::CommandClass,
        super::Capability::ReadMode,
    ]
}

#[derive(Debug, Clone, Copy)]
pub struct ServiceAdmissionInput<'a> {
    pub profile: &'a ServiceProfile,
    /// The descriptor the profile's selection names.
    pub descriptor: &'a crate::acceleration::blueprint::ProfileDescriptor,
    /// The running replica's binding, read from its admitted start plan.
    pub running: &'a ReplicaBinding,
    pub group: &'a super::GroupObservation,
    pub catalog: &'a [super::CatalogEntry],
}

/// Admit a service profile: composite admission of its selected descriptor, plus the binding of
/// that descriptor to the declared and running Raft replica. Any binding issue denies.
// r[impl molten.consensus.fast_path_acceleration.compatibility]
// r[impl molten.consensus.fast_path_acceleration.nonclaims]
pub fn admit_service<P: crate::acceleration::warrant::BaseProductionAdmissionPort>(
    input: &ServiceAdmissionInput<'_>,
    production: &P,
) -> super::SelectionDecision {
    let selection = match input.profile.selection.source {
        SelectionSource::GroupManifest => super::GroupSelection::Explicit(input.descriptor),
        SelectionSource::RegistryDefault => super::GroupSelection::Defaulted(input.descriptor),
    };
    let admission = super::AdmissionInput {
        selection,
        group: input.group,
        catalog: input.catalog,
    };
    let decision = super::admit_acceleration(&admission, production);
    let binding = binding_issues(input);
    if binding.is_empty() {
        return decision;
    }
    let mut issues = decision.issues().to_vec();
    issues.extend(binding);
    issues.sort();
    issues.dedup();
    debug_assert!(!issues.is_empty());
    debug_assert!(issues.windows(2).all(|pair| pair[0] < pair[1]));
    super::decide(input.descriptor, input.group, issues)
}

fn binding_issues(input: &ServiceAdmissionInput<'_>) -> alloc::vec::Vec<super::CompatibilityIssue> {
    let mut issues: alloc::vec::Vec<BindingIssue> = declared_issues(input.profile).collect();
    issues.extend(descriptor_issues(input.profile, input.descriptor).into_iter().flatten());
    issues.extend(running_issues(&input.profile.replica, input.running).into_iter().flatten());
    let is_dynamic = [&input.profile.replica, input.running]
        .iter()
        .any(|replica| replica.membership != crate::acceleration::blueprint::MembershipMode::Static);
    let dynamic =
        is_dynamic.then_some(super::CompatibilityIssue::UnsupportedCapability(super::Capability::DynamicMembership));
    issues.into_iter().map(super::CompatibilityIssue::ServiceBinding).chain(dynamic).collect()
}

fn declared_issues(profile: &ServiceProfile) -> impl Iterator<Item = BindingIssue> + '_ {
    let replica = &profile.replica;
    let empty = [
        ("service profile id", profile.profile_id.as_str()),
        ("service group ref", profile.group_ref.as_str()),
        ("replica profile ref", replica.replica_profile_ref.as_str()),
        ("replica group binding ref", replica.group_binding_ref.as_str()),
        ("replica placement ref", replica.placement_ref.as_str()),
        ("replica fencing ref", replica.fencing_ref.as_str()),
        ("replica membership ref", replica.membership_ref.as_str()),
    ]
    .into_iter()
    .filter(|(_, value)| value.trim().is_empty())
    .map(|(field, _)| BindingIssue::EmptyField(field));
    let schema = (profile.schema != SERVICE_PROFILE_SCHEMA).then_some(BindingIssue::UnsupportedSchema);
    let epoch = (replica.config_epoch == 0).then_some(BindingIssue::EmptyField("replica config epoch"));
    let undeclared = denied_capabilities()
        .iter()
        .filter(|capability| !profile.denied.contains(*capability))
        .map(|capability| BindingIssue::DenialUndeclared(*capability));
    debug_assert!(!denied_capabilities().is_empty());
    debug_assert_eq!(epoch.is_some(), replica.config_epoch == 0);
    empty.chain(schema).chain(epoch).chain(undeclared)
}

/// The profile must select exactly this descriptor and declare a replica that runs the
/// descriptor's base, the base its voter count requires, its placement, and its voters.
fn descriptor_issues(
    profile: &ServiceProfile,
    descriptor: &crate::acceleration::blueprint::ProfileDescriptor,
) -> [Option<BindingIssue>; 4] {
    let replica = &profile.replica;
    let is_other_selection =
        profile.selection.acceleration != descriptor.identity || profile.selection.generation != descriptor.generation;
    let voter_base = crate::acceleration::blueprint::live_raft_implementation_profile(&replica.voters);
    let is_other_base = replica.implementation_profile != descriptor.base.implementation_profile
        || voter_base != Some(replica.implementation_profile.as_str());
    [
        is_other_selection.then_some(BindingIssue::SelectionMismatch),
        is_other_base.then_some(BindingIssue::BaseMismatch),
        (replica.placement_ref != descriptor.topology.placement_ref).then_some(BindingIssue::PlacementMismatch),
        (replica.voters != descriptor.topology.replicas).then_some(BindingIssue::MembershipMismatch),
    ]
}

/// The running replica must be the one the profile declares, field by field.
fn running_issues(declared: &ReplicaBinding, running: &ReplicaBinding) -> [Option<BindingIssue>; 7] {
    let is_other_membership = declared.membership_ref != running.membership_ref || declared.voters != running.voters;
    [
        (declared.implementation_profile != running.implementation_profile).then_some(BindingIssue::BaseMismatch),
        (declared.replica_profile_ref != running.replica_profile_ref).then_some(BindingIssue::ReplicaProfileMismatch),
        (declared.group_binding_ref != running.group_binding_ref).then_some(BindingIssue::GroupBindingMismatch),
        (declared.placement_ref != running.placement_ref).then_some(BindingIssue::PlacementMismatch),
        (declared.fencing_ref != running.fencing_ref).then_some(BindingIssue::FencingMismatch),
        is_other_membership.then_some(BindingIssue::MembershipMismatch),
        (declared.config_epoch != running.config_epoch).then_some(BindingIssue::ConfigEpochMismatch),
    ]
}
