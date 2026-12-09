# Node 6 of workflows/molten-100x-verify.ncl:
# Fail-closed MOLTEN_100X_VERDICT=PASS|FAIL fan-in gate.
# Zero Python, zero POSIX.

def resolve_candidate_commit [] {
    let jj_res = (^jj log -r "@" -n 1 --no-graph -T "commit_id" | complete)
    if ($jj_res.exit_code == 0) and (not ($jj_res.stdout | str trim | is-empty)) {
        return ($jj_res.stdout | str trim)
    }
    let git_res = (^git rev-parse HEAD | complete)
    if ($git_res.exit_code == 0) and (not ($git_res.stdout | str trim | is-empty)) {
        return ($git_res.stdout | str trim)
    }
    ""
}

def main [] {
    let stdin_text = ($in | default "")
    let matches = (
        $stdin_text
        | parse -r 'MOLTEN_VERIFY_RUN_DIR=(?P<dir>[^\s"\\]+)'
        | get dir
        | uniq
    )
    if ($matches | length) != 1 {
        print "MOLTEN_100X_VERDICT=FAIL"
        print --stderr $"fail-closed: expected 1 unique MOLTEN_VERIFY_RUN_DIR on stdin, got ($matches | to json -r)"
        exit 1
    }
    let run_dir = ($matches | first)
    let meta_path = ($run_dir | path join "run-meta.json")
    let verdict_txt = ($run_dir | path join "molten-100x.verdict")
    let verdict_json = ($run_dir | path join "molten-100x-verdict.json")

    if not ($meta_path | path exists) {
        "MOLTEN_100X_VERDICT=FAIL\n" | save --force $verdict_txt
        print "MOLTEN_100X_VERDICT=FAIL"
        exit 1
    }
    let meta = (open $meta_path)
    cd $meta.repo_root
    let live_commit = (resolve_candidate_commit)
    if ($live_commit | is-empty) or ($live_commit != $meta.candidate_commit) {
        "MOLTEN_100X_VERDICT=FAIL\n" | save --force $verdict_txt
        print "MOLTEN_100X_VERDICT=FAIL"
        print --stderr $"fail-closed: live commit ($live_commit) != bound candidate ($meta.candidate_commit)"
        exit 1
    }

    let required_arms = [
        { arm: "arm_hygiene", file: "arm-hygiene.json" }
        { arm: "arm_raft", file: "arm-raft.json" }
        { arm: "arm_benchmarks", file: "arm-benchmarks.json" }
        { arm: "arm_tracelab", file: "arm-tracelab.json" }
    ]

    let arm_results = ($required_arms | each {|spec|
        let p = ($run_dir | path join $spec.file)
        if not ($p | path exists) {
            { arm: $spec.arm, ok: false, reason: $"missing receipt ($p)" }
        } else {
            let rec = (open $p)
            let bound = (
                (($rec.run_id? | default "") == $meta.run_id)
                and (($rec.candidate_commit? | default "") == $meta.candidate_commit)
                and (($rec.arm? | default "") == $spec.arm)
            )
            let passed = ($bound and (($rec.exit_code? | default 1) == 0) and (($rec.status? | default "") == "PASS"))
            {
                arm: $spec.arm
                ok: $passed
                reason: (if $passed { "ok" } else if not $bound { "receipt binding mismatch" } else { $"arm failed \(exit_code=($rec.exit_code? | default (-1))\)" })
            }
        }
    })

    let bench_report_path = ($run_dir | path join "molten-100x-bench.json")
    let bench_arm_path = ($run_dir | path join "arm-benchmarks.json")
    let bench_ok = if ($bench_report_path | path exists) and ($bench_arm_path | path exists) {
        let rep = (open $bench_report_path)
        let arm_rec = (open $bench_arm_path)
        (
            (($rep.schema? | default "") == "molten.100x.benchmark-report.v1")
            and (($rep.verdict? | default "") == "PASS")
            and (($rep.report_digest? | default "") == ($arm_rec.report_digest? | default ""))
            and (not (($rep.report_digest? | default "") | is-empty))
        )
    } else {
        false
    }

    let failed_arms = ($arm_results | where {|r| not $r.ok })
    let all_ok = (($failed_arms | is-empty) and $bench_ok)
    let verdict = if $all_ok { "PASS" } else { "FAIL" }

    {
        schema: "molten.verify-100x.verdict.v1"
        run_id: $meta.run_id
        candidate_commit: $meta.candidate_commit
        verdict: $verdict
        benchmark_report_bound: $bench_ok
        arms: $arm_results
    } | to json | save --force $verdict_json
    $"MOLTEN_100X_VERDICT=($verdict)\n" | save --force $verdict_txt

    print $"MOLTEN_VERIFY_RUN_DIR=($run_dir)"
    print $"MOLTEN_100X_VERDICT=($verdict)"
    if not $all_ok {
        print --stderr $"fail-closed: molten-100x-verify failed arms=($failed_arms | to json -r) bench_ok=($bench_ok)"
        exit 1
    }
}
