# Thin atomic Nushell leaf handlers for workflows/molten-arena.ncl (12-node multi-model arena).
# Target architectural Molten Cairn breakthroughs:
#   - fence-guest-placement-ownership
#   - upgrade-multiplexed-iroh-mesh-transport
#   - unify-live-fabric-control-and-data-plane
#   - build-fabric-wasm-sdk-and-effect-runtime
# Zero Python, zero POSIX.
# Stages: frame | judge | verify | fail

def blake3_file [path: string] {
    let r = (^b3sum --no-names $path | complete)
    if $r.exit_code != 0 {
        error make { msg: $"b3sum failed on ($path): ($r.stderr)" }
    }
    $r.stdout | str trim
}

def extract_run_dir [stdin_text: string] {
    let matches = (
        $stdin_text
        | parse -r 'ARENA_RUN_DIR=(?P<dir>[^\s"\\]+)'
        | get dir
        | uniq
    )
    if ($matches | length) != 1 {
        error make { msg: $"fail-closed: expected 1 unique ARENA_RUN_DIR on stdin, got ($matches | to json -r)" }
    }
    $matches | first
}

def provision_worktree [repo_root: string, base_commit: string, slug: string] {
    let wt_gc = (which onix-worktree-gc | get -o 0.path | default "")
    if not ($wt_gc | is-empty) {
        let r = (^$wt_gc new --repo $repo_root --slug $slug | complete)
        if $r.exit_code == 0 {
            return ($r.stdout | lines | last | str trim)
        }
    }
    let p = ($env.HOME | path join ".local" "state" "worktrees" "brittonr" "aspen" $slug)
    mkdir ($p | path dirname)
    let wr = (^git -C $repo_root worktree add --detach $p $base_commit | complete)
    if $wr.exit_code != 0 {
        error make { msg: $"failed to provision worktree ($p): ($wr.stderr)" }
    }
    $p
}

