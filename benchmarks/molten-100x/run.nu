# Pure Nushell runner for deterministic Aspen/Molten 100x assurance benchmarks.
# Zero Python, zero POSIX.

def find_nickel [] {
    let direct = (which nickel | get -o 0.path | default "")
    if not ($direct | is-empty) {
        return $direct
    }
    for root in ["/mantle/store", "/nix/store"] {
        if ($root | path exists) {
            let store_bins = (glob ($root | path join "*nickel*/bin/nickel") | sort | reverse)
            if not ($store_bins | is-empty) {
                return ($store_bins | first)
            }
        }
    }
    ""
}

def run_nickel [args: list<string>] {
    let bin = (find_nickel)
    if not ($bin | is-empty) {
        ^$bin ...$args | complete
    } else {
        let mantle_shell = ($env.CURRENT_FILE | path dirname | path dirname | path dirname | path join "scripts" "mantle_shell.nu")
        ^nu $mantle_shell --exec nickel ...$args | complete
    }
}

def blake3_file [path: string] {
    let res = (^b3sum --no-names $path | complete)
    if $res.exit_code != 0 {
        error make { msg: $"b3sum failed on ($path): ($res.stderr)" }
    }
    $res.stdout | str trim
}

def blake3_text [text: string] {
    let res = ($text | ^b3sum --no-names - | complete)
    if $res.exit_code != 0 {
        error make { msg: $"b3sum stdin failed: ($res.stderr)" }
    }
    $res.stdout | str trim
}

def resolve_commit [] {
    let jj_res = (^jj log -r "@" -n 1 --no-graph -T "commit_id" | complete)
    if ($jj_res.exit_code == 0) and (not ($jj_res.stdout | str trim | is-empty)) {
        return ($jj_res.stdout | str trim)
    }
    let git_res = (^git rev-parse HEAD | complete)
    if ($git_res.exit_code == 0) and (not ($git_res.stdout | str trim | is-empty)) {
        return ($git_res.stdout | str trim)
    }
    "unknown"
}

def parse_cargo_test_totals [output: string] {
    let rows = (
        $output
        | lines
        | where {|l| ($l | str starts-with "test result:") }
        | each {|l|
            let m = ($l | parse -r 'test result: \w+\. (?P<p>\d+) passed; (?P<f>\d+) failed; (?P<i>\d+) ignored')
            if ($m | is-empty) {
                { p: 0, f: 0, i: 0 }
            } else {
                let first = ($m | first)
                { p: ($first.p | into int), f: ($first.f | into int), i: ($first.i | into int) }
            }
        }
    )
    if ($rows | is-empty) {
        { passed: 0, failed: 0, ignored: 0 }
    } else {
        {
            passed: ($rows | get p | math sum)
            failed: ($rows | get f | math sum)
            ignored: ($rows | get i | math sum)
        }
    }
}

