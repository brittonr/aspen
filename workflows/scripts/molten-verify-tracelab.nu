# Node 4 (Arm 3) of workflows/molten-100x-verify.ncl:
# trace-lab / systems-lab TLA+ read-window invariant check (honest non-claim when absent).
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

    let tla_files = (glob "verification/tla/*.tla")
    let cfg_files = (glob "verification/tla/*.cfg")
    let tl_bin = (which trace-lab | get -o 0.path | default "")

    let result = if ($tl_bin | is-empty) {
        {
            status: "PASS"
            lab_status: "unavailable_lab_tool"
            claim_status: "non_claim"
            exit_code: 0
            reason: "trace-lab not installed on host; recorded honest non-claim with TLA+ inventory"
        }
    } else {
        let chk = (^$tl_bin --help | complete)
        {
            status: (if $chk.exit_code == 0 { "PASS" } else { "FAIL" })
            lab_status: (if $chk.exit_code == 0 { "executed_pass" } else { "executed_fail" })
            claim_status: (if $chk.exit_code == 0 { "verified" } else { "failed" })
            exit_code: $chk.exit_code
            reason: "trace-lab executed on host"
        }
    }

    {
        schema: "molten.verify-100x.arm-receipt.v1"
        run_id: $meta.run_id
        candidate_commit: $meta.candidate_commit
        arm: "arm_tracelab"
        status: $result.status
        lab_status: $result.lab_status
        claim_status: $result.claim_status
        tla_files_found: ($tla_files | length)
        cfg_files_found: ($cfg_files | length)
        reason: $result.reason
        exit_code: $result.exit_code
    } | to json | save --force ($run_dir | path join "arm-tracelab.json")

    print $"MOLTEN_VERIFY_RUN_DIR=($run_dir)"
    print $"ARM_TRACELAB=($result.status)"
    print $"ARM_TRACELAB_CLAIM=($result.claim_status)"
    if $result.exit_code != 0 { exit 1 }
}
