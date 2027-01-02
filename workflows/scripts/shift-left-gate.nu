# Pure Nushell step runner for `workflows/shift-left-gate.ncl`.
# Subcommands: preflight | octet-guard | octet-seams | vein-drift | lattice-lint | nostd-ratchet | plan-lock-sync | pure-core-guard | shell-guard | workspace-crates-guard | root-src-guard | no-cheat-guard | verdict

def repo_root [] {
    $env.CURRENT_FILE | path dirname | path dirname | path dirname
}

def resolve_bin [name: string] {
    let local_bin = ($env.HOME | path join ".local" "bin" $name)
    if ($local_bin | path exists) {
        return $local_bin
    }
    let direct = (which $name | get -o 0.path | default "")
    if not ($direct | is-empty) {
        return $direct
    }
    ""
}

def count_guard_rule [parsed: record, rule_name: string] {
    let counts = (
        $parsed.files?
        | default []
        | each {|entry|
            $entry.findings?
            | default []
            | where {|f| (($f.rule? | default ($f.rule_id? | default "")) == $rule_name) }
            | length
        }
    )
    if ($counts | is-empty) { 0 } else { $counts | math sum }
}

def "main preflight" [] {
    let root = (repo_root)
    let head_res = (^git -C $root rev-parse HEAD | complete)
    let head = if $head_res.exit_code == 0 { $head_res.stdout | str trim } else { "unknown" }
    let diff_base = ($env.SHIFT_LEFT_DIFF_BASE? | default "HEAD")
    {
        arm: "preflight"
        passed: ($head_res.exit_code == 0)
        repo_root: $root
        head: $head
        diff_base: $diff_base
    } | to json -r | print
}

def "main octet-guard" [] {
    let root = (repo_root)
    let bin = (resolve_bin "cargo-octet")
    if ($bin | is-empty) {
        { arm: "octet_guard", passed: false, reason: "cargo-octet binary not found" } | to json -r | print
        exit 1
    }
    let diff_base = ($env.SHIFT_LEFT_DIFF_BASE? | default "HEAD")
    cd $root
    let res = (
        ^$bin guard
            --changed-only
            --diff-base $diff_base
            --fail-on-errors
            --output-format json
        | complete
    )
    let stdout = ($res.stdout | str trim)
    if ($stdout | is-empty) {
        { arm: "octet_guard", passed: false, exit_code: $res.exit_code, stderr: ($res.stderr | str trim) } | to json -r | print
        exit 1
    }
    let parsed = ($stdout | from json)
    let error_count = ($parsed.error_count? | default 0)
    let finding_count = ($parsed.finding_count? | default 0)
    let ok = ($res.exit_code == 0) and ($error_count == 0)
    {
        arm: "octet_guard"
        passed: $ok
        files_scanned: ($parsed.files_scanned? | default 0)
        elapsed_ms: ($parsed.elapsed_ms? | default 0)
        finding_count: $finding_count
        error_count: $error_count
    } | to json -r | print
    if not $ok {
        exit 1
    }
}

def "main octet-seams" [] {
    let root = (repo_root)
    let bin = (resolve_bin "cargo-octet")
    if ($bin | is-empty) {
        { arm: "octet_seams", passed: false, reason: "cargo-octet binary not found" } | to json -r | print
        exit 1
    }
    let diff_base = ($env.SHIFT_LEFT_DIFF_BASE? | default "HEAD")
    let res = (
        ^$bin seams $root
            --changed-only
            --diff-base $diff_base
            --ban-raw-domain-strings
            --ban-raw-domain-validators
            --nickel-drift
            --output-format json
        | complete
    )
    if $res.exit_code != 0 {
        { arm: "octet_seams", passed: false, exit_code: $res.exit_code, stderr: ($res.stderr | str trim) } | to json -r | print
        exit 1
    }
    let parsed = ($res.stdout | from json)
    let diags = ($parsed.diagnostics? | default [])
    let blocking = ($diags | where {|d| ($d.severity? | default "error") != "note" })
    let blocking_count = ($blocking | length)
    let note_count = (($diags | length) - $blocking_count)
    {
        arm: "octet_seams"
        passed: ($blocking_count == 0)
        files_scanned: ($parsed.files_scanned? | default 0)
        blocking_diagnostics: $blocking_count
        note_diagnostics: $note_count
        rule_counts: ($parsed.rule_counts? | default {})
    } | to json -r | print
    if $blocking_count != 0 {
        exit 1
    }
}