def main [stage: string] {
    let stdin_text = ($in | default "")
    let repo_root = ($env.MOLTEN_REPO_ROOT? | default (pwd) | str trim)
    cd $repo_root

    match $stage {
        "frame" => {
            let change = ($env.ARENA_CHANGE? | default "fence-guest-placement-ownership" | str trim)
            let allowed = [
                "fence-guest-placement-ownership"
                "upgrade-multiplexed-iroh-mesh-transport"
                "unify-live-fabric-control-and-data-plane"
                "build-fabric-wasm-sdk-and-effect-runtime"
            ]
            let run_id = $"molten-arena-(date now | format date '%Y%m%dT%H%M%S')-($nu.pid)"
            let run_dir = ($env.ARENA_RUN_DIR? | default ($env.HOME | path join ".local" "state" "molten-arena" $run_id) | str trim)
            let judge_dir = ($run_dir | path join "judge-only")
            mkdir $judge_dir

            # Isolate external operator rubric in judge-only/.
            let rubric_src = ($env.ARENA_RUBRIC_FILE? | default "" | str trim)
            if (not ($rubric_src | is-empty)) and ($rubric_src | path exists) {
                cp $rubric_src ($judge_dir | path join "rubric.md")
            } else {
                $"# Molten Arena Rubric \(($change)\)\n1. Preserves #![no_std] + alloc purity on all 7 pure Molten cores.\n2. Passes molten-raft-core and molten-raft-runtime consensus/Iroh/Redb tests.\n3. Zero bug-class #[allow(...)], unwrap(), expect(), or panic!() in production code.\n4. Minimal blast radius aligned with Cairn change ($change).\n" | save --force ($judge_dir | path join "rubric.md")
            }

            let base_commit = (^git rev-parse HEAD | str trim)
            let trusted_b3 = {
                contract_ncl: (blake3_file ($repo_root | path join "benchmarks" "molten-100x" "contract.ncl"))
                cohort_ncl: (blake3_file ($repo_root | path join "benchmarks" "molten-100x" "cohort.ncl"))
                run_nu: (blake3_file ($repo_root | path join "benchmarks" "molten-100x" "run.nu"))
            }
            $trusted_b3 | to json --indent 2 | save --force ($run_dir | path join "trusted-tools.blake3.json")

            $"# Architectural Molten Arena Task\n\nTarget Cairn breakthrough: `($change)`\nKnown architectural roster: ($allowed | str join ', ')\nBase commit: `($base_commit)`\n" | save --force ($run_dir | path join "task.md")

            let slots = ([1, 2, 3] | each {|n|
                let wt = (provision_worktree $repo_root $base_commit $"arena-($run_id)-c($n)")
                let slot = {
                    candidate_id: $n
                    worktree_path: $wt
                    task_file: ($run_dir | path join "task.md")
                    rationale_out: ($run_dir | path join $"candidate-($n).md")
                    abstain_out: ($run_dir | path join $"candidate-($n).abstain")
                }
                $slot | to json --indent 2 | save --force ($run_dir | path join $"candidate-($n)-slot.json")
                $slot
            })

            {
                schema: "molten.arena.run-meta.v1"
                run_id: $run_id
                change: $change
                repo_root: $repo_root
                base_commit: $base_commit
                trusted_tools_blake3: $trusted_b3
                slots: $slots
            } | to json --indent 2 | save --force ($run_dir | path join "run.json")

            print $"ARENA_RUN_DIR=($run_dir)"
            print $"ARENA_CHANGE=($change)"
            print $"BASE_COMMIT=($base_commit)"
        }
        "judge" => {
            let run_dir = (extract_run_dir $stdin_text)
            let meta = (open ($run_dir | path join "run.json"))

            # Extract trusted BASE_COMMIT diffs & independently evaluate each candidate via molten-100x.
            let evals = ($meta.slots | each {|slot|
                let n = $slot.candidate_id
                let abstained = ($slot.abstain_out | path exists)
                let diff_res = (^git -C $slot.worktree_path diff $meta.base_commit | complete)
                let diff_path = ($run_dir | path join $"trusted-candidate-($n).diff")
                $diff_res.stdout | save --force $diff_path
                let diff_b3 = (blake3_file $diff_path)
                let non_empty = not ($diff_res.stdout | str trim | is-empty)

                let bench_out = ($run_dir | path join $"candidate-($n)-bench.json")
                let bench_ok = if (not $abstained) and $non_empty {
                    let br = (with-env { MOLTEN_REPO_ROOT: $slot.worktree_path } { ^nu ($slot.worktree_path | path join "benchmarks" "molten-100x" "run.nu") --out $bench_out | complete })
                    $br.exit_code == 0
                } else {
                    false
                }

                {
                    candidate_id: $n
                    abstained: $abstained
                    non_empty_diff: $non_empty
                    diff_path: $diff_path
                    diff_blake3: $diff_b3
                    eligible: ((not $abstained) and $non_empty and $bench_ok)
                }
            })

            let eligible = ($evals | where eligible)
            let winner = if ($eligible | is-empty) { null } else { $eligible | first }

            if $winner == null {
                {
                    schema: "molten.arena.graft.v1"
                    skip: true
                    winner: "NONE"
                    evaluations: $evals
                } | to json --indent 2 | save --force ($run_dir | path join "graft.json")
                print $"ARENA_RUN_DIR=($run_dir)"
                print "ARENA_JUDGE_ROUTE=SKIP_GRAFT"
            } else {
                let graft_wt = (provision_worktree $meta.repo_root $meta.base_commit $"arena-($meta.run_id)-graft")
                let ap = (^git -C $graft_wt apply $winner.diff_path | complete)
                if $ap.exit_code != 0 {
                    error make { msg: $"failed to pre-apply winning patch to graft worktree: ($ap.stderr)" }
                }
                {
                    schema: "molten.arena.graft.v1"
                    skip: false
                    winner: $"candidate-($winner.candidate_id)"
                    winner_patch_path: $winner.diff_path
                    winner_patch_blake3: $winner.diff_blake3
                    graft_worktree_path: $graft_wt
                    evaluations: $evals
                } | to json --indent 2 | save --force ($run_dir | path join "graft.json")
                print $"ARENA_RUN_DIR=($run_dir)"
                print $"GRAFT_WORKTREE=($graft_wt)"
                print $"WINNER=candidate-($winner.candidate_id)"
                print "ARENA_JUDGE_ROUTE=GRAFT"
            }
        }
        "verify" => {
            let run_dir = (extract_run_dir $stdin_text)
            let meta = (open ($run_dir | path join "run.json"))
            let graft = (open ($run_dir | path join "graft.json"))

            let bench_out = ($run_dir | path join "graft-bench.json")
            let br = (with-env { MOLTEN_REPO_ROOT: $graft.graft_worktree_path } { ^nu ($graft.graft_worktree_path | path join "benchmarks" "molten-100x" "run.nu") --out $bench_out | complete })
            let verdict = if $br.exit_code == 0 { "PASS" } else { "FAIL" }

            # Clean up candidate and graft worktrees cleanly.
            for slot in $meta.slots {
                if ($slot.worktree_path | path exists) {
                    ^git -C $meta.repo_root worktree remove --force $slot.worktree_path | complete | ignore
                }
            }
            if ($graft.graft_worktree_path | path exists) {
                ^git -C $meta.repo_root worktree remove --force $graft.graft_worktree_path | complete | ignore
            }

            print $"ARENA_RUN_DIR=($run_dir)"
            print $"ARENA_VERDICT=($verdict)"
            if $verdict != "PASS" { exit 1 }
        }
        "fail" => {
            let run_dir = (extract_run_dir $stdin_text)
            let meta = (open ($run_dir | path join "run.json"))
            for slot in $meta.slots {
                if ($slot.worktree_path | path exists) {
                    ^git -C $meta.repo_root worktree remove --force $slot.worktree_path | complete | ignore
                }
            }
            print $"ARENA_RUN_DIR=($run_dir)"
            print "ARENA_VERDICT=FAIL"
            exit 1
        }
        _ => {
            error make { msg: $"unknown molten-arena stage: ($stage)" }
        }
    }
}
