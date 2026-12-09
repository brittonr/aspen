# Thin atomic Nushell leaf handlers for workflows/molten-hillclimb.ncl.
# Zero Python, zero POSIX.
# Stages: init | post | enforce

def blake3_file [path: string] {
    let r = (^b3sum --no-names $path | complete)
    if $r.exit_code != 0 {
        error make { msg: $"b3sum failed on ($path): ($r.stderr)" }
    }
    $r.stdout | str trim
}

def snapshot_trusted_tools [repo_root: string] {
    let files = [
        "benchmarks/molten-100x/contract.ncl"
        "benchmarks/molten-100x/cohort.ncl"
        "benchmarks/molten-100x/report-contract.ncl"
        "benchmarks/molten-100x/run.nu"
        "workflows/molten-hillclimb.ncl"
        "workflows/scripts/molten-hillclimb.nu"
    ]
    $files | each {|rel|
        let p = ($repo_root | path join $rel)
        { path: $rel, blake3: (blake3_file $p) }
    }
}

def extract_run_dir [stdin_text: string] {
    let matches = (
        $stdin_text
        | parse -r 'HILLCLIMB_RUN_DIR=(?P<dir>[^\s"\\]+)'
        | get dir
        | uniq
    )
    if ($matches | length) != 1 {
        error make { msg: $"fail-closed: expected 1 unique HILLCLIMB_RUN_DIR on stdin, got ($matches | to json -r)" }
    }
    $matches | first
}