def "main vein-drift" [] {
    let root = (repo_root)
    let bin = (resolve_bin "vein")
    if ($bin | is-empty) {
        { arm: "vein_drift", passed: false, reason: "vein binary not found" } | to json -r | print
        exit 1
    }
    let cfg = ($root | path join ".vein.toml")
    let has_cfg = ($cfg | path exists)
    let res = if $has_cfg {
        ^$bin --json --config $cfg --max-matches 25 $root | complete
    } else {
        ^$bin --json --exclude "target/**" --exclude "vendor/**" --exclude "evidence/**/experiment/**" --max-matches 25 $root | complete
    }
    if $res.exit_code != 0 {
        { arm: "vein_drift", passed: false, exit_code: $res.exit_code, stderr: ($res.stderr | str trim) } | to json -r | print
        exit 1
    }
    let parsed = ($res.stdout | from json)
    {
        arm: "vein_drift"
        passed: true
        config_used: $has_cfg
        files_indexed: ($parsed.files_indexed? | default 0)
        units_indexed: ($parsed.units_indexed? | default 0)
        match_count: ($parsed.matches? | default [] | length)
    } | to json -r | print
}

def "main lattice-lint" [] {
    let root = (repo_root)
    let workflows = (
        glob ($root | path join "workflows" "*.ncl")
        | where {|p|
            let base = ($p | path basename)
            ($base != "lattice.ncl") and ($base != "schema.ncl")
        }
        | sort
    )
    let nickel_bin = (resolve_bin "nickel")
    if ($nickel_bin | is-empty) {
        { arm: "lattice_lint", passed: false, reason: "nickel binary not found" } | to json -r | print
        exit 1
    }
    let results = ($workflows | each {|wf|
        let r = (^$nickel_bin export --format json $wf | complete)
        {
            workflow: ($wf | path basename)
            ok: ($r.exit_code == 0)
            stderr: (if $r.exit_code == 0 { "" } else { $r.stderr | str trim })
        }
    })
    let failed = ($results | where {|x| not $x.ok })
    {
        arm: "lattice_lint"
        passed: ($failed | is-empty)
        checked: ($results | length)
        failed: ($failed | length)
        failures: $failed
    } | to json -r | print
    if not ($failed | is-empty) {
        exit 1
    }
}

def "main nostd-ratchet" [] {
    let root = (repo_root)
    let nickel_bin = (resolve_bin "nickel")
    let cohort_path = ($root | path join "benchmarks" "molten-100x" "cohort.ncl")
    let exp = (^$nickel_bin export --format json $cohort_path | complete)
    if $exp.exit_code != 0 {
        { arm: "nostd_ratchet", passed: false, stderr: ($exp.stderr | str trim) } | to json -r | print
        exit 1
    }
    let cohort = ($exp.stdout | from json)
    let cores = ($cohort.pure_no_std_cores)
    let req = ($cohort.thresholds.required_no_std_cores)
    let missing = ($cores | where {|c|
        let lib_rs = ($root | path join "crates" $c "src" "lib.rs")
        if ($lib_rs | path exists) {
            not ((open --raw $lib_rs) | str contains "no_std")
        } else {
            true
        }
    })
    let ok = (($cores | length) >= $req) and ($missing | is-empty)
    {
        arm: "nostd_ratchet"
        passed: $ok
        declared_cores: ($cores | length)
        required_cores: $req
        missing_no_std: $missing
    } | to json -r | print
    if not $ok {
        exit 1
    }
}

