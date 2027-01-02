//! How much of a candidate bundle an export may disclose.
//!
//! Non-internal exports scan the bundle, its explanation, and every exported artifact for
//! sensitive markers ([`crate::review::scrub`]). A public export with markers is denied; a
//! diagnostic export passes and the shell writes the redacted view next to it.

use molten_preserves_core::model::*;

use crate::codec::reader::*;
use crate::codec::shapes::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// The disclosure profile of a candidate bundle export.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum CandidateBundleExportProfile {
    Internal,
    Public,
    Diagnostic,
}

impl CandidateBundleExportProfile {
    pub fn parse(value: &str) -> crate::failure::Result<Self> {
        match value {
            "internal" => Ok(Self::Internal),
            "public" => Ok(Self::Public),
            "diagnostic" => Ok(Self::Diagnostic),
            _ => Err(crate::failure::KernelError::invalid_harness(format!(
                "unsupported retention bundle export profile {value}; expected internal, public, or diagnostic"
            ))),
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Internal => "internal",
            Self::Public => "public",
            Self::Diagnostic => "diagnostic",
        }
    }

    /// The loss classification a bundle profile record must carry.
    pub fn loss_classification(self) -> &'static str {
        match self {
            Self::Internal => "local-full-fidelity",
            Self::Public => "deny-sensitive",
            Self::Diagnostic => "diagnostic-redacted-view",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CandidateBundleProfile {
    pub profile_ref: String,
    pub decision: String,
    pub profile: String,
    pub loss_classification: String,
    pub bundle_ref: String,
    pub marker_refs: Vec<String>,
    pub diagnostics: Vec<String>,
    pub value: PackedValue,
}

/// The fields of a `retention-candidate-bundle-profile-v1` record.
#[derive(Debug, Clone, Copy)]
pub struct CandidateBundleProfileValueInput<'a> {
    pub profile: CandidateBundleExportProfile,
    pub decision: &'a str,
    pub bundle_ref: &'a str,
    pub marker_refs: &'a [String],
    pub diagnostics: &'a [String],
}

const NOTES_LABEL: &str = "retention bundle profile diagnostics";

// r[impl molten.resources.no_std_retention_and_resources_kernels]
/// The disclosure decision for exporting `bundle` under `profile`, over values already read.
///
/// `scanned` holds the `(path, value)` pairs the shell read after the bundle itself:
/// `("/explain", explain)`, then every `("/artifacts/<dir>/<file name>", value)` in listing
/// order. It is [`ExportScan`] fed with every pair in order.
pub fn profile_candidate_bundle(
    profile: CandidateBundleExportProfile,
    bundle: &crate::review::manifest::CandidateBundle,
    scanned: &[(String, PackedValue)],
) -> crate::failure::Result<CandidateBundleProfile> {
    let mut scan = ExportScan::start(profile, bundle)?;
    for (path, value) in scanned {
        scan.scan(path, value)?;
    }
    scan.finish()
}

/// The disclosure decision for exporting a bundle, built one member at a time so the shell can
/// scan each member as soon as it reads it.
///
/// [`ExportScan::start`] scans the bundle value at `/bundle`; the shell then passes
/// `("/explain", explain)` and every `("/artifacts/<dir>/<file name>", value)` in listing order.
/// An internal export scans nothing, so the shell need not read its members.
#[derive(Debug)]
pub struct ExportScan<'b> {
    profile: CandidateBundleExportProfile,
    bundle: &'b crate::review::manifest::CandidateBundle,
    marker_refs: Vec<String>,
}

impl<'b> ExportScan<'b> {
    // r[impl molten.resources.no_std_retention_and_resources_kernels]
    /// Starts the scan of `bundle` under `profile`, scanning the bundle value itself first.
    pub fn start(
        profile: CandidateBundleExportProfile,
        bundle: &'b crate::review::manifest::CandidateBundle,
    ) -> crate::failure::Result<Self> {
        let mut scan = Self {
            profile,
            bundle,
            marker_refs: Vec::new(),
        };
        scan.scan("/bundle", &bundle.value)?;
        Ok(scan)
    }

    /// Whether this export scans its members at all; internal exports do not.
    pub fn scans_members(&self) -> bool {
        self.profile != CandidateBundleExportProfile::Internal
    }

    /// Collects the sensitive markers of the member `value` read at bundle path `path`.
    pub fn scan(&mut self, path: &str, value: &PackedValue) -> crate::failure::Result<()> {
        if !self.scans_members() {
            return Ok(());
        }
        crate::review::scrub::collect_sensitive_markers(
            value,
            crate::review::scrub::BundleScanTarget {
                path,
                bundle_ref: &self.bundle.bundle_ref,
            },
            &mut self.marker_refs,
        )
    }

    /// The disclosure profile record over every marker scanned so far.
    pub fn finish(mut self) -> crate::failure::Result<CandidateBundleProfile> {
        self.marker_refs.sort();
        self.marker_refs.dedup();
        let diagnostics = profile_notes(self.profile, &self.marker_refs)?;
        let is_denied = self.profile == CandidateBundleExportProfile::Public && !self.marker_refs.is_empty();
        let value = candidate_bundle_profile_value(&CandidateBundleProfileValueInput {
            profile: self.profile,
            decision: crate::vocab::pass_or_deny(!is_denied),
            bundle_ref: &self.bundle.bundle_ref,
            marker_refs: &self.marker_refs,
            diagnostics: &diagnostics,
        })?;
        parse_candidate_bundle_profile(&value)
    }
}

