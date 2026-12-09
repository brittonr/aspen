# Node 2 (Arm 1) of workflows/molten-100x-verify.ncl:
# molten-raft-core & molten-raft-runtime Consensus + QUIC (Iroh) + Redb tests.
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

    let res = (^cargo test --locked -p molten-raft-core -p molten-raft-runtime | complete)
    let ok = ($res.exit_code == 0)
    let tail = ($"($res.stdout)\n($res.stderr)" | lines | last 40 | str join "\n")

    {
        schema: "molten.verify-100x.arm-receipt.v1"
        run_id: $meta.run_id
        candidate_commit: $meta.candidate_commit
        arm: "arm_raft"
        status: (if $ok { "PASS" } else { "FAIL" })
        exit_code: $res.exit_code
        tail: $tail
    } | to json | save --force ($run_dir | path join "arm-raft.json")

    print $"MOLTEN_VERIFY_RUN_DIR=($run_dir)"
    print $"ARM_RAFT=(if $ok { 'PASS' } else { 'FAIL' })"
    if not $ok { exit 1 }
}