def "main plan-lock-sync" [] {
    let root = (repo_root)
    let lock_path = ($root | path join "Cargo.lock")
    let expected = (open --raw $lock_path | hash sha256)
    let plans = (
        [
            ($root | path join "build-plan.json")
            ($root | path join "release-policy-build-plan.json")
            ($root | path join "molten-core-no-std-build-plan.json")
        ]
        | append (glob ($root | path join "nix" "no-std-kernels" "*.build-plan.json") | sort)
        | where {|p| $p | path exists }
    )
    let stale = ($plans | each {|p|
        let raw = (open --raw $p)
        let doc = ($raw | from json)
        let got = ($doc | get -o cargoLockHash | default "")
        let ws_root = ($doc | get -o workspaceRoot | default "")
        let has_host_leak = ($raw | str contains "/home/") or ($raw | str contains "/Users/")
        if ($got != $expected) or ($ws_root != "/workspace") or $has_host_leak {
            {
                plan: ($p | path relative-to $root)
                expected: $expected
                got: $got
                workspace_root: $ws_root
                host_path_leak: $has_host_leak
            }
        } else {
            null
        }
    } | compact)
    let ok = ($stale | is-empty)
    {
        arm: "plan_lock_sync"
        passed: $ok
        checked_plans: ($plans | length)
        stale_count: ($stale | length)
        stale: $stale
    } | to json -r | print
    if not $ok {
        exit 1
    }
}

def "main pure-core-guard" [] {
    let root = (repo_root)
    let bin = (resolve_bin "cargo-octet")
    if ($bin | is-empty) {
        { arm: "pure_core_guard", passed: false, reason: "cargo-octet binary not found" } | to json -r | print
        exit 1
    }
    cd $root
    let core_dirs = (
        glob "crates/molten-*-core/src"
        | append ($root | path join "crates" "molten-core" "src")
        | where {|p| $p | path exists }
        | sort
    )
    let res = (
        ^$bin guard
            ...$core_dirs
            --fail-on-errors
            --output-format json
        | complete
    )
    let stdout = ($res.stdout | str trim)
    if ($stdout | is-empty) {
        { arm: "pure_core_guard", passed: false, exit_code: $res.exit_code, stderr: ($res.stderr | str trim) } | to json -r | print
        exit 1
    }
    let parsed = ($stdout | from json)
    let error_count = ($parsed.error_count? | default 0)
    let finding_count = ($parsed.finding_count? | default 0)
    let function_length_count = (count_guard_rule $parsed "octet.guard.function_length")
    let nested_conditionals_count = (count_guard_rule $parsed "octet.guard.nested_conditionals")
    let ok = ($res.exit_code == 0) and ($error_count == 0) and ($function_length_count == 0) and ($nested_conditionals_count == 0)
    {
        arm: "pure_core_guard"
        passed: $ok
        core_crates: ($core_dirs | length)
        files_scanned: ($parsed.files_scanned? | default 0)
        elapsed_ms: ($parsed.elapsed_ms? | default 0)
        finding_count: $finding_count
        error_count: $error_count
        function_length_count: $function_length_count
        nested_conditionals_count: $nested_conditionals_count
    } | to json -r | print
    if not $ok {
        exit 1
    }
}

def "main shell-guard" [] {
    let root = (repo_root)
    let bin = (resolve_bin "cargo-octet")
    if ($bin | is-empty) {
        { arm: "shell_guard", passed: false, reason: "cargo-octet binary not found" } | to json -r | print
        exit 1
    }
    cd $root
    let shell_dirs = (
        glob "crates/molten-*-shell/src"
        | where {|p| $p | path exists }
        | sort
    )
    let res = (
        ^$bin guard
            ...$shell_dirs
            --fail-on-errors
            --output-format json
        | complete
    )
    let stdout = ($res.stdout | str trim)
    if ($stdout | is-empty) {
        { arm: "shell_guard", passed: false, exit_code: $res.exit_code, stderr: ($res.stderr | str trim) } | to json -r | print
        exit 1
    }
    let parsed = ($stdout | from json)
    let error_count = ($parsed.error_count? | default 0)
    let finding_count = ($parsed.finding_count? | default 0)
    let function_length_count = (count_guard_rule $parsed "octet.guard.function_length")
    let nested_conditionals_count = (count_guard_rule $parsed "octet.guard.nested_conditionals")
    let ok = ($res.exit_code == 0) and ($error_count == 0) and ($function_length_count == 0) and ($nested_conditionals_count == 0)
    {
        arm: "shell_guard"
        passed: $ok
        shell_crates: ($shell_dirs | length)
        files_scanned: ($parsed.files_scanned? | default 0)
        elapsed_ms: ($parsed.elapsed_ms? | default 0)
        finding_count: $finding_count
        error_count: $error_count
        function_length_count: $function_length_count
        nested_conditionals_count: $nested_conditionals_count
    } | to json -r | print
    if not $ok {
        exit 1
    }
}

