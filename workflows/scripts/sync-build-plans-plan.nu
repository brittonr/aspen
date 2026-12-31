# Atomic per-plan step executable for Nodes 2..21 of workflows/sync-build-plans.ncl.
# Usage: nu --stdin workflows/scripts/sync-build-plans-plan.nu <plan_id>
#
# - In `check` mode (default): audits the live plan (read-only) against Cargo.lock SHA-256,
#   crate-hashes.json git source SRI hashes, Cargo.lock registry checksums, expected workspace
#   members, no_std guards, and (for the 17 no-std kernels) `.inputs.b3` BLAKE3 digests + exact
#   resolution-input closure parity.
# - In `sync` mode: generates the candidate plan (and `.inputs.b3` for kernels) into `<run_dir>/stage/`
#   using pinned `unit2nix` without mutating the live repository, then audits the staged candidate.
#
# Always retains a structured per-plan receipt at `<run_dir>/plans/<plan_id>.json` so the downstream
# Freshness Barrier (Node 23) has complete diagnostics across all 20 plans before deciding to halt
# or proceed to atomic promotion.
#
# Zero Python, zero POSIX.
# r[impl molten.project.modular_nix_flake_and_fast_ci]

use sync-build-plans-catalog.nu [
    build_plan_catalog
    expected_kernel_inputs
    extract_run_dir
    parse_inputs_b3_paths
    sha256_file
]

def is_hex64 [val: string] {
    (($val | str length) == 64) and ($val =~ '^[0-9a-f]{64}$')
}

def stage_plan [spec: record, meta: record] {
    let unit2nix_bin = (which unit2nix | get -o 0.path | default "")
    if ($unit2nix_bin | is-empty) {
        error make { msg: "fail-closed: unit2nix binary not found on PATH for sync mode (enter nix develop)" }
    }
    let stage_plan_path = ($meta.run_dir | path join "stage" $spec.plan_path)
    mkdir ($stage_plan_path | path dirname)
    let args = ($spec.unit2nix_args | append ["-o" $stage_plan_path])
    let res = (^$unit2nix_bin ...$args | complete)
    if $res.exit_code != 0 {
        error make { msg: $"fail-closed: unit2nix failed for ($spec.plan_path) \(exit=($res.exit_code)\): ($res.stderr | str trim)" }
    }

    # Normalize host checkout path to canonical `/workspace` so committed build plans never leak host paths.
    let raw_plan = (open --raw $stage_plan_path)
    let normalized_plan = ($raw_plan | str replace --all $meta.repo_root "/workspace")
    $normalized_plan | save --force $stage_plan_path

    mut stage_b3_path = ""
    if not ($spec.inputs_b3_path | is-empty) {
        $stage_b3_path = ($meta.run_dir | path join "stage" $spec.inputs_b3_path)
        mkdir ($stage_b3_path | path dirname)
        let staged_plan = (open $stage_plan_path)
        let input_paths = (expected_kernel_inputs $staged_plan)
        let b3_res = (^b3sum ...$input_paths | complete)
        if $b3_res.exit_code != 0 {
            error make { msg: $"fail-closed: b3sum failed for ($spec.inputs_b3_path): ($b3_res.stderr | str trim)" }
        }
        $b3_res.stdout | save --force $stage_b3_path
    }

    {
        plan_file: $stage_plan_path
        b3_file: $stage_b3_path
    }
}