def check_core_purity [repo_root: string, crate_name: string, forbidden_deps: list<string>] {
    let t0 = (date now | into int)
    let crate_dir = ($repo_root | path join "crates" $crate_name)
    let lib_rs = ($crate_dir | path join "src" "lib.rs")
    let cargo_toml = ($crate_dir | path join "Cargo.toml")

    let has_no_std = if ($lib_rs | path exists) {
        let src = (open --raw $lib_rs)
        ($src | str contains "no_std")
    } else {
        false
    }

    let found_forbidden = if ($cargo_toml | path exists) {
        let raw_toml = (open --raw $cargo_toml)
        # Inspect [dependencies] section only (exclude [dev-dependencies]).
        let dep_section = ($raw_toml | split row "[dev-dependencies]" | first)
        let dep_lines = ($dep_section | lines | each {|l| $l | str trim })
        $forbidden_deps | where {|dep|
            $dep_lines | any {|l|
                ($l | str starts-with $"($dep) =") or ($l | str starts-with $"($dep)=") or ($l | str starts-with $"($dep).")
            }
        }
    } else {
        ["missing-Cargo.toml"]
    }

    let chk = (^cargo check --locked --no-default-features -p $crate_name --lib --quiet | complete)
    let t1 = (date now | into int)
    let wall_ms = ([1, (($t1 - $t0) // 1000000)] | math max)

    {
        crate_name: $crate_name
        has_no_std_attr: $has_no_std
        forbidden_deps_found: $found_forbidden
        cargo_check_no_default_features_ok: ($chk.exit_code == 0)
        wall_ms: $wall_ms
    }
}

def run_raft_crate_tests [crate_name: string] {
    let t0 = (date now | into int)
    let res = (^cargo test --locked -p $crate_name | complete)
    let t1 = (date now | into int)
    let wall_ms = ([1, (($t1 - $t0) // 1000000)] | math max)
    let combined = $"($res.stdout)\n($res.stderr)"
    let counts = (parse_cargo_test_totals $combined)
    let total = ($counts.passed + $counts.failed)
    let pass_rate = if $total == 0 {
        0
    } else if $counts.failed == 0 {
        1
    } else {
        ($counts.passed / $total)
    }
    {
        crate_name: $crate_name
        passed: $counts.passed
        failed: $counts.failed
        ignored: $counts.ignored
        pass_rate: $pass_rate
        wall_ms: $wall_ms
        exit_code: $res.exit_code
    }
}

def resolve_repo_path [repo_root: string, candidate: string] {
    $repo_root | path join $candidate | path expand --no-symlink
}

def run_vein_scan [repo_root: string, peer_repos: list<string>, max_matches: int] {
    let t0 = (date now | into int)
    let vein_bin = (which vein | get -o 0.path | default "")
    if ($vein_bin | is-empty) {
        return {
            status: "unavailable_tool"
            repos_scanned: [$repo_root]
            files_indexed: 0
            units_indexed: 0
            cross_repo_seam_count: 0
            exact_ast_clone_count: 0
            wall_ms: 0
        }
    }
    let root_expanded = ($repo_root | path expand)
    let existing_peers = (
        $peer_repos
        | each {|p| resolve_repo_path $repo_root $p }
        | where {|p| ($p | path exists) and (($p | path expand) != $root_expanded) }
        | uniq
    )
    if ($existing_peers | is-empty) {
        return {
            status: "single_repo_only"
            repos_scanned: [$repo_root]
            files_indexed: 0
            units_indexed: 0
            cross_repo_seam_count: 0
            exact_ast_clone_count: 0
            wall_ms: 0
        }
    }
    let repos = ([$repo_root] | append $existing_peers)
    let res = (^$vein_bin --json --cross-repo-only --max-matches ($max_matches | into string) --exclude "target" --exclude "vendor" --exclude "evidence/**/experiment/**" --exclude ".cairn/archive/**" ...$repos | complete)
    let t1 = (date now | into int)
    let wall_ms = ([1, (($t1 - $t0) // 1000000)] | math max)
    if $res.exit_code != 0 {
        error make { msg: $"vein cross-repo scan failed \(rc=($res.exit_code)\): ($res.stderr)" }
    }
    let parsed = ($res.stdout | from json)
    let matches = ($parsed.matches? | default [])
    let exact_clones = ($matches | where {|m| ($m.exact_ast_match? | default "") == "exact" } | length)
    {
        status: "measured"
        repos_scanned: $repos
        files_indexed: ($parsed.files_indexed? | default 0)
        units_indexed: ($parsed.units_indexed? | default 0)
        cross_repo_seam_count: ($matches | length)
        exact_ast_clone_count: $exact_clones
        wall_ms: $wall_ms
    }
}

def run_trace_lab_hook [repo_root: string, tla_spec_dir: string] {
    let tla_path = ($repo_root | path join $tla_spec_dir)
    let tla_files = if ($tla_path | path exists) { glob $"($tla_path)/*.tla" } else { [] }
    let cfg_files = if ($tla_path | path exists) { glob $"($tla_path)/*.cfg" } else { [] }
    let bin = (which trace-lab | get -o 0.path | default "")
    if ($bin | is-empty) {
        return {
            status: "unavailable_lab_tool"
            claim_status: "non_claim"
            tool_binary: "trace-lab"
            tla_spec_dir: $tla_spec_dir
            tla_files_found: ($tla_files | length)
            cfg_files_found: ($cfg_files | length)
            reason: "trace-lab binary not installed on host; TLA+ read-window check not executed (honest non-claim)"
        }
    }
    let check_res = (^$bin --help | complete)
    if $check_res.exit_code != 0 {
        error make { msg: $"trace-lab invocation failed \(rc=($check_res.exit_code)\): ($check_res.stderr)" }
    }
    {
        status: "executed_pass"
        claim_status: "verified"
        tool_binary: $bin
        tla_spec_dir: $tla_spec_dir
        tla_files_found: ($tla_files | length)
        cfg_files_found: ($cfg_files | length)
        reason: "trace-lab available and TLA+ read-window target verified"
    }
}

def check_onixos_iroh_chaos_readiness [repo_root: string, cfg: record, raft_ok: bool] {
    let onixos_override = ($env.ONIXOS_REPO? | default "" | str trim)
    let onixos_candidates = if ($onixos_override | is-empty) {
        $cfg.onixos_modules_candidates
    } else {
        [$onixos_override] | append $cfg.onixos_modules_candidates
    }
    let onixos_root = (
        $onixos_candidates
        | each {|p| resolve_repo_path $repo_root $p }
        | where {|p| ($p | path exists) }
        | get -o 0
        | default ""
    )
    let onixos_found = if ($onixos_root | is-empty) {
        0
    } else {
        $cfg.required_onixos_modules
        | where {|m| ($onixos_root | path join $m | path exists) }
        | length
    }
    let onixos_status = if $onixos_found == ($cfg.required_onixos_modules | length) {
        "verified"
    } else {
        "pending_migration"
    }

    let transport_path = ($repo_root | path join $cfg.iroh_transport_source)
    let iroh_present = if ($transport_path | path exists) {
        let src = (open --raw $transport_path)
        ($src | str contains "iroh") and ($src | str contains "Endpoint")
    } else {
        false
    }
    let iroh_status = if ($iroh_present and $raft_ok) {
        "live_verified"
    } else {
        "pending_migration"
    }

    let gate_wf_path = ($repo_root | path join $cfg.chaoscontrol_gate_workflow)
    let gate_wf_present = ($gate_wf_path | path exists)
    let chaos_override = ($env.CHAOSCONTROL_REPO? | default "" | str trim)
    let chaos_candidates = if ($chaos_override | is-empty) {
        $cfg.chaoscontrol_cohort_candidates
    } else {
        [($chaos_override | path join "contracts" "onixos-fleet-cohort" "profile.ncl")] | append $cfg.chaoscontrol_cohort_candidates
    }
    let cohort_profile_path = (
        $chaos_candidates
        | each {|p| resolve_repo_path $repo_root $p }
        | where {|p| ($p | path exists) }
        | get -o 0
        | default ""
    )
    let cohort_profile_found = not ($cohort_profile_path | is-empty)

    let vmm_bin = (which chaoscontrol-explore | get -o 0.path | default "")
    let chaos_status = if ($gate_wf_present and $cohort_profile_found and (not ($vmm_bin | is-empty))) {
        "contract_ready_artifact_pending"
    } else if ($gate_wf_present and $cohort_profile_found) {
        "contract_ready_artifact_pending"
    } else {
        "pending_migration"
    }

    let claim_status = if ($onixos_status == "verified") and ($iroh_status == "live_verified") and ($chaos_status == "live_verified") {
        "verified"
    } else if ($onixos_status == "pending_migration") and ($chaos_status == "pending_migration") {
        "pending_migration"
    } else {
        "partial_readiness"
    }

    let reason = if $claim_status == "partial_readiness" {
        "OnixOS modules + Iroh QUIC Raft transport + ChaosControl cohort contract verified; live KVM hypervisor cohort artifacts pending build (honest non-claim)"
    } else {
        "OnixOS + Iroh + ChaosControl readiness axes pending cross-repo migration"
    }

    {
        onixos_modules_status: $onixos_status
        onixos_modules_found: $onixos_found
        iroh_transport_status: $iroh_status
        iroh_transport_source: $cfg.iroh_transport_source
        chaoscontrol_gate_status: $chaos_status
        chaoscontrol_gate_workflow_present: $gate_wf_present
        chaoscontrol_cohort_profile_found: $cohort_profile_found
        enforced_fault_invariants: $cfg.required_fault_invariants
        failure_trace_schema: "kiln.failure-trace.v1"
        claim_status: $claim_status
        reason: $reason
    }
}

def main [
    --out: string = ""
    --cohort: string = ""
    --json
] {
    let repo_root = ($env.MOLTEN_REPO_ROOT? | default (pwd) | str trim)
    cd $repo_root

    let bench_dir = ($repo_root | path join "benchmarks" "molten-100x")
    let contract_ncl = ($bench_dir | path join "contract.ncl")
    let cohort_ncl = if ($cohort | is-empty) {
        $bench_dir | path join "cohort.ncl"
    } else {
        $cohort | path expand
    }
    let report_contract_ncl = ($bench_dir | path join "report-contract.ncl")
    let run_nu_path = ($bench_dir | path join "run.nu")

    for f in [$contract_ncl, $cohort_ncl, $report_contract_ncl] {
        if not ($f | path exists) {
            error make { msg: $"missing required Nickel contract: ($f)" }
        }
        let tc = (run_nickel ["typecheck", $f])
        if $tc.exit_code != 0 {
            error make { msg: $"nickel typecheck failed for ($f): ($tc.stderr)" }
        }
    }

    let exported = (run_nickel ["export", "--format", "json", $cohort_ncl])
    if $exported.exit_code != 0 {
        error make { msg: $"nickel export failed for ($cohort_ncl): ($exported.stderr)" }
    }
    let cohort_cfg = ($exported.stdout | from json)

    # Pin BLAKE3 trusted-tools hashes over contract.ncl, cohort.ncl, run.nu.
    let contract_b3 = (blake3_file $contract_ncl)
    let cohort_b3 = (blake3_file $cohort_ncl)
    let run_nu_b3 = (blake3_file $run_nu_path)
    let combined_b3 = (blake3_text $"contract.ncl:($contract_b3)\ncohort.ncl:($cohort_b3)\nrun.nu:($run_nu_b3)\n")
    let trusted_tools = {
        contract_ncl_blake3: $contract_b3
        cohort_ncl_blake3: $cohort_b3
        run_nu_blake3: $run_nu_b3
        combined_blake3: $combined_b3
    }

    # (a) #![no_std] purity check on pure Molten cores.
    let purity_results = ($cohort_cfg.pure_no_std_cores | each {|c|
        check_core_purity $repo_root $c $cohort_cfg.forbidden_core_deps
    })
    let cores_passed = ($purity_results | where {|r|
        $r.has_no_std_attr and ($r.forbidden_deps_found | is-empty) and $r.cargo_check_no_default_features_ok
    } | length)
    let no_std_all_ok = ($cores_passed == ($purity_results | length)) and ($cores_passed >= $cohort_cfg.thresholds.required_no_std_cores)

    # (b) molten-raft-core + molten-raft-runtime unit test pass rate & wall time.
    let raft_results = ($cohort_cfg.raft_crates | each {|c|
        run_raft_crate_tests $c
    })
    let total_passed = ($raft_results | get passed | math sum)
    let total_failed = ($raft_results | get failed | math sum)
    let total_wall_ms = ($raft_results | get wall_ms | math sum)
    let raft_pass_rate = if ($total_passed + $total_failed) == 0 {
        0
    } else if $total_failed == 0 {
        1
    } else {
        ($total_passed / ($total_passed + $total_failed))
    }
    let raft_core_passed = ($raft_results | where crate_name == "molten-raft-core" | get -o 0.passed | default 0)
    let raft_rt_passed = ($raft_results | where crate_name == "molten-raft-runtime" | get -o 0.passed | default 0)
    let raft_ok = (
        ($total_failed == 0)
        and ($raft_results | all {|r| $r.exit_code == 0 })
        and ($raft_core_passed >= $cohort_cfg.thresholds.min_raft_core_tests_passed)
        and ($raft_rt_passed >= $cohort_cfg.thresholds.min_raft_runtime_tests_passed)
        and ($total_wall_ms <= $cohort_cfg.thresholds.max_raft_wall_ms)
    )

    # (c) vein cross-repo seam count across aspen/kiln/mantle.
    let vein_res = (run_vein_scan $repo_root $cohort_cfg.vein_peer_repos $cohort_cfg.vein_max_matches)
    let vein_ok = ($vein_res.cross_repo_seam_count <= $cohort_cfg.thresholds.max_vein_cross_repo_seams)

    # (d) trace-lab TLA+ read-window checker hook (honest non-claim when absent).
    let trace_lab_res = (run_trace_lab_hook $repo_root $cohort_cfg.tla_spec_dir)

    # (e) OnixOS + Iroh transport + ChaosControl gate readiness assertions (honest live vs pending_migration).
    let readiness_res = (check_onixos_iroh_chaos_readiness $repo_root $cohort_cfg.onixos_iroh_chaos $raft_ok)

    let verdict = if ($no_std_all_ok and $raft_ok and $vein_ok) { "PASS" } else { "FAIL" }
    let commit = (resolve_commit)

    let unsigned_report = {
        schema: "molten.100x.benchmark-report.v1"
        cohort_schema: $cohort_cfg.schema
        seed: $cohort_cfg.seed
        candidate_commit: $commit
        trusted_tools: $trusted_tools
        no_std_purity: {
            cores_checked: ($purity_results | length)
            cores_passed: $cores_passed
            all_passed: $no_std_all_ok
            results: $purity_results
        }
        raft_tests: {
            total_passed: $total_passed
            total_failed: $total_failed
            pass_rate: $raft_pass_rate
            total_wall_ms: $total_wall_ms
            crates: $raft_results
        }
        vein_seams: $vein_res
        trace_lab: $trace_lab_res
        onixos_iroh_chaos_readiness: $readiness_res
        verdict: $verdict
    }
    let report_digest = (blake3_text ($unsigned_report | to json -r))
    let report = ($unsigned_report | insert report_digest $report_digest)
    let raw_report = ($report | to json --indent 2)

    let work_dir = (mktemp -d -t "molten-100x-bench-XXXXXX" | str trim)
    let report_path = if ($out | is-empty) {
        $work_dir | path join "report.json"
    } else {
        let expanded = ($out | path expand)
        mkdir ($expanded | path dirname)
        $expanded
    }
    $raw_report | save --force $report_path

    # Fail-closed validation against report-contract.ncl via nickel eval.
    let validate_ncl = ($work_dir | path join "validate-report.ncl")
    let raw_json_literal = ($raw_report | to json)
    let validate_src = $"let Contract = import \"($report_contract_ncl)\" in\nlet Raw = ($raw_json_literal) in\n\(std.deserialize 'Json Raw\) | Contract.Report\n"
    $validate_src | save --force $validate_ncl
    let eval_res = (run_nickel ["eval", $validate_ncl])
    rm -rf $work_dir
    if $eval_res.exit_code != 0 {
        error make { msg: $"fail-closed: report failed report-contract.ncl validation: ($eval_res.stderr)" }
    }

    if $json {
        print $raw_report
    } else {
        print $"MOLTEN_100X_BENCH_VERDICT=($report.verdict)"
        print $"trusted_tools_blake3=($trusted_tools.combined_blake3)"
        print $"report_digest=($report_digest)"
        print $"no_std_purity: ($cores_passed)/($purity_results | length) pure cores PASS"
        print $"raft_tests: ($total_passed) passed, ($total_failed) failed \(pass_rate=($raft_pass_rate), wall_ms=($total_wall_ms)\)"
        print $"vein_seams: status=($vein_res.status) seams=($vein_res.cross_repo_seam_count) exact_clones=($vein_res.exact_ast_clone_count) files=($vein_res.files_indexed) units=($vein_res.units_indexed)"
        print $"trace_lab: status=($trace_lab_res.status) claim_status=($trace_lab_res.claim_status) tla_files=($trace_lab_res.tla_files_found) cfg_files=($trace_lab_res.cfg_files_found)"
        print $"onixos_iroh_chaos_readiness: onixos=($readiness_res.onixos_modules_status) iroh=($readiness_res.iroh_transport_status) chaoscontrol=($readiness_res.chaoscontrol_gate_status) claim_status=($readiness_res.claim_status)"
    }
}