def "main workspace-crates-guard" [] {
    let root = (repo_root)
    let bin = (resolve_bin "cargo-octet")
    if ($bin | is-empty) {
        { arm: "workspace_crates_guard", passed: false, reason: "cargo-octet binary not found" } | to json -r | print
        exit 1
    }
    cd $root
    let crate_dirs = (
        glob "crates/*/src"
        | where {|p|
            ($p | path exists) and (not ($p | str ends-with "crates/molten-raft-runtime/src"))
        }
        | sort
    )
    let res = (
        ^$bin guard
            ...$crate_dirs
            --fail-on-errors
            --output-format json
        | complete
    )
    let stdout = ($res.stdout | str trim)
    if ($stdout | is-empty) {
        { arm: "workspace_crates_guard", passed: false, exit_code: $res.exit_code, stderr: ($res.stderr | str trim) } | to json -r | print
        exit 1
    }
    let parsed = ($stdout | from json)
    let error_count = ($parsed.error_count? | default 0)
    let finding_count = ($parsed.finding_count? | default 0)
    let nested_conditionals_count = (count_guard_rule $parsed "octet.guard.nested_conditionals")
    let ok = ($res.exit_code == 0) and ($error_count == 0) and ($nested_conditionals_count == 0)
    {
        arm: "workspace_crates_guard"
        passed: $ok
        workspace_crates: ($crate_dirs | length)
        files_scanned: ($parsed.files_scanned? | default 0)
        elapsed_ms: ($parsed.elapsed_ms? | default 0)
        finding_count: $finding_count
        error_count: $error_count
        nested_conditionals_count: $nested_conditionals_count
    } | to json -r | print
    if not $ok {
        exit 1
    }
}

def "main root-src-guard" [] {
    let root = (repo_root)
    let bin = (resolve_bin "cargo-octet")
    if ($bin | is-empty) {
        { arm: "root_src_guard", passed: false, reason: "cargo-octet binary not found" } | to json -r | print
        exit 1
    }
    cd $root
    let res = (
        ^$bin guard
            src
            --fail-on-errors
            --output-format json
        | complete
    )
    let stdout = ($res.stdout | str trim)
    if ($stdout | is-empty) {
        { arm: "root_src_guard", passed: false, exit_code: $res.exit_code, stderr: ($res.stderr | str trim) } | to json -r | print
        exit 1
    }
    let parsed = ($stdout | from json)
    let error_count = ($parsed.error_count? | default 0)
    let finding_count = ($parsed.finding_count? | default 0)
    let nested_conditionals_count = (count_guard_rule $parsed "octet.guard.nested_conditionals")
    let ok = ($res.exit_code == 0) and ($error_count == 0) and ($nested_conditionals_count == 0)
    {
        arm: "root_src_guard"
        passed: $ok
        files_scanned: ($parsed.files_scanned? | default 0)
        elapsed_ms: ($parsed.elapsed_ms? | default 0)
        finding_count: $finding_count
        error_count: $error_count
        nested_conditionals_count: $nested_conditionals_count
    } | to json -r | print
    if not $ok {
        exit 1
    }
}

