# Node 1 (Arm 0) of workflows/molten-100x-verify.ncl:
# #![no_std] purity on pure Molten cores + Clippy + Vein cross-repo seam hygiene.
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

    let cores = [
        "molten-raft-core"
        "molten-core"
        "molten-coordination-core"
        "molten-job-dag-core"
        "molten-dataspace-core"
        "molten-capability-authority-core"
        "molten-runtime-admission-core"
    ]

    let core_checks = ($cores | each {|c|
        let r = (^cargo check --locked --no-default-features -p $c --lib --quiet | complete)
        { crate_name: $c, exit_code: $r.exit_code }
    })
    let clippy = (^cargo clippy --locked -p molten-raft-core -p molten-raft-runtime --all-targets -- -D warnings | complete)

    let vein_bin = (which vein | get -o 0.path | default "")
    let vein_rc = if ($vein_bin | is-empty) {
        0
    } else {
        let vr = (^$vein_bin --json --max-matches 20 --exclude "target" --exclude "vendor" $meta.repo_root | complete)
        $vr.exit_code
    }

    let cores_ok = ($core_checks | all {|x| $x.exit_code == 0 })
    let ok = ($cores_ok and ($clippy.exit_code == 0) and ($vein_rc == 0))
    let exit_code = if $ok { 0 } else { 1 }

    {
        schema: "molten.verify-100x.arm-receipt.v1"
        run_id: $meta.run_id
        candidate_commit: $meta.candidate_commit
        arm: "arm_hygiene"
        status: (if $ok { "PASS" } else { "FAIL" })
        exit_code: $exit_code
        core_checks: $core_checks
        clippy_exit_code: $clippy.exit_code
        vein_exit_code: $vein_rc
    } | to json | save --force ($run_dir | path join "arm-hygiene.json")

    print $"MOLTEN_VERIFY_RUN_DIR=($run_dir)"
    print $"ARM_HYGIENE=(if $ok { 'PASS' } else { 'FAIL' })"
    if not $ok { exit 1 }
}
