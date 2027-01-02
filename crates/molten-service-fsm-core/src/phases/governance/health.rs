//! Lifecycle probe, restart and backoff governance.
//!
//! Pure DTOs and validation for lifecycle health checks, restart decisions with named backoff
//! profiles, and cleanup gate coordination. Borrows the Kubernetes probe/lifecycle idea but stays
//! in canonical Preserves and capability terms.

use molten_preserves_core::bounded::*;
use molten_preserves_core::build::*;
use molten_preserves_core::model::*;

use crate::denial::*;
use crate::phases::values::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// Kind of lifecycle probe.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[octet::sealed_enum]
pub enum ProbeKind {
    Startup,
    Readiness,
    Liveness,
    GracefulShutdown,
}

impl ProbeKind {
    pub fn as_str(self) -> &'static str {
        match self {
            ProbeKind::Startup => "startup",
            ProbeKind::Readiness => "readiness",
            ProbeKind::Liveness => "liveness",
            ProbeKind::GracefulShutdown => "graceful-shutdown",
        }
    }
}

/// Lifecycle probe configuration and result.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LifecycleProbe {
    pub kind: ProbeKind,
    pub success: bool,
    pub observed_generation: u64,
    pub probe_evidence_ref: String,
    pub status_condition_ref: Option<String>,
    pub policy_refs: Vec<String>,
}

/// Backoff profile for restart governance.
#[derive(Debug, Clone, PartialEq)]
pub struct BackoffProfile {
    pub name: String,
    pub initial_delay_ms: u64,
    pub max_delay_ms: u64,
    pub multiplier: f64,
    pub max_attempts: u64,
}

/// Validate lifecycle probe results for a resource.
// r[impl molten.runtime_spine.lifecycle_probe_result_bound]
pub fn validate_probe_results(probes: &[LifecycleProbe], current_generation: u64) -> Result<Vec<String>> {
    // Every probe can add a status ref; use the existing lifecycle ref envelope before cloning any
    // input into the returned collection.
    if probes.len() > MAX_REFS {
        return Err(denial("probe results exceed lifecycle bound"));
    }
    let mut status_refs = Vec::with_capacity(probes.len());
    for probe in probes {
        require_ref(&probe.probe_evidence_ref, molten_preserves_core::view::FieldLabel("probe evidence ref"))?;
        if probe.observed_generation > current_generation {
            return Err(denial(format!(
                "probe observed generation {} exceeds current {}",
                probe.observed_generation, current_generation,
            )));
        }
        if let Some(status_ref) = &probe.status_condition_ref {
            require_ref(status_ref, molten_preserves_core::view::FieldLabel("status condition ref"))?;
            status_refs.push(status_ref.clone());
        }
    }
    debug_assert!(probes.len() <= MAX_REFS);
    debug_assert!(status_refs.len() <= probes.len());
    Ok(status_refs)
}

/// Detect flapping probes — rapid alternation between success/failure.
pub fn detect_flapping_probes(probes: &[LifecycleProbe], threshold: u64) -> Result<Vec<String>> {
    let probe_count = probes.len().to_u64("lifecycle probe count")?;
    if probe_count < 2 || probe_count <= threshold {
        return Ok(Vec::new());
    }
    let changes = probes
        .windows(2)
        .filter(|window| window[0].success != window[1].success)
        .count()
        .to_u64("lifecycle probe transition count")?;
    if changes >= threshold {
        Ok(vec!["flapping probes detected: rapid success/failure alternation".to_string()])
    } else {
        Ok(Vec::new())
    }
}

/// Evaluate a readiness transition from probe results.
pub fn evaluate_readiness(probe: &LifecycleProbe, current_generation: u64) -> Result<String> {
    if probe.kind != ProbeKind::Readiness {
        return Err(denial(format!("expected readiness probe but got {:?}", probe.kind)));
    }
    require_ref(&probe.probe_evidence_ref, molten_preserves_core::view::FieldLabel("readiness probe evidence ref"))?;
    if probe.observed_generation != current_generation {
        return Err(denial(format!(
            "readiness probe observed generation {} != current {}",
            probe.observed_generation, current_generation,
        )));
    }
    Ok(if probe.success { "ready" } else { "not-ready" }.to_string())
}

pub fn probe_to_value(probe: &LifecycleProbe) -> PackedValue {
    record("lifecycle-probe-v1", vec![
        string(probe.kind.as_str()),
        bool_value(BooleanAtom::from(probe.success)),
        u64_value(probe.observed_generation),
        string(&probe.probe_evidence_ref),
        optional_ref_value(probe.status_condition_ref.as_deref()),
        refs_sequence(&probe.policy_refs),
    ])
}

pub fn backoff_profile_to_value(profile: &BackoffProfile) -> PackedValue {
    record("backoff-profile-v1", vec![
        string(&profile.name),
        u64_value(profile.initial_delay_ms),
        u64_value(profile.max_delay_ms),
        string(format!("{:.1}", profile.multiplier)),
        u64_value(profile.max_attempts),
    ])
}