def "main no-cheat-guard" [] {
    let root = (repo_root)
    let rg_bin = (resolve_bin "rg")
    if ($rg_bin | is-empty) {
        { arm: "no_cheat_guard", passed: false, reason: "rg binary not found" } | to json -r | print
        exit 1
    }
    cd $root

    # 1. Zero tigerstyle:: allow/expect suppressions across Rust sources.
    let ts_res = (^$rg_bin -n --glob '*.rs' 'tigerstyle::' crates src tests examples | complete)
    let ts_hits = (
        $ts_res.stdout
        | lines
        | where {|l| not ($l | is-empty) }
    )

    # 2. Zero tautological assertions (assert!(true), debug_assert!(!false), assert_eq!(x, x), etc.).
    let taut_bool_res = (
        ^$rg_bin -n --glob '*.rs' '(debug_)?assert!\(\s*(true|!false|1\s*==\s*1|0\s*==\s*0)\s*(,|\))' crates src tests examples
        | complete
    )
    let taut_eq_res = (
        ^$rg_bin -n -P --glob '*.rs' '(debug_)?assert_eq!\(\s*([a-zA-Z_][a-zA-Z0-9_.]*)\s*,\s*\2\s*(,|\))' crates src tests examples
        | complete
    )
    let taut_hits = (
        ($taut_bool_res.stdout | lines)
        | append ($taut_eq_res.stdout | lines)
        | where {|l| not ($l | is-empty) }
    )

    # 3. dylint.toml integrity: empty disabled_lints, deny nominal_domain_mode, no extra tables or loosened thresholds.
    let dylint_path = ($root | path join "dylint.toml")
    let dylint_doc = (open $dylint_path)
    let top_keys = ($dylint_doc | columns | sort)
    let octet_tbl = ($dylint_doc | get -o octet | default {})
    let octet_keys = ($octet_tbl | columns | sort)
    let allowed_octet_keys = ["core_source_scopes", "disabled_lints", "nominal_domain_mode"]
    let extra_octet_keys = ($octet_keys | where {|k| not ($k in $allowed_octet_keys) })
    let disabled_lints = ($octet_tbl | get -o disabled_lints | default ["MISSING"])
    let nominal_mode = ($octet_tbl | get -o nominal_domain_mode | default "")

    let dylint_ok = (
        ($top_keys == ["octet"])
        and ($extra_octet_keys | is-empty)
        and (($disabled_lints | length) == 0)
        and ($nominal_mode == "deny")
    )
    let ok = (($ts_hits | is-empty) and ($taut_hits | is-empty) and $dylint_ok)
    {
        arm: "no_cheat_guard"
        passed: $ok
        tigerstyle_suppression_count: ($ts_hits | length)
        tigerstyle_suppressions: ($ts_hits | first 10)
        tautological_assertion_count: ($taut_hits | length)
        tautological_assertions: ($taut_hits | first 10)
        dylint_toml_ok: $dylint_ok
        dylint_top_keys: $top_keys
        dylint_extra_octet_keys: $extra_octet_keys
        dylint_disabled_lints_count: ($disabled_lints | length)
        dylint_nominal_domain_mode: $nominal_mode
    } | to json -r | print
    if not $ok {
        exit 1
    }
}

def "main verdict" [] {
    let raw = ($in | default "" | str trim)
    let has_pass = ($raw | str contains "\"passed\":true") or ($raw | str contains "\"passed\": true")
    let has_fail = ($raw | str contains "\"passed\":false") or ($raw | str contains "\"passed\": false")
    let verdict = if ($raw | is-empty) or $has_fail or (not $has_pass) { "FAIL" } else { "PASS" }
    print $"SHIFT_LEFT_VERDICT=($verdict)"
    if $verdict != "PASS" {
        exit 1
    }
}

def main [] {
    print "usage: shift-left-gate.nu <preflight|octet-guard|octet-seams|vein-drift|lattice-lint|nostd-ratchet|plan-lock-sync|pure-core-guard|shell-guard|workspace-crates-guard|root-src-guard|no-cheat-guard|verdict>"
}
