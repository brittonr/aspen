pub(super) struct Paths {
    pub expected: std::path::PathBuf,
    pub evidence: std::path::PathBuf,
    pub checker: std::path::PathBuf,
    pub reference_checker: Option<std::path::PathBuf>,
    pub work_root: std::path::PathBuf,
    pub ledger: std::path::PathBuf,
    pub receipt: std::path::PathBuf,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct ExpectedInput {
    profile: molten::live_reliability::profile::Register,
    plan: molten::live_reliability::generator::OperationPlan,
    fault: molten::live_reliability::evidence::ExpectedFault,
    identities: std::collections::BTreeMap<String, String>,
    endpoints: std::collections::BTreeSet<String>,
    max_events: usize,
    max_witness_bytes: usize,
    max_recovery_ms: u64,
    readiness: std::collections::BTreeMap<String, molten::live_reliability::evidenceproof::ExpectedReadiness>,
}

pub(super) fn run(paths: Paths) -> molten::failures::Result<()> {
    let input: ExpectedInput = super::read(&paths.expected)?;
    let admitted = molten::live_reliability::profile::admit(&input.profile)
        .map_err(|issue| molten::failures::Failure::invalid_harness(format!("profile-denied:{issue:?}")))?;
    let evidence = read_evidence(&paths.evidence, &admitted)?;
    molten::live_reliability::generator::validate_plan(&admitted, &input.plan)
        .map_err(|issue| molten::failures::Failure::invalid_harness(format!("plan-denied:{issue:?}")))?;
    let checker = super::read(&paths.checker)?;
    let reference = paths.reference_checker.as_deref().map(super::read).transpose()?;
    let (checked, reference_checked) =
        super::checked(&checker, reference.as_ref(), &evidence.history, &paths.work_root)?;
    let expected = molten::live_reliability::evidence::Expected {
        admitted,
        plan: input.plan,
        fault: input.fault,
        identities: input.identities,
        endpoints: input.endpoints,
        max_events: input.max_events,
        max_witness_bytes: input.max_witness_bytes,
        max_recovery_ms: input.max_recovery_ms,
        checked,
        reference_checked,
        readiness: input.readiness,
    };
    let receipt = molten::live_reliability::evidence::import(&expected, &evidence)
        .map_err(|issue| molten::failures::Failure::invalid_harness(format!("evidence-denied:{issue:?}")))?;
    let ledger = molten::journal::open_capability_ledger_root(&paths.ledger)?;
    molten::live_reliability::evidence::persist(&ledger, &receipt)?;
    let text = molten::codec::to_text(&receipt.value)?;
    std::fs::write(&paths.receipt, text).map_err(molten::failures::Failure::from)?;
    println!(
        "live reliability status={} verdict={} receipt={} production-admitted=false",
        receipt.status, receipt.verdict, receipt.receipt_ref
    );
    debug_assert!(!receipt.receipt_ref.is_empty());
    debug_assert!(paths.receipt.exists());
    Ok(())
}

/// `observed.json` read under the bound its admitted profile's evidence bytes allow.
// r[impl molten.testing.live_reliability_import_bounds]
fn read_evidence(
    path: &std::path::Path,
    admitted: &molten::live_reliability::profile::Admitted,
) -> molten::failures::Result<molten::live_reliability::evidence::Observed> {
    let limit_bytes = molten::live_reliability::evidence::max_input_bytes(admitted.profile().evidence.max_bytes);
    super::read_bounded(path, limit_bytes)
}

/// History-carrying inputs are read under the admitted profile's evidence bound, not a fixed frame.
#[cfg(test)]
mod tests {
    /// Above the former fixed 16 MiB frame, below the catch-up bound, above a 1 MiB profile's
    /// bound.
    const LARGE_HISTORY_BYTES: usize = 17 * 1_048_576;

    fn register(max_bytes: u64) -> molten::live_reliability::profile::Register {
        let reference = format!("blake3:{}", "a".repeat(64));
        serde_json::from_value(serde_json::json!({
            "schema":"molten.live-register-profile.v1","group":"live-register-group","service":"service-registry",
            "keys":["live-register"],"initial_value":null,"values":[1,2,3,4,5,6,7,8],"generator_ref":reference,
            "adapter_ref":reference,"model_ref":reference,"outcome_ref":reference,"seed":41,"read_weight":1,
            "write_weight":15,"clients":["client-a","client-b","client-c","client-d"],
            "endpoints":["endpoint-a","endpoint-b","endpoint-c"],"concurrency":4,"operations":3072,
            "control_operations":256,"consistency_model":"register","recovery":{"timeout_ms":60000,
            "stable_membership_observations":3,"require_all_endpoint_reads":true},"evidence":{
            "max_attempts_per_operation":1,"max_events":8192,"max_uncertain":512,"max_bytes":max_bytes,
            "checker_states":1000000,"checker_branches":10000000,"checker_memo_bytes":134217728,
            "checker_reductions":1000000}}))
        .expect("register profile")
    }

    fn large_history() -> serde_json::Value {
        serde_json::json!({ "events": [], "padding": "h".repeat(LARGE_HISTORY_BYTES) })
    }

    // r[verify molten.testing.live_reliability_import_bounds]
    #[test]
    fn observed_input_is_read_under_its_profile_bound() {
        let workspace = crate::test_support::process_workspace("reliability-import-input").expect("owned workspace");
        let path = workspace.join("observed.json");
        let observed = serde_json::json!({"identities":{},"profile_ref":"","plan_ref":"","history":large_history(),
            "report":{},"reference_report":null,"faults":[],"recovery":[],"readiness":{},"teardown":false,"non_claims":[]});
        std::fs::write(&path, serde_json::to_vec_pretty(&observed).expect("observed bytes")).expect("write observed");
        assert!(std::fs::metadata(&path).expect("observed metadata").len() > 16 * 1_048_576);

        let catch_up = molten::live_reliability::profile::admit(&register(16_777_216)).expect("catch-up profile");
        let evidence = super::read_evidence(&path, &catch_up).expect("catch-up evidence bound admits it");
        assert_eq!(evidence.history["padding"].as_str().map(str::len), Some(LARGE_HISTORY_BYTES));

        let small = molten::live_reliability::profile::admit(&register(1_048_576)).expect("1 MiB profile");
        let denied = super::read_evidence(&path, &small).expect_err("1 MiB profile bound denies it");
        assert!(denied.to_string().contains("input-frame-bound"), "{denied}");
    }

    /// A retained campaign directory whose members other than the product profile are minimal.
    fn campaign(label: &str) -> (crate::test_support::ProcessWorkspace, std::path::PathBuf, cap_std::fs::Dir) {
        let workspace = crate::test_support::process_workspace(label).expect("owned workspace");
        let directory = workspace.join("campaign");
        std::fs::create_dir(&directory).expect("campaign directory");
        for name in [
            "profile.json",
            "targets.json",
            "operation-plan.json",
            "source-artifact.json",
            "live-receipt.json",
            "teardown.json",
            "history.json",
        ] {
            std::fs::write(directory.join(name), b"{}").expect("write campaign member");
        }
        let root = cap_std::fs::Dir::open_ambient_dir(&directory, cap_std::ambient_authority()).expect("open campaign");
        (workspace, directory, root)
    }

    fn write_profile(directory: &std::path::Path, max_bytes: u64) {
        let bytes = serde_json::to_vec(&register(max_bytes)).expect("profile bytes");
        std::fs::write(directory.join("product-profile.json"), bytes).expect("write product profile");
    }

    // r[verify molten.testing.live_reliability_import_bounds]
    #[test]
    fn intake_reads_a_retained_history_under_its_profile_bound() {
        let (_workspace, directory, root) = campaign("reliability-intake-input");
        std::fs::write(directory.join("history.json"), serde_json::to_vec(&large_history()).expect("history bytes"))
            .expect("write history");
        write_profile(&directory, 16_777_216);
        let campaign = super::super::intake::load(&root).expect("catch-up document bound admits the history");
        assert!(campaign.history.len() > 16 * 1_048_576);

        write_profile(&directory, 1_048_576);
        let denied = super::super::intake::load(&root).expect_err("1 MiB profile bound denies the history");
        assert!(denied.to_string().contains("history.json"), "{denied}");
    }

    // r[verify molten.testing.live_reliability_import_bounds]
    #[test]
    fn intake_keeps_at_most_two_reports_worth_of_bytes() {
        let (_workspace, directory, root) = campaign("reliability-intake-reports");
        write_profile(&directory, 1_048_576);
        // Each within the 1 MiB profile's 3 MiB document bound; two fit its 6 MiB report total.
        let report = vec![b' '; 5 * 1_048_576 / 2];
        for checker in ["primary", "reference"] {
            std::fs::write(directory.join(format!("report-{checker}.json")), &report).expect("write report");
        }
        assert_eq!(super::super::intake::load(&root).expect("two reports fit").reports.len(), 2);

        std::fs::write(directory.join("report-third.json"), &report).expect("write third report");
        let denied = super::super::intake::load(&root).expect_err("a third report exceeds the total");
        assert!(denied.to_string().contains("report-"), "{denied}");
    }
}
