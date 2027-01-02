//! Resource-soak sampler: one `systemctl show` sample per member every declared interval for the
//! declared span, read over root ssh, then judged by [`super::soak::evaluate`]. A failed or
//! unparsable sample is kept out of the series, so the evaluator sees it as a gap.

pub const SCHEMA: &str = "molten.live-cohort-soak-run.v1";

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Soak {
    pub schema: String,
    pub run_id: String,
    pub samples: Vec<super::super::soak::Sample>,
    /// Samples that failed or did not parse, by host.
    pub failures: std::collections::BTreeMap<String, u64>,
    pub report: Option<super::super::soak::Report>,
    pub issue: Option<String>,
}

// r[impl molten.testing.live_cohort_campaign]
pub fn run(session: &super::super::effects::Session<'_>) -> Result<Soak, super::super::Denial> {
    let admitted = session.admitted;
    let super::super::config::Scenario::ResourceSoak { declared, redb } = &admitted.config.scenario else {
        return Err(super::super::Denial::new("scenario-is-not-a-soak"));
    };
    super::super::verify::preflight(session)?;
    let action = super::super::actions::Action::Sample { redb: redb.clone() };
    let mut samples = Vec::new();
    let mut failures = std::collections::BTreeMap::new();
    let start = session.now_ns();
    let span_ns = declared
        .duration_ms
        .saturating_add(declared.interval_ms)
        .saturating_mul(super::super::effects::NS_PER_MS);
    while session.now_ns().saturating_sub(start) <= span_ns {
        let round = session.now_ns();
        // Each round adds at most one sample per member.
        samples.reserve(admitted.config.hosts.len());
        for host in &admitted.config.hosts {
            let at_ns = session.now_ns();
            match sample(&host.node, at_ns, &session.run(host, &action)) {
                Some(sample) => samples.push(sample),
                None => {
                    let entry = failures.entry(host.node.clone()).or_insert(0_u64);
                    *entry = entry.saturating_add(1);
                }
            }
        }
        session.hold_until(super::super::effects::HoldWindow {
            since_ns: round,
            bound_ms: declared.interval_ms,
        });
    }
    let (report, issue) = match super::super::soak::evaluate(declared, &samples) {
        Ok(report) => (Some(report), None),
        Err(issue) => (None, Some(issue.as_str().to_owned())),
    };
    debug_assert!(report.is_some() ^ issue.is_some());
    debug_assert!(session.now_ns() >= start);
    Ok(Soak {
        schema: SCHEMA.into(),
        run_id: admitted.config.run_id.clone(),
        samples,
        failures,
        report,
        issue,
    })
}

/// Splits the action's `Fds=` and `RedbBytes=` lines from the `systemctl show` properties.
pub fn sample(host: &str, at_ns: u64, output: &super::super::ports::Output) -> Option<super::super::soak::Sample> {
    if !output.is_success() {
        return None;
    }
    let mut show = String::new();
    let (mut fds, mut redb) = (None, None);
    for line in output.text().lines() {
        if let Some(count) = line.strip_prefix("Fds=") {
            fds = count.trim().parse().ok();
        } else if let Some(bytes) = line.strip_prefix("RedbBytes=") {
            redb = bytes.trim().parse().ok();
        } else {
            show.push_str(line);
            show.push('\n');
        }
    }
    let fds = fds?;
    let redb_bytes = redb?;
    debug_assert!(!host.is_empty());
    debug_assert!(output.is_success());
    super::super::soak::parse_sample(super::super::soak::SampleInput {
        host,
        at_ns,
        show: &show,
        fds,
        redb_bytes,
    })
    .ok()
}
