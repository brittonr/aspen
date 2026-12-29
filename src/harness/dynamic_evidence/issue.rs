//! Stable kebab-case issue taxonomy for `live-raft-dynamic-v1` bundles, declarations,
//! per-family native capability producers, and Lattice/actor failover judges.

macro_rules! dynamic_issues {
    ($($variant:ident => $name:literal),* $(,)?) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub enum DynamicIssue {
            $($variant,)*
        }

        impl DynamicIssue {
            pub const fn as_str(self) -> &'static str {
                match self {
                    $(Self::$variant => $name,)*
                }
            }
        }
    };
}

dynamic_issues! {
    Schema => "dynamic-schema",
    StaticBundleRejected => "static-bundle-rejected",
    StaticProfileRejected => "static-profile-rejected",
    StaticDeclarationRejected => "static-declaration-rejected",
    Class => "dynamic-class",
    Environment => "dynamic-environment",
    AspenRev => "dynamic-aspen-rev",
    BindingRef => "dynamic-binding-ref",
    DeclarationRef => "dynamic-declaration-ref",
    Declaration => "dynamic-declaration",
    Entries => "dynamic-entries",
    RunId => "dynamic-run-id",
    DuplicateRun => "dynamic-duplicate-run",
    Artifacts => "dynamic-artifacts",
    Role => "dynamic-role",
    Path => "dynamic-path",
    RunPath => "dynamic-run-path",
    DuplicateArtifact => "dynamic-duplicate-artifact",
    Order => "dynamic-order",
    ArtifactBytes => "dynamic-artifact-bytes",
    Read => "dynamic-read",
    Digest => "dynamic-digest",
    Encoding => "dynamic-encoding",
    NoSummary => "dynamic-run-summary-missing",
    Summary => "dynamic-summary",
    SummaryMode => "dynamic-summary-mode",
    SummaryProfile => "dynamic-summary-profile",
    SummaryRev => "dynamic-summary-rev",
    SummaryEnvironment => "dynamic-summary-environment",
    SummaryRun => "dynamic-summary-run",
    SummaryBinding => "dynamic-summary-binding",
    SummaryClassification => "dynamic-summary-classification",
    Selection => "dynamic-run-selection",
    SelectionRefMismatch => "dynamic-selection-ref-mismatch",
    Cohort => "dynamic-run-cohort",
    RunIdentity => "dynamic-run-identity",
    RunEnvironment => "dynamic-run-environment",
    RunBinding => "dynamic-run-binding",
    RunKindInadmissible => "dynamic-run-kind-inadmissible",
    DiskLossRequired => "dynamic-single-member-disk-loss-required",
    RebootSubstitutedForDiskLoss => "dynamic-reboot-substituted-for-disk-loss",
    ReconfigurationProofInvalid => "dynamic-reconfiguration-3-4-3-invalid",
    ReadinessSignature => "dynamic-readiness-signature",
    ControllerSignature => "dynamic-controller-signature",
    SelfSuppliedKeyRejected => "dynamic-self-supplied-key-rejected",
    PlacementReadbackMissing => "dynamic-placement-readback-missing",
    PlacementSamePhysicalHost => "dynamic-placement-same-physical-host",
    PlacementGuestSigOnly => "dynamic-placement-guest-signature-only",
    LoopbackPathDenied => "dynamic-loopback-path-denied",
    SimulatedBackendDenied => "dynamic-simulated-backend-denied",
    BareMetalForVmDenied => "dynamic-bare-metal-for-vm-denied",
    VmForCrossHostDenied => "dynamic-vm-for-cross-host-denied",
    CrossFamilySubstitutionDenied => "dynamic-cross-family-substitution-denied",
    FamilyEnvironmentMismatch => "dynamic-family-environment-mismatch",
    JudgedBytes => "dynamic-run-judged-bytes",
    ContentMalformed => "dynamic-content-malformed",
    SoakGapOrFailure => "dynamic-soak-gap-or-stage-failure",
    ZeroProgressActorDenied => "dynamic-zero-progress-actor-denied",
    StaleIncarnationDenied => "dynamic-stale-incarnation-denied",
    UnauthorizedDialDenied => "dynamic-unauthorized-dial-denied",
    CassetteReplayDenied => "dynamic-cassette-replay-denied",
}

impl core::fmt::Display for DynamicIssue {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        formatter.write_str(self.as_str())
    }
}

impl core::error::Error for DynamicIssue {}
