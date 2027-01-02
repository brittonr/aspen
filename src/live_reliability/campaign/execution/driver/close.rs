//! Closing a workload campaign: the driver's own history audit, the pinned checker's report, and
//! the teardown and rail receipt that state both.

/// The history and closing files of one campaign.
pub struct Closed {
    pub history: Vec<u8>,
    pub rail_receipt: Vec<u8>,
    pub teardown: Vec<u8>,
    pub reports: std::collections::BTreeMap<String, Vec<u8>>,
    pub readiness: std::collections::BTreeMap<String, Vec<u8>>,
    pub verdict: String,
}

impl super::Run<'_, '_> {
    pub(super) fn close(
        &mut self,
        plan: &crate::live_reliability::generator::OperationPlan,
        document: &crate::live_reliability::history::Document,
        readiness: std::collections::BTreeMap<String, Vec<u8>>,
        (residual_free, recovery_ready): (bool, bool),
    ) -> Result<Closed, super::super::super::Denial> {
        let session = self.session;
        let history_issues: Vec<String> =
            crate::live_reliability::history::validate(&session.admitted.profile, plan, document)
                .err()
                .map(|issue| issue.as_str().to_owned())
                .into_iter()
                .collect();
        for issue in &history_issues {
            self.issues.push(format!("history:{issue}"));
        }
        let violations: Vec<String> =
            self.violations.iter().cloned().collect::<std::collections::BTreeSet<_>>().into_iter().collect();
        self.require(violations.is_empty(), "protocol-violations");
        let history = serde_json::to_vec(document).map_err(encoding)?;
        let value = serde_json::to_value(document).map_err(encoding)?;
        let mut reports = std::collections::BTreeMap::new();
        let verdict = match session.ports.checker.check(&value) {
            Ok(report) => {
                let verdict = report["verdict"].as_str().unwrap_or("none").to_owned();
                reports
                    .insert(session.config().checker_id.clone(), serde_json::to_vec_pretty(&report).map_err(encoding)?);
                verdict
            }
            Err(error) => {
                self.issues.push(format!("checker:{error}"));
                "none".to_owned()
            }
        };
        let facts = super::super::super::retained::Closing {
            residual_free,
            recovery_ready,
            protocol_violations: violations,
            history_issues,
        };
        let (teardown, rail_receipt) = super::super::super::retained::closing(session.config(), &facts)?;
        debug_assert!(!history.is_empty());
        debug_assert!(!rail_receipt.is_empty());
        Ok(Closed {
            history,
            rail_receipt,
            teardown,
            reports,
            readiness,
            verdict,
        })
    }
}

fn encoding(error: serde_json::Error) -> super::super::super::Denial {
    super::super::super::Denial::new(format!("encoding:{error}"))
}
