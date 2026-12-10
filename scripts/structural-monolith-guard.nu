#!/usr/bin/env nu

# Phase 2 / Phase 4 structural monolith CI guard.
# Enforces four fail-closed invariants across a repository root:
#   1. Zero `parts/**/body.rs` `include!()` shards in Rust sources.
#   2. Zero `compat_module!` definitions or invocations in Rust sources.
#   3. At most one distinct `wasmtime` major version in `Cargo.lock`.
#   4. Zero retired Wasmtime-33 RPC crates (`wasmtime-rpc`, `wrpc-*`) in workspace `Cargo.toml` manifests.

def collect-rust-files [abs_root: string]: nothing -> list<string> {
    let scan_dirs = ["src", "tests", "crates", "examples", "benches"]
    $scan_dirs
    | each {|dir|
        let full = ($abs_root | path join $dir)
        if ($full | path exists) and (($full | path type) == "dir") {
            glob ($full | path join "**" "*.rs")
        } else {
            []
        }
    }
    | flatten
    | sort
}

def relative-display [abs_root: string, file_path: string]: nothing -> string {
    try {
        $file_path | path relative-to $abs_root
    } catch {
        $file_path
    }
}

def check-rust-source-invariants [abs_root: string]: nothing -> record<parts_include: list<record>, compat_module: list<record>, scanned_files: int> {
    let files = (collect-rust-files $abs_root)
    mut parts_violations = []
    mut compat_violations = []

    for file in $files {
        let content = (open --raw $file)
        let has_include = ($content | str contains "include!")
        let has_compat = ($content | str contains "compat_module")

        if (not $has_include) and (not $has_compat) {
            continue
        }

        let rel = (relative-display $abs_root $file)
        let all_lines = ($content | lines)
        let line_count = ($all_lines | length)

        for entry in ($all_lines | enumerate) {
            let idx = $entry.index
            let line = $entry.item
            let trimmed = ($line | str trim)

            if ($trimmed | str starts-with "//") {
                continue
            }

            if $has_include and ($trimmed | str contains "include!") {
                let single_hit = ($trimmed =~ 'include!\s*\([^)]*(parts/|body\.rs)')
                let multi_hit = if (not $single_hit) and ($trimmed =~ 'include!\s*\(') and (not ($trimmed | str contains ")")) {
                    let window_end = ([$line_count, ($idx + 8)] | math min)
                    let joined = (
                        $all_lines
                        | slice $idx..<$window_end
                        | where {|l| not (($l | str trim) | str starts-with "//") }
                        | str join " "
                    )
                    $joined =~ 'include!\s*\([^)]*(parts/|body\.rs)'
                } else {
                    false
                }

                if $single_hit or $multi_hit {
                    $parts_violations = ($parts_violations | append {
                        file: $rel
                        line: ($idx + 1)
                        snippet: $trimmed
                    })
                }
            }

            if $has_compat and ($trimmed | str contains "compat_module") {
                let is_def = ($trimmed =~ 'macro_rules!\s+compat_module\b')
                let is_call = ($trimmed =~ '\bcompat_module!')
                if $is_def or $is_call {
                    $compat_violations = ($compat_violations | append {
                        file: $rel
                        line: ($idx + 1)
                        snippet: $trimmed
                    })
                }
            }
        }
    }

    {
        parts_include: $parts_violations
        compat_module: $compat_violations
        scanned_files: ($files | length)
    }
}