fn profile_notes(profile: CandidateBundleExportProfile, marker_refs: &[String]) -> crate::failure::Result<Vec<String>> {
    let count = marker_refs.len();
    let note = match profile {
        CandidateBundleExportProfile::Internal => None,
        CandidateBundleExportProfile::Public => {
            (count > 0).then(|| format!("retention-bundle-public-sensitive-markers:{count}"))
        }
        CandidateBundleExportProfile::Diagnostic => {
            Some(format!("retention-bundle-diagnostic-redacted-markers:{count}"))
        }
    };
    let mut diagnostics = Vec::new();
    if let Some(note) = note {
        crate::guard::push_note(&mut diagnostics, note, NOTES_LABEL)?;
    }
    Ok(diagnostics)
}

pub fn candidate_bundle_profile_value(
    input: &CandidateBundleProfileValueInput<'_>,
) -> crate::failure::Result<PackedValue> {
    crate::vocab::validate_decision(input.decision)?;
    crate::guard::require_ref(
        input.bundle_ref,
        molten_preserves_core::view::FieldLabel("retention bundle profile bundle ref"),
    )?;
    crate::guard::validate_refs(input.marker_refs, "retention bundle profile marker ref")?;
    crate::guard::validate_diagnostics(input.diagnostics, NOTES_LABEL)?;
    let schema_id = molten_preserves_core::schema::RETENTION_CANDIDATE_BUNDLE_PROFILE_SCHEMA;
    debug_assert!(!input.bundle_ref.is_empty());
    debug_assert!(!input.decision.is_empty());
    Ok(molten_preserves_core::build::record("retention-candidate-bundle-profile-v1", vec![
        molten_preserves_core::build::string(schema_id),
        tagged_text(molten_preserves_core::view::FieldLabel("profile"), input.profile.as_str()),
        tagged_text(
            molten_preserves_core::view::FieldLabel("loss-classification"),
            input.profile.loss_classification(),
        ),
        tagged_text(molten_preserves_core::view::FieldLabel("decision"), input.decision),
        tagged_text(molten_preserves_core::view::FieldLabel("bundle"), input.bundle_ref),
        tagged_texts("markers", input.marker_refs),
        tagged_texts("diagnostics", input.diagnostics),
        checks_value(&[
            ("profile-is-not-authority", "pass"),
            ("read-only-profile", "pass"),
            ("normal-admission-still-required", "pass"),
            ("plan-apply-execute-still-required", "pass"),
            ("remote-clearance-import-still-required", "pass"),
        ]),
    ]))
}

pub fn parse_candidate_bundle_profile(value: &PackedValue) -> crate::failure::Result<CandidateBundleProfile> {
    let message = "expected <retention-candidate-bundle-profile-v1 ...>";
    let [schema, profile, loss, decision, bundle, markers, diagnostics, checks] = expect_fields(
        value,
        molten_preserves_core::view::FieldLabel("retention-candidate-bundle-profile-v1"),
        8,
        message,
    )?
    else {
        return Err(crate::failure::KernelError::invalid_harness(message));
    };
    let schema_id = molten_preserves_core::schema::RETENTION_CANDIDATE_BUNDLE_PROFILE_SCHEMA;
    require_schema(
        schema,
        schema_id,
        molten_preserves_core::view::FieldLabel("retention candidate bundle profile schema"),
    )?;
    let profile = record_string(profile, "profile")?;
    let parsed_profile = CandidateBundleExportProfile::parse(&profile)?;
    let loss_classification = record_string(loss, "loss-classification")?;
    if loss_classification != parsed_profile.loss_classification() {
        return Err(crate::failure::KernelError::invalid_harness(
            "retention bundle profile loss classification mismatch",
        ));
    }
    let decision = record_string(decision, "decision")?;
    crate::vocab::validate_decision(&decision)?;
    let bundle_ref = record_ref(bundle, "bundle")?;
    let marker_refs = record_ref_sequence(markers, "markers")?;
    let diagnostics = record_string_sequence(diagnostics, "diagnostics")?;
    let checks = parse_checks(checks)?;
    for name in [
        "profile-is-not-authority",
        "read-only-profile",
        "normal-admission-still-required",
        "plan-apply-execute-still-required",
        "remote-clearance-import-still-required",
    ] {
        require_check(&checks, name, molten_preserves_core::view::FieldLabel("retention candidate bundle profile"))?;
    }
    debug_assert_eq!(loss_classification, parsed_profile.loss_classification());
    debug_assert!(!bundle_ref.is_empty());
    Ok(CandidateBundleProfile {
        profile_ref: molten_preserves_core::build::canonical_hash(value),
        decision,
        profile,
        loss_classification,
        bundle_ref,
        marker_refs,
        diagnostics,
        value: value.clone(),
    })
}
