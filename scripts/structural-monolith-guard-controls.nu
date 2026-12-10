#!/usr/bin/env nu

# Planted positive & negative control suite for `scripts/structural-monolith-guard.nu`.
# Exercises 5 isolated fixtures in a pure-Nushell temporary workspace (zero POSIX coreutils):
#   1. Clean positive control -> PASS (exit 0)
#   2. Planted `parts/**/body.rs` `include!()` -> FAIL (non-zero, mentions `include!` and `parts/`)
#   3. Planted `compat_module!(foo, bar);` -> FAIL (non-zero, mentions `compat_module!`)
#   4. Planted duplicate `wasmtime` majors (33.0.0 + 43.0.0) in Cargo.lock -> FAIL (non-zero, mentions `wasmtime`)
#   5. Planted retired `wasmtime-rpc` crate in Cargo.toml -> FAIL (non-zero, mentions `wasmtime-rpc`)

const DEFAULT_GUARD_SCRIPT = (path self "structural-monolith-guard.nu")

def seed-clean-fixture [dir: string] {
    mkdir ($dir | path join "src")

    "pub fn healthy_root() -> u32 {\n    42\n}\n"
    | save --force ($dir | path join "src" "lib.rs")

    (
        [
            "[package]"
            'name = "control-fixture"'
            'version = "0.1.0"'
            'edition = "2024"'
            ""
            "[dependencies]"
            'wasmtime = "43.0.0"'
        ]
        | str join "\n"
        | $"($in)\n"
    )
    | save --force ($dir | path join "Cargo.toml")

    (
        [
            "version = 4"
            ""
            "[[package]]"
            'name = "control-fixture"'
            'version = "0.1.0"'
            ""
            "[[package]]"
            'name = "wasmtime"'
            'version = "43.0.0"'
        ]
        | str join "\n"
        | $"($in)\n"
    )
    | save --force ($dir | path join "Cargo.lock")
}

def invoke-guard [guard_script: string, fixture_dir: string]: nothing -> record<stdout: string, stderr: string, exit_code: int> {
    do { ^$nu.current-exe --no-config-file $guard_script --root $fixture_dir } | complete
}

def evaluate-control [
    name: string
    expect_pass: bool
    required_terms: list<string>
    result: record<stdout: string, stderr: string, exit_code: int>
]: nothing -> record<name: string, passed: bool, detail: string> {
    let combined = $"($result.stdout)\n($result.stderr)"

    if $expect_pass {
        if $result.exit_code == 0 {
            return {
                name: $name
                passed: true
                detail: "passed as expected (exit 0)"
            }
        }
        return {
            name: $name
            passed: false
            detail: $"expected exit 0, got ($result.exit_code)\n($combined)"
        }
    }

    if $result.exit_code == 0 {
        return {
            name: $name
            passed: false
            detail: $"expected non-zero exit, got 0\n($combined)"
        }
    }

    let missing = ($required_terms | where {|term| not ($combined | str contains $term) })
    if not ($missing | is-empty) {
        let missing_str = ($missing | str join ", ")
        return {
            name: $name
            passed: false
            detail: $"exited ($result.exit_code) but output missed required term\(s\): ($missing_str)\n($combined)"
        }
    }

    let matched_terms = ($required_terms | str join ", ")
    {
        name: $name
        passed: true
        detail: $"failed closed as expected \(exit ($result.exit_code), matched: ($matched_terms)\)"
    }
}