def check-single-wasmtime-major [abs_root: string]: nothing -> record {
    let lock_path = ($abs_root | path join "Cargo.lock")
    if not ($lock_path | path exists) {
        return {
            id: "single-wasmtime-major"
            passed: false
            summary: "Cargo.lock not found"
            versions: []
            majors: []
            violations: [
                {
                    file: "Cargo.lock"
                    detail: "Cargo.lock is missing; cannot verify single wasmtime major version"
                }
            ]
        }
    }

    let parsed = try {
        open --raw $lock_path | from toml
    } catch {|err|
        return {
            id: "single-wasmtime-major"
            passed: false
            summary: "Failed to parse Cargo.lock"
            versions: []
            majors: []
            violations: [
                {
                    file: "Cargo.lock"
                    detail: $"Failed to parse Cargo.lock as TOML: ($err.msg)"
                }
            ]
        }
    }

    let packages = ($parsed | get --optional package | default [])
    let wasmtime_versions = (
        $packages
        | where {|pkg| ($pkg | get --optional name | default "") == "wasmtime" }
        | each {|pkg| $pkg | get --optional version | default "" }
        | where {|ver| ($ver | str length) > 0 }
        | sort
    )
    let distinct_majors = (
        $wasmtime_versions
        | each {|ver| $ver | split row "." | first }
        | uniq
        | sort
    )

    if ($distinct_majors | length) > 1 {
        let ver_list = ($wasmtime_versions | str join ", ")
        let major_list = ($distinct_majors | str join ", ")
        {
            id: "single-wasmtime-major"
            passed: false
            summary: $"multiple wasmtime major versions in Cargo.lock: ($major_list) \(versions: ($ver_list)\)"
            versions: $wasmtime_versions
            majors: $distinct_majors
            violations: [
                {
                    file: "Cargo.lock"
                    detail: $"multiple wasmtime major versions found: majors=[($major_list)], versions=[($ver_list)]"
                }
            ]
        }
    } else {
        let ver_desc = if ($wasmtime_versions | is-empty) {
            "none"
        } else {
            $wasmtime_versions | str join ", "
        }
        {
            id: "single-wasmtime-major"
            passed: true
            summary: $"single wasmtime major version in Cargo.lock \(($ver_desc)\)"
            versions: $wasmtime_versions
            majors: $distinct_majors
            violations: []
        }
    }
}

def is-retired-rpc-crate [name: string]: nothing -> bool {
    ($name == "wasmtime-rpc") or ($name | str starts-with "wrpc-")
}

def inspect-dep-table [rel_path: string, section: string, table: any]: nothing -> list<record> {
    if ($table | describe) !~ '^record' {
        return []
    }

    mut hits = []
    for entry in ($table | transpose key val) {
        let dep_key = ($entry.key | into string)
        if (is-retired-rpc-crate $dep_key) {
            $hits = ($hits | append {
                file: $rel_path
                section: $section
                crate: $dep_key
                detail: $"retired crate '($dep_key)' declared in [($section)]"
            })
        }

        if (($entry.val | describe) =~ '^record') {
            let pkg_name = ($entry.val | get --optional package | default "")
            if (($pkg_name | describe) == "string") and ($pkg_name != $dep_key) and (is-retired-rpc-crate $pkg_name) {
                $hits = ($hits | append {
                    file: $rel_path
                    section: $section
                    crate: $pkg_name
                    detail: $"retired crate '($pkg_name)' \(aliased as '($dep_key)'\) declared in [($section)]"
                })
            }
        }
    }
    $hits
}

def collect-manifest-files [abs_root: string]: nothing -> list<string> {
    mut manifests = []
    let root_manifest = ($abs_root | path join "Cargo.toml")
    if ($root_manifest | path exists) {
        $manifests = ($manifests | append $root_manifest)
    }

    let crates_dir = ($abs_root | path join "crates")
    if ($crates_dir | path exists) and (($crates_dir | path type) == "dir") {
        let crate_manifests = (glob ($crates_dir | path join "*" "Cargo.toml") | sort)
        $manifests = ($manifests | append $crate_manifests)
    }
    $manifests
}

