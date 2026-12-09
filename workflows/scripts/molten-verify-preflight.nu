# Node 0 of workflows/molten-100x-verify.ncl: Preflight & candidate commit binding.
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
    error make { msg: "fail-closed: unable to resolve candidate commit via jj or git" }
}

def main [] {
    let repo_root = ($env.MOLTEN_REPO_ROOT? | default (pwd) | str trim)
    cd $repo_root

    let commit = (resolve_candidate_commit)
    let run_id = $"molten-verify-(date now | format date '%Y%m%dT%H%M%S%f')-($nu.pid)"
    let base_dir = ($env.MOLTEN_VERIFY_RUN_BASE? | default ($repo_root | path join "target" "molten-100x-verify") | str trim)
    let run_dir = ($env.MOLTEN_VERIFY_RUN_DIR? | default ($base_dir | path join $run_id) | str trim)
    mkdir $run_dir

    # Enforce zero .py/.sh files under benchmarks/molten-100x and workflows/.
    let forbidden = (
        glob "benchmarks/molten-100x/**/*.{py,sh}"
        | append (glob "workflows/**/*.{py,sh}")
    )
    if not ($forbidden | is-empty) {
        error make { msg: $"fail-closed: forbidden Python/POSIX files detected: ($forbidden | to json -r)" }
    }

    let started_ms = ((date now | into int) // 1000000)
    {
        schema: "molten.verify-100x.run-meta.v1"
        run_id: $run_id
        candidate_commit: $commit
        run_dir: $run_dir
        repo_root: $repo_root
        started_epoch_ms: $started_ms
    } | to json | save --force ($run_dir | path join "run-meta.json")

    print $"MOLTEN_VERIFY_RUN_DIR=($run_dir)"
    print $"MOLTEN_VERIFY_RUN_ID=($run_id)"
    print "MOLTEN_VERIFY_PREFLIGHT=PASS"
}
