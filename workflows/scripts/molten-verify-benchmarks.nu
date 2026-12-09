# Node 3 (Arm 2) of workflows/molten-100x-verify.ncl:
# Executes benchmarks/molten-100x/run.nu and binds its BLAKE3 report_digest.
# Zero Python, zero POSIX.

def extract_run_dir [stdin_text: string] {
    let matches = (
        $stdin_text
        | parse -r 'MOLTEN_VERIFY_RUN_DIR=(?P<dir>[^\s"\\]+)'
        | get dir
        | uniq
    )
    if ($matches | length) != 1 {
        error make { msg: $"fail-closed: expected 1 MOLTEN_VERIFY_RUN_DIR on stdin, got ($matches | to json -r)" }
    }
    $matches | first
}

def main [] {
    let stdin_text = ($in | default "")
    let run_dir = (extract_run_dir $stdin_text)
    let meta = (open ($run_dir | path join "run-meta.json"))
    cd $meta.repo_root

    let bench_report = ($run_dir | path join "molten-100x-bench.json")
    let res = (^nu "benchmarks/molten-100x/run.nu" --out $bench_report | complete)
    let digest = if ($bench_report | path exists) {
        (open $bench_report).report_digest? | default ""
    } else {
        ""
    }
    let ok = ($res.exit_code == 0) and (not ($digest | is-empty))

    {
        schema: "molten.verify-100x.arm-receipt.v1"
        run_id: $meta.run_id
        candidate_commit: $meta.candidate_commit
        arm: "arm_benchmarks"
        status: (if $ok { "PASS" } else { "FAIL" })
        exit_code: (if $ok { 0 } else { 1 })
        report_path: $bench_report
        report_digest: $digest
    } | to json | save --force ($run_dir | path join "arm-benchmarks.json")

    print $"MOLTEN_VERIFY_RUN_DIR=($run_dir)"
    print $"ARM_BENCHMARKS=(if $ok { 'PASS' } else { 'FAIL' })"
    if not $ok { exit 1 }
}