def check-retired-rpc-crates [abs_root: string]: nothing -> record {
    let root_manifest = ($abs_root | path join "Cargo.toml")
    if not ($root_manifest | path exists) {
        return {
            id: "zero-retired-wasmtime-rpc-crates"
            passed: false
            summary: "root Cargo.toml not found"
            scanned_manifests: 0
            violations: [
                {
                    file: "Cargo.toml"
                    section: "manifest"
                    crate: ""
                    detail: "root Cargo.toml is missing; cannot verify retired wasmtime-rpc / wrpc-* crate absence"
                }
            ]
        }
    }

    let manifests = (collect-manifest-files $abs_root)
    let dep_sections = ["dependencies", "dev-dependencies", "build-dependencies"]
    mut violations = []

    for manifest in $manifests {
        let rel = (relative-display $abs_root $manifest)
        let load_res = try {
            { ok: true, doc: (open --raw $manifest | from toml), error: "" }
        } catch {|err|
            { ok: false, doc: null, error: $err.msg }
        }

        if not $load_res.ok {
            $violations = ($violations | append {
                file: $rel
                section: "manifest"
                crate: ""
                detail: $"Failed to parse ($rel) as TOML: ($load_res.error)"
            })
            continue
        }

        let parsed = $load_res.doc

        for sec in $dep_sections {
            let tbl = ($parsed | get --optional $sec)
            if $tbl != null {
                $violations = ($violations | append (inspect-dep-table $rel $sec $tbl))
            }
        }

        let ws_deps = ($parsed | get --optional workspace | default {} | get --optional dependencies)
        if $ws_deps != null {
            $violations = ($violations | append (inspect-dep-table $rel "workspace.dependencies" $ws_deps))
        }

        let target_tbl = ($parsed | get --optional target)
        if ($target_tbl != null) and (($target_tbl | describe) =~ '^record') {
            for target_entry in ($target_tbl | transpose cfg spec) {
                if (($target_entry.spec | describe) =~ '^record') {
                    for sec in $dep_sections {
                        let tdeps = ($target_entry.spec | get --optional $sec)
                        if $tdeps != null {
                            let sec_label = $"target.($target_entry.cfg).($sec)"
                            $violations = ($violations | append (inspect-dep-table $rel $sec_label $tdeps))
                        }
                    }
                }
            }
        }
    }

    let passed = ($violations | is-empty)
    {
        id: "zero-retired-wasmtime-rpc-crates"
        passed: $passed
        summary: (if $passed {
            $"zero wasmtime-rpc / wrpc-* crates across ($manifests | length) manifests"
        } else {
            $"found ($violations | length) retired wasmtime-rpc / wrpc-* dependency violation\(s\)"
        })
        scanned_manifests: ($manifests | length)
        violations: $violations
    }
}

def format-source-violation [v: record]: nothing -> string {
    $"  - ($v.file):($v.line): ($v.snippet)"
}

def main [
    --root: string = "."   # Repository root directory to inspect
    --json                 # Output a structured JSON report
] {
    if not ($root | path exists) {
        let err_msg = $"structural-monolith-guard: root path does not exist: ($root)"
        if $json {
            {
                root: $root
                passed: false
                error: $err_msg
                invariants: []
            } | to json --indent 2 | print
        } else {
            print --stderr $err_msg
        }
        exit 1
    }

    let abs_root = ($root | path expand)
    let rust_results = (check-rust-source-invariants $abs_root)
    let wasmtime_result = (check-single-wasmtime-major $abs_root)
    let rpc_result = (check-retired-rpc-crates $abs_root)

    let inv1 = {
        id: "zero-parts-body-include"
        passed: ($rust_results.parts_include | is-empty)
        summary: (if ($rust_results.parts_include | is-empty) {
            $"zero parts/**/body.rs include!\(\) shards across ($rust_results.scanned_files) Rust files"
        } else {
            $"found ($rust_results.parts_include | length) parts/**/body.rs include!\(\) shard violation\(s\)"
        })
        violations: $rust_results.parts_include
    }

    let inv2 = {
        id: "zero-compat-module"
        passed: ($rust_results.compat_module | is-empty)
        summary: (if ($rust_results.compat_module | is-empty) {
            $"zero compat_module! definitions or invocations across ($rust_results.scanned_files) Rust files"
        } else {
            $"found ($rust_results.compat_module | length) compat_module! violation\(s\)"
        })
        violations: $rust_results.compat_module
    }

    let invariants = [$inv1, $inv2, $wasmtime_result, $rpc_result]
    let all_passed = ($invariants | all {|inv| $inv.passed })

    if $json {
        {
            root: $abs_root
            passed: $all_passed
            invariants: $invariants
        } | to json --indent 2 | print
    } else {
        print $"structural-monolith-guard: root=($abs_root)"
        for inv in $invariants {
            let status = if $inv.passed { "PASS" } else { "FAIL" }
            print $"[($status)] ($inv.id): ($inv.summary)"
            if not $inv.passed {
                let max_show = 20
                let shown = ($inv.violations | first $max_show)
                for v in $shown {
                    if ($v | get --optional snippet) != null {
                        print (format-source-violation $v)
                    } else {
                        print $"  - ($v.file): ($v.detail)"
                    }
                }
                let remaining = (($inv.violations | length) - ($shown | length))
                if $remaining > 0 {
                    print $"  ... and ($remaining) more violation\(s\)"
                }
            }
        }
        let overall = if $all_passed { "PASS" } else { "FAIL" }
        print $"structural-monolith-guard: ($overall)"
    }

    if not $all_passed {
        exit 1
    }
}