def main [plan_id: string] {
    let stdin_text = ($in | default "")
    let run_dir = (extract_run_dir $stdin_text)
    let meta_path = ($run_dir | path join "run-meta.json")
    if not ($meta_path | path exists) {
        print --stderr $"fail-closed: missing run-meta.json at ($meta_path)"
        exit 1
    }
    let meta = (open $meta_path)
    cd $meta.repo_root

    let catalog = (build_plan_catalog)
    let matching = ($catalog | where {|p| $p.id == $plan_id })
    if ($matching | length) != 1 {
        print --stderr $"fail-closed: unknown plan_id '($plan_id)'"
        exit 1
    }
    let spec = ($matching | first)

    let target = if $meta.mode == "sync" {
        stage_plan $spec $meta
    } else {
        {
            plan_file: ($meta.repo_root | path join $spec.plan_path)
            b3_file: (if ($spec.inputs_b3_path | is-empty) { "" } else { $meta.repo_root | path join $spec.inputs_b3_path })
        }
    }

    mut errors = []
    mut plan_sha256 = ""
    mut inputs_b3_sha256 = ""
    mut crate_count = 0
    mut git_crate_count = 0
    mut registry_crate_count = 0
    mut cargo_lock_match = false
    mut git_hashes_match = true
    mut registry_checksums_match = true
    mut members_match = true
    mut no_std_guard_ok = true
    mut inputs_b3_ok = true

    if not ($target.plan_file | path exists) {
        $errors = ($errors | append $"($spec.plan_path): missing plan file at ($target.plan_file)")
    } else {
        $plan_sha256 = (sha256_file $target.plan_file)
        let parsed_res = (try { { ok: true, data: (open --raw $target.plan_file | from json) } } catch {|e| { ok: false, err: $e.msg } })
        if not $parsed_res.ok {
            $errors = ($errors | append $"($spec.plan_path): invalid JSON: ($parsed_res.err)")
        } else {
            let plan = $parsed_res.data
            let version = ($plan.version? | default (-1))
            if $version != 1 {
                $errors = ($errors | append $"($spec.plan_path): expected schema version 1, got ($version)")
            }

            let raw_text = (open --raw $target.plan_file)
            let ws_root = ($plan.workspaceRoot? | default "")
            if $ws_root != "/workspace" {
                $errors = ($errors | append $"($spec.plan_path): expected canonical workspaceRoot='/workspace', got '($ws_root)'")
            }
            if ($raw_text | str contains "/home/") or ($raw_text | str contains "/Users/") {
                $errors = ($errors | append $"($spec.plan_path): host-specific home path leak detected")
            }

            let inputs_hash = ($plan.inputsHash? | default "")
            if not (is_hex64 $inputs_hash) {
                $errors = ($errors | append $"($spec.plan_path): invalid or missing inputsHash '($inputs_hash)'")
            }

            let plan_lock_hash = ($plan.cargoLockHash? | default "")
            if $plan_lock_hash == $meta.cargo_lock_sha256 {
                $cargo_lock_match = true
            } else {
                $errors = ($errors | append $"($spec.plan_path): stale cargoLockHash=($plan_lock_hash) expected=($meta.cargo_lock_sha256)")
            }

            let crates_rec = ($plan.crates? | default {})
            let crate_vals = ($crates_rec | values)
            $crate_count = ($crate_vals | length)
            if $crate_count == 0 {
                $errors = ($errors | append $"($spec.plan_path): crates map is empty")
            }

            # Verify expected workspace members exist in plan.workspaceMembers.
            let members = ($plan.workspaceMembers? | default {} | columns)
            for req_member in $spec.expected_members {
                if not ($req_member in $members) {
                    $members_match = false
                    $errors = ($errors | append $"($spec.plan_path): missing expected workspaceMember '($req_member)'")
                }
            }

            # Verify git source SRI hashes against bound crate-hashes.json and crates.io checksums against Cargo.lock.
            for c in $crate_vals {
                let src_type = ($c.source?.type? | default "")
                if $src_type == "git" {
                    $git_crate_count = $git_crate_count + 1
                    let key = $"($c.source.url)?rev=($c.source.rev)"
                    let expected_hash = ($meta.bound_git_hashes | get -o $key | default "")
                    let actual_hash = ($c.source.sha256? | default "")
                    if ($expected_hash | is-empty) or ($actual_hash != $expected_hash) {
                        $git_hashes_match = false
                        $errors = ($errors | append $"($spec.plan_path): git hash drift for ($key) plan=($actual_hash) bound=($expected_hash)")
                    }
                } else if $src_type == "crates-io" {
                    $registry_crate_count = $registry_crate_count + 1
                    let key = $"($c.crateName)@($c.version)"
                    let expected_sum = ($meta.registry_checksums | get -o $key | default "")
                    let actual_sum = ($c.sha256? | default "")
                    if ($expected_sum | is-empty) or ($actual_sum != $expected_sum) {
                        $registry_checksums_match = false
                        $errors = ($errors | append $"($spec.plan_path): crates-io checksum drift for ($key) plan=($actual_sum) lock=($expected_sum)")
                    }
                }
            }

            # Verify no_std purity boundary for molten-core-no-std and the 17 no-std kernels.
            if $spec.no_std_guard {
                let tokio_links = ($crate_vals | where {|c| ($c.crateName? | default "") == "tokio" })
                if not ($tokio_links | is-empty) {
                    $no_std_guard_ok = false
                    $errors = ($errors | append $"($spec.plan_path): no_std plan links std-only crate 'tokio'")
                }
                let target_entries = ($crate_vals | where {|c| ($c.crateName? | default "") == $spec.crate_name })
                for te in $target_entries {
                    let feats = ($te.features? | default [])
                    if ("std" in $feats) {
                        $no_std_guard_ok = false
                        $errors = ($errors | append $"($spec.plan_path): no_std target crate '($spec.crate_name)' enables forbidden 'std' feature")
                    }
                }
            }

            # For the 17 per-kernel no_std plans, verify `.inputs.b3` BLAKE3 digests and exact input closure.
            if not ($spec.inputs_b3_path | is-empty) {
                if not ($target.b3_file | path exists) {
                    $inputs_b3_ok = false
                    $errors = ($errors | append $"($spec.plan_path): missing inputs digest file ($spec.inputs_b3_path)")
                } else {
                    $inputs_b3_sha256 = (sha256_file $target.b3_file)
                    let b3_chk = (^b3sum --check --quiet $target.b3_file | complete)
                    if $b3_chk.exit_code != 0 {
                        $inputs_b3_ok = false
                        let detail = ($b3_chk.stderr | str trim)
                        $errors = ($errors | append $"($spec.plan_path): stale inputs.b3 BLAKE3 digest in ($spec.inputs_b3_path) \(($detail)\)")
                    }
                    let expected_inputs = (expected_kernel_inputs $plan)
                    let recorded_inputs = (parse_inputs_b3_paths $target.b3_file)
                    if $recorded_inputs != $expected_inputs {
                        $inputs_b3_ok = false
                        $errors = ($errors | append $"($spec.plan_path): inputs.b3 path closure mismatch in ($spec.inputs_b3_path): expected=($expected_inputs | to json -r) recorded=($recorded_inputs | to json -r)")
                    }
                }
            }
        }
    }

    let ok = ($errors | is-empty)
    let status = if $ok { "PASS" } else { "FAIL" }

    let receipt = {
        schema: "molten.sync-build-plans.plan-receipt.v1"
        run_id: $meta.run_id
        candidate_commit: $meta.candidate_commit
        mode: $meta.mode
        plan_id: $spec.id
        plan_path: $spec.plan_path
        plan_kind: $spec.kind
        inputs_b3_path: $spec.inputs_b3_path
        staged_plan_file: (if $meta.mode == "sync" { $target.plan_file } else { "" })
        staged_b3_file: (if $meta.mode == "sync" { $target.b3_file } else { "" })
        status: $status
        plan_sha256: $plan_sha256
        inputs_b3_sha256: $inputs_b3_sha256
        crate_count: $crate_count
        git_crate_count: $git_crate_count
        registry_crate_count: $registry_crate_count
        checks: {
            cargo_lock_match: $cargo_lock_match
            git_hashes_match: $git_hashes_match
            registry_checksums_match: $registry_checksums_match
            members_match: $members_match
            no_std_guard_ok: $no_std_guard_ok
            inputs_b3_ok: $inputs_b3_ok
        }
        errors: $errors
    }

    $receipt | to json | save --force ($run_dir | path join "plans" $"($spec.id).json")

    print $"MOLTEN_SYNC_PLANS_RUN_DIR=($run_dir)"
    print ({
        plan_id: $spec.id
        plan_path: $spec.plan_path
        status: $status
        error_count: ($errors | length)
    } | to json -r)
}
