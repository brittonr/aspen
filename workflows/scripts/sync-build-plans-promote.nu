# Node 24 of workflows/sync-build-plans.ncl:
# Atomic Promotion & Final Receipt Gate.
#
# Executes ONLY after Node 23 (Freshness Barrier) succeeds across all 20 plans.
# - In `check` mode (default): performs zero workspace mutations and emits the verified
#   20-plan JSON receipt for Node 25 (capability-bound report file write).
# - In `sync` mode: re-verifies every staged plan (and `.inputs.b3`) SHA-256 digest matches
#   its barrier-approved receipt, then atomically promotes staged files into the workspace.
#
# Zero Python, zero POSIX.
# r[impl molten.project.modular_nix_flake_and_fast_ci]

use sync-build-plans-catalog.nu [build_plan_catalog extract_run_dir resolve_candidate_commit sha256_file]

def main [] {
    let stdin_text = ($in | default "")
    let run_dir = (extract_run_dir $stdin_text)
    let meta_path = ($run_dir | path join "run-meta.json")
    let barrier_path = ($run_dir | path join "freshness-barrier-report.json")
    let receipt_path = ($run_dir | path join "promotion-receipt.json")

    if (not ($meta_path | path exists)) or (not ($barrier_path | path exists)) {
        print --stderr $"fail-closed: missing run-meta.json or freshness-barrier-report.json in ($run_dir)"
        exit 1
    }

    let meta = (open $meta_path)
    let barrier = (open $barrier_path)
    cd $meta.repo_root

    let live_commit = (resolve_candidate_commit)
    if (
        ($barrier.verdict? | default "FAIL") != "PASS"
        or (not ($barrier.promotion_allowed? | default false))
        or (($barrier.plans_passed? | default 0) != 20)
        or (($barrier.plans_failed? | default 1) != 0)
        or ($live_commit != $meta.candidate_commit)
    ) {
        print --stderr $"fail-closed: promotion gate refused unapproved barrier state \(verdict=($barrier.verdict? | default 'UNKNOWN'), passed=($barrier.plans_passed? | default 0)\)"
        exit 1
    }

    let catalog = (build_plan_catalog)
    mut promoted_files = []

    if $meta.mode == "sync" {
        # Phase A: verify every staged artifact exists and matches its barrier-approved SHA-256 before moving anything.
        for spec in $catalog {
            let plan_rec = (open ($run_dir | path join "plans" $"($spec.id).json"))
            let staged_plan = ($plan_rec.staged_plan_file? | default "")
            if ($staged_plan | is-empty) or (not ($staged_plan | path exists)) {
                print --stderr $"fail-closed: missing staged plan for ($spec.plan_path)"
                exit 1
            }
            if (sha256_file $staged_plan) != ($plan_rec.plan_sha256? | default "") {
                print --stderr $"fail-closed: staged plan digest changed after barrier for ($spec.plan_path)"
                exit 1
            }
            if not ($spec.inputs_b3_path | is-empty) {
                let staged_b3 = ($plan_rec.staged_b3_file? | default "")
                if ($staged_b3 | is-empty) or (not ($staged_b3 | path exists)) {
                    print --stderr $"fail-closed: missing staged inputs.b3 for ($spec.inputs_b3_path)"
                    exit 1
                }
                if (sha256_file $staged_b3) != ($plan_rec.inputs_b3_sha256? | default "") {
                    print --stderr $"fail-closed: staged inputs.b3 digest changed after barrier for ($spec.inputs_b3_path)"
                    exit 1
                }
            }
        }

        # Phase B: promote all 20 staged plans (and 17 staged inputs.b3 files).
        for spec in $catalog {
            let plan_rec = (open ($run_dir | path join "plans" $"($spec.id).json"))
            let dest_plan = ($meta.repo_root | path join $spec.plan_path)
            mkdir ($dest_plan | path dirname)
            cp --force $plan_rec.staged_plan_file $dest_plan
            $promoted_files = ($promoted_files | append $spec.plan_path)

            if not ($spec.inputs_b3_path | is-empty) {
                let dest_b3 = ($meta.repo_root | path join $spec.inputs_b3_path)
                mkdir ($dest_b3 | path dirname)
                cp --force $plan_rec.staged_b3_file $dest_b3
                $promoted_files = ($promoted_files | append $spec.inputs_b3_path)
            }
        }
    }

    let final_report = {
        schema: "molten.sync-build-plans.report.v1"
        verdict: "PASS"
        run_id: $meta.run_id
        candidate_commit: $meta.candidate_commit
        mode: $meta.mode
        cargo_lock_sha256: $meta.cargo_lock_sha256
        plans_verified: 20
        promoted: ($meta.mode == "sync")
        promoted_file_count: ($promoted_files | length)
        promoted_files: $promoted_files
        run_dir: $run_dir
        plans: ($barrier.plans | each {|p|
            {
                plan_id: $p.plan_id
                plan_path: $p.plan_path
                status: $p.status
                plan_sha256: $p.plan_sha256
                inputs_b3_sha256: $p.inputs_b3_sha256
            }
        })
    }

    $final_report | to json | save --force $receipt_path
    # Stdout flows directly into Node 25 (capability-bound file write to report root).
    print ($final_report | to json)
}