def run-controls [guard_script: string, scratch_root: string]: nothing -> list<record<name: string, passed: bool, detail: string>> {
    # 1. Clean positive control
    let dir_clean = ($scratch_root | path join "01-clean-positive")
    seed-clean-fixture $dir_clean
    let res_clean = (invoke-guard $guard_script $dir_clean)
    let c1 = (evaluate-control "clean-positive" true [] $res_clean)

    # 2. Planted parts/**/body.rs include!() negative control
    let dir_include = ($scratch_root | path join "02-planted-parts-include")
    seed-clean-fixture $dir_include
    mkdir ($dir_include | path join "src" "parts" "p000")
    "pub fn shard() {}\n" | save --force ($dir_include | path join "src" "parts" "p000" "body.rs")
    'include!("parts/p000/body.rs");' | $"($in)\n" | save --force ($dir_include | path join "src" "lib.rs")
    let res_include = (invoke-guard $guard_script $dir_include)
    let c2 = (evaluate-control "planted-parts-body-include" false [
        "[FAIL] zero-parts-body-include:"
        "include!"
        "parts/"
        "[PASS] zero-compat-module:"
        "[PASS] single-wasmtime-major:"
        "[PASS] zero-retired-wasmtime-rpc-crates:"
    ] $res_include)

    # 3. Planted compat_module!(foo, bar); negative control
    let dir_compat = ($scratch_root | path join "03-planted-compat-module")
    seed-clean-fixture $dir_compat
    "compat_module!(foo, bar);\n" | save --force ($dir_compat | path join "src" "lib.rs")
    let res_compat = (invoke-guard $guard_script $dir_compat)
    let c3 = (evaluate-control "planted-compat-module" false [
        "[PASS] zero-parts-body-include:"
        "[FAIL] zero-compat-module:"
        "compat_module!"
        "[PASS] single-wasmtime-major:"
        "[PASS] zero-retired-wasmtime-rpc-crates:"
    ] $res_compat)

    # 4. Planted duplicate wasmtime major versions (33.0.0 + 43.0.0) in Cargo.lock
    let dir_wasmtime = ($scratch_root | path join "04-planted-dual-wasmtime")
    seed-clean-fixture $dir_wasmtime
    (
        [
            "version = 4"
            ""
            "[[package]]"
            'name = "control-fixture"'
            'version = "0.1.0"'
            ""
            "[[package]]"
            'name = "wasmtime"'
            'version = "33.0.0"'
            ""
            "[[package]]"
            'name = "wasmtime"'
            'version = "43.0.0"'
        ]
        | str join "\n"
        | $"($in)\n"
    )
    | save --force ($dir_wasmtime | path join "Cargo.lock")
    let res_wasmtime = (invoke-guard $guard_script $dir_wasmtime)
    let c4 = (evaluate-control "planted-dual-wasmtime-major" false [
        "[PASS] zero-parts-body-include:"
        "[PASS] zero-compat-module:"
        "[FAIL] single-wasmtime-major:"
        "wasmtime"
        "[PASS] zero-retired-wasmtime-rpc-crates:"
    ] $res_wasmtime)

    # 5. Planted retired wasmtime-rpc crate in Cargo.toml
    let dir_rpc = ($scratch_root | path join "05-planted-wasmtime-rpc")
    seed-clean-fixture $dir_rpc
    (
        [
            "[package]"
            'name = "control-fixture"'
            'version = "0.1.0"'
            'edition = "2024"'
            ""
            "[dependencies]"
            'wasmtime = "43.0.0"'
            'wasmtime-rpc = "0.1.0"'
        ]
        | str join "\n"
        | $"($in)\n"
    )
    | save --force ($dir_rpc | path join "Cargo.toml")
    let res_rpc = (invoke-guard $guard_script $dir_rpc)
    let c5 = (evaluate-control "planted-retired-wasmtime-rpc" false [
        "[PASS] zero-parts-body-include:"
        "[PASS] zero-compat-module:"
        "[PASS] single-wasmtime-major:"
        "[FAIL] zero-retired-wasmtime-rpc-crates:"
        "wasmtime-rpc"
    ] $res_rpc)

    [$c1, $c2, $c3, $c4, $c5]
}

def main [
    --guard: string = ""   # Optional path to structural-monolith-guard.nu
] {
    let guard_script = if ($guard | is-empty) {
        $DEFAULT_GUARD_SCRIPT
    } else {
        $guard | path expand
    }

    if not ($guard_script | path exists) {
        print --stderr $"structural-monolith-guard-controls: guard script not found: ($guard_script)"
        exit 1
    }

    let tmp_base = ($env.TMPDIR? | default "/tmp")
    let scratch_root = ($tmp_base | path join $"structural-guard-controls-(random chars --length 8)")
    mkdir $scratch_root

    let outcome = try {
        let results = (run-controls $guard_script $scratch_root)
        { ok: true, results: $results, error: "" }
    } catch {|err|
        { ok: false, results: [], error: $err.msg }
    }

    if ($scratch_root | path exists) {
        rm --recursive --force $scratch_root
    }

    if not $outcome.ok {
        print --stderr $"structural-monolith-guard-controls: unexpected error: ($outcome.error)"
        exit 1
    }

    print $"structural-monolith-guard-controls: guard=($guard_script)"
    for r in $outcome.results {
        let status = if $r.passed { "PASS" } else { "FAIL" }
        print $"[($status)] ($r.name): ($r.detail)"
    }

    let passed_count = ($outcome.results | where passed | length)
    let total_count = ($outcome.results | length)
    let all_passed = ($outcome.results | all {|r| $r.passed })
    let overall = if $all_passed { "PASS" } else { "FAIL" }
    print $"structural-monolith-guard-controls: ($overall) \(($passed_count)/($total_count)\)"

    if not $all_passed {
        exit 1
    }
}