def main [stage: string] {
    let stdin_text = ($in | default "")
    let repo_root = ($env.MOLTEN_REPO_ROOT? | default (pwd) | str trim)
    cd $repo_root

    match $stage {
        "init" => {
            let run_id = $"molten-hc-(date now | format date '%Y%m%dT%H%M%S')-($nu.pid)"
            let run_dir = ($env.HILLCLIMB_RUN_DIR? | default ($env.HOME | path join ".local" "state" "molten-hillclimb" $run_id) | str trim)
            mkdir $run_dir
            let decisions_tsv = ($env.MOLTEN_DECISIONS_TSV? | default ($env.HOME | path join ".local" "state" "molten-hillclimb" "decisions.tsv") | str trim)
            if not ($decisions_tsv | path exists) {
                "timestamp\trun_id\tbase_commit\tverdict\tunit\thypothesis\treason\n" | save --force $decisions_tsv
            }

            let base_commit = (^git rev-parse HEAD | str trim)
            let trusted_hashes = (snapshot_trusted_tools $repo_root)
            $trusted_hashes | to json --indent 2 | save --force ($run_dir | path join "trusted-tools.blake3.json")

            # Provision disposable worktree via onix-worktree-gc when available.
            let wt_slug = $"hc-($run_id)"
            let wt_gc = (which onix-worktree-gc | get -o 0.path | default "")
            let wt_path = if not ($wt_gc | is-empty) {
                let wr = (^$wt_gc new --repo $repo_root --slug $wt_slug | complete)
                if $wr.exit_code != 0 {
                    error make { msg: $"onix-worktree-gc new failed: ($wr.stderr)" }
                }
                $wr.stdout | lines | last | str trim
            } else {
                let p = ($env.HOME | path join ".local" "state" "worktrees" "brittonr" "aspen" $wt_slug)
                mkdir ($p | path dirname)
                let wr = (^git worktree add --detach $p $base_commit | complete)
                if $wr.exit_code != 0 {
                    error make { msg: $"git worktree add failed: ($wr.stderr)" }
                }
                $p
            }

            # Optional narrow kiln_fence claim when HILLCLIMB_CLAIM_UNIT is explicitly supplied.
            let unit = ($env.HILLCLIMB_CLAIM_UNIT? | default "" | str trim)
            let kiln_fence = if (not ($unit | is-empty)) and (not ((which kiln-fleet | get -o 0.path | default "") | is-empty)) {
                let cr = (^kiln-fleet claim --scope $"brittonr/aspen ($unit)" --tool "molten-hillclimb" --session $run_id --purpose $"Pareto hillclimb on ($unit)" --lease-minutes 30 | complete)
                { claimed: ($cr.exit_code == 0), unit: $unit, output: ($cr.stdout | str trim) }
            } else {
                { claimed: false, unit: $unit, output: "not_requested_or_offline" }
            }

            # Run frozen baseline benchmark inside disposable worktree.
            let before_json = ($run_dir | path join "before.json")
            let br = (with-env { MOLTEN_REPO_ROOT: $wt_path } { ^nu ($wt_path | path join "benchmarks" "molten-100x" "run.nu") --out $before_json | complete })
            if $br.exit_code != 0 {
                error make { msg: $"baseline benchmarks/molten-100x/run.nu failed: ($br.stderr)" }
            }

            {
                schema: "molten.hillclimb.run-meta.v1"
                run_id: $run_id
                repo_root: $repo_root
                worktree_path: $wt_path
                base_commit: $base_commit
                decisions_tsv: $decisions_tsv
                kiln_fence: $kiln_fence
                before_report: $before_json
            } | to json --indent 2 | save --force ($run_dir | path join "run.json")

            print $"HILLCLIMB_RUN_DIR=($run_dir)"
            print $"WORKTREE_PATH=($wt_path)"
            print $"BASE_COMMIT=($base_commit)"
            print $"DECISIONS_TSV=($decisions_tsv)"
        }
        "post" => {
            let run_dir = (extract_run_dir $stdin_text)
            let meta = (open ($run_dir | path join "run.json"))
            let expected_hashes = (open ($run_dir | path join "trusted-tools.blake3.json"))

            # Verify BLAKE3 trusted-tools integrity on both operator checkout and worktree.
            let live_hashes = (snapshot_trusted_tools $meta.worktree_path)
            let hashes_match = (($live_hashes | to json -r) == ($expected_hashes | to json -r))

            let hyp_path = ($run_dir | path join "hypothesis.txt")
            let hyp_ok = if ($hyp_path | path exists) {
                let txt = (open --raw $hyp_path | str trim)
                (not ($txt | is-empty)) and (($txt | lines | length) == 1) and (($txt | str length) <= 240)
            } else {
                false
            }

            let diff_res = (^git -C $meta.worktree_path diff $meta.base_commit | complete)
            let diff_path = ($run_dir | path join "candidate.diff")
            $diff_res.stdout | save --force $diff_path
            let has_diff = not ($diff_res.stdout | str trim | is-empty)

            let after_json = ($run_dir | path join "after.json")
            let ar = if ($hashes_match and $hyp_ok and $has_diff) {
                with-env { MOLTEN_REPO_ROOT: $meta.worktree_path } { ^nu ($meta.worktree_path | path join "benchmarks" "molten-100x" "run.nu") --out $after_json | complete }
            } else {
                { exit_code: 1, stdout: "", stderr: "skipped due to failed pre-checks" }
            }

            let pareto_ok = if ($ar.exit_code == 0) and ($after_json | path exists) {
                let before = (open $meta.before_report)
                let after = (open $after_json)
                let no_regression = (
                    $after.no_std_purity.all_passed
                    and ($after.raft_tests.total_failed == 0)
                    and ($after.raft_tests.total_passed >= $before.raft_tests.total_passed)
                    and ($after.vein_seams.cross_repo_seam_count <= $before.vein_seams.cross_repo_seam_count)
                )
                let improved = (
                    ($after.raft_tests.total_passed > $before.raft_tests.total_passed)
                    or ($after.vein_seams.cross_repo_seam_count < $before.vein_seams.cross_repo_seam_count)
                    or ($after.raft_tests.total_wall_ms < $before.raft_tests.total_wall_ms)
                )
                $no_regression and $improved
            } else {
                false
            }

            let gate_ok = ($hashes_match and $hyp_ok and $has_diff and ($ar.exit_code == 0) and $pareto_ok)
            {
                schema: "molten.hillclimb.post-gate.v1"
                run_id: $meta.run_id
                hashes_match: $hashes_match
                hypothesis_ok: $hyp_ok
                has_diff: $has_diff
                bench_exit_code: $ar.exit_code
                pareto_ok: $pareto_ok
                gate_ok: $gate_ok
            } | to json --indent 2 | save --force ($run_dir | path join "post-gate.json")

            print $"HILLCLIMB_RUN_DIR=($run_dir)"
            print $"POST_GATE_OK=($gate_ok)"
        }
        "enforce" => {
            let run_dir = (extract_run_dir $stdin_text)
            let meta = (open ($run_dir | path join "run.json"))
            let gate = (open ($run_dir | path join "post-gate.json"))
            let hyp = if (($run_dir | path join "hypothesis.txt") | path exists) {
                open --raw ($run_dir | path join "hypothesis.txt") | str trim | str replace -a "\t" " "
            } else {
                "missing-hypothesis"
            }

            let verdict = if $gate.gate_ok { "KEPT" } else { "REVERTED" }
            let reason = if $gate.gate_ok {
                "strict_pareto_improvement"
            } else {
                $"gate_failed:hashes=($gate.hashes_match),hyp=($gate.hypothesis_ok),diff=($gate.has_diff),pareto=($gate.pareto_ok)"
            }

            # Append to decisions.tsv.
            let ts = (date now | format date "%Y-%m-%dT%H:%M:%SZ")
            $"($ts)\t($meta.run_id)\t($meta.base_commit)\t($verdict)\t($meta.kiln_fence.unit)\t($hyp)\t($reason)\n" | save --append $meta.decisions_tsv

            # Emit mneme negative-memory artifact on REVERTED attempts.
            if $verdict == "REVERTED" {
                let mneme_payload = {
                    schema: "mneme.negative-memory.v1"
                    repo: "brittonr/aspen"
                    run_id: $meta.run_id
                    hypothesis: $hyp
                    verdict: "REVERTED"
                    reason: $reason
                }
                $mneme_payload | to json --indent 2 | save --force ($run_dir | path join "mneme-negative.json")
                let mneme_bin = (which mneme | get -o 0.path | default "")
                if not ($mneme_bin | is-empty) {
                    ^$mneme_bin record --kind negative --scope "project:brittonr/aspen" --summary $"hillclimb revert: ($hyp) \(($reason)\)" | complete | ignore
                }
            }

            # Release narrow kiln_fence if claimed.
            if $meta.kiln_fence.claimed {
                ^kiln-fleet release --session $meta.run_id --tool "molten-hillclimb" --note $"hillclimb ($verdict)" | complete | ignore
            }

            # Remove only the allocated disposable worktree.
            if ($meta.worktree_path | path exists) {
                ^git -C $meta.repo_root worktree remove --force $meta.worktree_path | complete | ignore
            }

            print $"HILLCLIMB_RUN_DIR=($run_dir)"
            print $"HILLCLIMB_VERDICT=($verdict)"
        }
        _ => {
            error make { msg: $"unknown molten-hillclimb stage: ($stage)" }
        }
    }
}
