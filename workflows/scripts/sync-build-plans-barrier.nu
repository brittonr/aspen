# Node 23 of workflows/sync-build-plans.ncl:
# Fail-closed Freshness Barrier & Failure Retention across all 20 unit2nix plans.
#
# Audits all 20 per-plan receipts collected through Node 22 (Merge). Always retains
# `<run_dir>/freshness-barrier-report.json` and `<run_dir>/sync-build-plans.verdict`.
# If ANY of the 20 plans is missing, unbound, stale, or failed, exits 1 so Lattice
# halts the DAG before Node 24 (Promotion Gate) and Node 25 (Bound Report Write) —
# guaranteeing zero promotion on failure.
#
# Zero Python, zero POSIX.
# r[impl molten.project.modular_nix_flake_and_fast_ci]

use sync-build-plans-catalog.nu [build_plan_catalog extract_run_dir resolve_candidate_commit]

def main [] {
    let stdin_text = ($in | default "")
    let run_dir = (extract_run_dir $stdin_text)
    let meta_path = ($run_dir | path join "run-meta.json")
    let report_path = ($run_dir | path join "freshness-barrier-report.json")
    let verdict_path = ($run_dir | path join "sync-build-plans.verdict")

    if not ($meta_path | path exists) {
        "SYNC_BUILD_PLANS_VERDICT=FAIL\n" | save --force $verdict_path
        print "SYNC_BUILD_PLANS_VERDICT=FAIL"
        print --stderr $"fail-closed: missing run-meta.json at ($meta_path)"
        exit 1
    }

    let meta = (open $meta_path)
    cd $meta.repo_root

    let live_commit = (resolve_candidate_commit)
    let commit_bound = ($live_commit == $meta.candidate_commit)

    let catalog = (build_plan_catalog)
    let results = ($catalog | each {|spec|
        let receipt_path = ($run_dir | path join "plans" $"($spec.id).json")
        if not ($receipt_path | path exists) {
            {
                plan_id: $spec.id
                plan_path: $spec.plan_path
                ok: false
                status: "MISSING"
                plan_sha256: ""
                inputs_b3_sha256: ""
                errors: [$"($spec.plan_path): missing per-plan receipt at ($receipt_path)"]
            }
        } else {
            let rec = (open $receipt_path)
            let bound = (
                (($rec.run_id? | default "") == $meta.run_id)
                and (($rec.candidate_commit? | default "") == $meta.candidate_commit)
                and (($rec.plan_id? | default "") == $spec.id)
                and (($rec.plan_path? | default "") == $spec.plan_path)
            )
            let passed = ($bound and (($rec.status? | default "") == "PASS") and (($rec.errors? | default [] | is-empty)))
            let errs = if not $bound {
                [$"($spec.plan_path): receipt binding mismatch \(run_id/commit/plan_id\)"] | append ($rec.errors? | default [])
            } else {
                $rec.errors? | default []
            }
            {
                plan_id: $spec.id
                plan_path: $spec.plan_path
                ok: $passed
                status: (if $passed { "PASS" } else { "FAIL" })
                plan_sha256: ($rec.plan_sha256? | default "")
                inputs_b3_sha256: ($rec.inputs_b3_sha256? | default "")
                errors: $errs
            }
        }
    })

    let passed_plans = ($results | where {|r| $r.ok })
    let failed_plans = ($results | where {|r| not $r.ok })
    let stale_plan_paths = ($failed_plans | get plan_path)
    let all_ok = ($commit_bound and (($results | length) == 20) and ($failed_plans | is-empty))
    let verdict = if $all_ok { "PASS" } else { "FAIL" }

    let report = {
        schema: "molten.sync-build-plans.freshness-barrier.v1"
        run_id: $meta.run_id
        candidate_commit: $meta.candidate_commit
        live_commit: $live_commit
        commit_bound: $commit_bound
        mode: $meta.mode
        cargo_lock_sha256: $meta.cargo_lock_sha256
        verdict: $verdict
        promotion_allowed: $all_ok
        plans_total: ($results | length)
        plans_passed: ($passed_plans | length)
        plans_failed: ($failed_plans | length)
        stale_plans: $stale_plan_paths
        plans: $results
    }

    $report | to json | save --force $report_path
    $"SYNC_BUILD_PLANS_VERDICT=($verdict)\n" | save --force $verdict_path

    print $"MOLTEN_SYNC_PLANS_RUN_DIR=($run_dir)"
    print $"SYNC_BUILD_PLANS_BARRIER=($verdict)"
    print $"SYNC_BUILD_PLANS_PASSED=($passed_plans | length)/($results | length)"

    if not $all_ok {
        let diag = (
            $failed_plans
            | each {|f| $"  - ($f.plan_path): ($f.errors | str join '; ')" }
            | str join "\n"
        )
        print "SYNC_BUILD_PLANS_VERDICT=FAIL"
        print --stderr $"fail-closed: freshness barrier halted promotion \(commit_bound=($commit_bound), failed=($failed_plans | length)/20\); retained diagnostics at ($report_path)\n($diag)"
        exit 1
    }
}
