#!/usr/bin/env nu
# Pure-Nushell Zero-Nix DevShell Launcher & Checker for OnixResearch/aspen.
#
# Reads declarative `mantle.devshell.ncl` (via `nickel export`, with native fallback)
# and resolves required tools + pkg-config deps directly from PATH, user/system
# profiles, `/mantle/store`, or `/nix/store` — ZERO `nix develop` evaluation and
# ZERO `nix` binary invocations.
#
# Usage:
#   nu scripts/mantle_shell.nu --check [--json] [--no-cache] [--repo-root <dir>]
#   nu scripts/mantle_shell.nu --exec <cmd...>
#   nu scripts/mantle_shell.nu --print-env [--json] [--accel]

const NIX_INVOCATIONS = 0

def native-fallback-spec []: nothing -> record {
    {
        schema: "mantle.devshell.v1",
        repo: "OnixResearch/aspen",
        nix_invocations_allowed: 0,
        store_roots: ["/mantle/store", "/nix/store"],
        required_tools: {
            rustc: {
                bin: "rustc",
                description: "Rust nightly compiler matching rust-toolchain.toml",
                store_name_prefixes: ["rust-default-", "rustc-"],
                exclude_patterns: [".drv", "-musl-", "-aarch64-", "-doc", "-man", "-nls", "-dev"],
                version_args: ["--version"],
            },
            cargo: {
                bin: "cargo",
                description: "Cargo workspace build driver",
                store_name_prefixes: ["rust-default-", "cargo-"],
                exclude_patterns: [".drv", "-musl-", "-aarch64-", "-doc", "-man", "-nls", "-dev"],
                version_args: ["--version"],
            },
            clang: {
                bin: "clang",
                description: "Clang C/C++ compiler and linker driver",
                store_name_prefixes: ["clang-wrapper-", "clang-"],
                exclude_patterns: [".drv", "-musl-", "-aarch64-", "-doc", "-man", "-nls", "-dev"],
                version_args: ["--version"],
            },
            mold: {
                bin: "mold",
                description: "Fast ELF linker",
                store_name_prefixes: ["mold-unwrapped-wrapper-", "mold-"],
                exclude_patterns: [".drv", "-musl-", "-aarch64-", "-doc", "-man", "-nls", "-dev"],
                version_args: ["--version"],
            },
            "pkg-config": {
                bin: "pkg-config",
                description: "Native library discovery",
                store_name_prefixes: ["pkg-config-wrapper-", "pkg-config-"],
                exclude_patterns: [".drv", "-musl-", "-aarch64-", "-doc", "-man", "-nls", "-dev"],
                version_args: ["--version"],
            },
            ar: {
                bin: "ar",
                description: "Static archive tool",
                store_name_prefixes: ["binutils-wrapper-", "llvm-binutils-wrapper-", "binutils-"],
                exclude_patterns: [".drv", "-musl-", "-aarch64-", "-doc", "-man", "-nls", "-dev"],
                version_args: ["--version"],
            },
            nu: {
                bin: "nu",
                description: "Nushell interpreter",
                store_name_prefixes: ["nushell-"],
                exclude_patterns: [".drv", "-musl-", "-aarch64-", "-doc", "-man", "-nls", "-dev"],
                version_args: ["--version"],
            },
            nickel: {
                bin: "nickel",
                description: "Nickel configuration evaluator",
                store_name_prefixes: ["nickel-1.", "nickel-lang-1.", "nickel-lang-"],
                exclude_patterns: [".drv", "-musl-", "-aarch64-", "-doc", "-man", "-nls", "-dev"],
                version_args: ["--version"],
            },
            b3sum: {
                bin: "b3sum",
                description: "BLAKE3 hasher",
                store_name_prefixes: ["b3sum-"],
                exclude_patterns: [".drv", "-musl-", "-aarch64-", "-doc", "-man", "-nls", "-dev"],
                version_args: ["--version"],
            },
            jq: {
                bin: "jq",
                description: "JSON processor",
                store_name_prefixes: ["jq-"],
                exclude_patterns: [".drv", "-musl-", "-aarch64-", "-doc", "-man", "-nls", "-dev"],
                version_args: ["--version"],
            },
        },
        optional_tools: {
            rustfmt: {
                bin: "rustfmt",
                description: "Rust source formatter",
                store_name_prefixes: ["rust-default-", "rustfmt-"],
                exclude_patterns: [".drv", "-musl-", "-aarch64-", "-doc", "-man", "-nls", "-dev"],
                version_args: ["--version"],
            },
            "cargo-nextest": {
                bin: "cargo-nextest",
                description: "Fast Cargo test runner",
                store_name_prefixes: ["cargo-nextest-"],
                exclude_patterns: [".drv", "-musl-", "-aarch64-", "-doc", "-man", "-nls", "-dev"],
                version_args: ["--version"],
            },
            "cargo-watch": {
                bin: "cargo-watch",
                description: "Interactive Cargo file-watching loop",
                store_name_prefixes: ["cargo-watch-"],
                exclude_patterns: [".drv", "-musl-", "-aarch64-", "-doc", "-man", "-nls", "-dev"],
                version_args: ["--version"],
            },
            "rust-analyzer": {
                bin: "rust-analyzer",
                description: "Rust language server",
                store_name_prefixes: ["rust-analyzer-"],
                exclude_patterns: [".drv", "-musl-", "-aarch64-", "-doc", "-man", "-nls", "-dev"],
                version_args: ["--version"],
            },
            steel: {
                bin: "steel",
                description: "Embedded Steel Scheme CLI",
                store_name_prefixes: ["steel-"],
                exclude_patterns: [".drv", "-musl-", "-aarch64-", "-doc", "-man", "-nls", "-dev"],
                version_args: ["--version"],
            },
            wasmtime: {
                bin: "wasmtime",
                description: "WebAssembly runtime CLI",
                store_name_prefixes: ["wasmtime-"],
                exclude_patterns: [".drv", "-musl-", "-aarch64-", "-doc", "-man", "-nls", "-dev"],
                version_args: ["--version"],
            },
            quint: {
                bin: "quint",
                description: "Quint model checker",
                store_name_prefixes: ["quint-cli-", "quint-"],
                exclude_patterns: [".drv", "-musl-", "-aarch64-", "-doc", "-man", "-nls", "-dev"],
                version_args: ["--version"],
            },
            "cargo-octet": {
                bin: "cargo-octet",
                description: "Pinned Octet architectural linter",
                store_name_prefixes: ["cargo-octet-"],
                exclude_patterns: [".drv", "-musl-", "-aarch64-", "-doc", "-man", "-nls", "-dev"],
                version_args: ["--version"],
            },
        },
        pkgconfig_deps: {
            "openssl-dev": {
                package: "openssl",
                pc_file: "openssl.pc",
                description: "OpenSSL development headers and pkg-config metadata",
                store_name_prefixes: ["openssl-3.", "openssl-"],
                required_suffix: "-dev",
                exclude_patterns: [".drv", "-musl-", "-aarch64-"],
                subdir: "lib/pkgconfig",
            },
            "zlib-dev": {
                package: "zlib",
                pc_file: "zlib.pc",
                description: "zlib development headers and pkg-config metadata",
                store_name_prefixes: ["zlib-1.", "zlib-"],
                required_suffix: "-dev",
                exclude_patterns: [".drv", "-musl-", "-aarch64-", "zlib-ng-"],
                subdir: "lib/pkgconfig",
            },
        },
        env_policy: {
            RUSTC_WRAPPER: "",
            RUSTC_WRAPPER_OPT_IN: "mantle rust-cache cargo-accel",
            CARGO_INCREMENTAL: "0",
            TMPDIR: "/tmp",
            OPENSSL_PKG_CONFIG_AUTO: true,
        },
        linker_policy: {
            linker: "clang",
            mold_flag: "-fuse-ld=mold",
        },
    }
}

def resolve-repo-root [explicit_root: string]: nothing -> string {
    if not ($explicit_root | is-empty) {
        return ($explicit_root | path expand)
    }
    let cwd = (pwd)
    if ($cwd | path join "mantle.devshell.ncl" | path exists) {
        return $cwd
    }
    let script_repo = ($env.CURRENT_FILE | path dirname | path dirname)
    if ($script_repo | path join "mantle.devshell.ncl" | path exists) {
        return $script_repo
    }
    $cwd
}

def cache-file-path []: nothing -> string {
    let base = ($env.XDG_CACHE_HOME? | default (($env.HOME? | default "/tmp") | path join ".cache"))
    $base | path join "mantle" "aspen-devshell-resolved-v1.json"
}

def load-cache [use_cache: bool]: nothing -> record {
    if not $use_cache {
        return { tools: {}, pkgconfig: {} }
    }
    let p = (cache-file-path)
    if not ($p | path exists) {
        return { tools: {}, pkgconfig: {} }
    }
    try {
        let parsed = (open $p)
        {
            tools: ($parsed.tools? | default {}),
            pkgconfig: ($parsed.pkgconfig? | default {}),
        }
    } catch {
        { tools: {}, pkgconfig: {} }
    }
}

def save-cache [tools_map: record, pkgconfig_map: record]: nothing -> nothing {
    let p = (cache-file-path)
    try {
        mkdir ($p | path dirname)
        {
            schema: "mantle.devshell-cache.v1",
            repo: "OnixResearch/aspen",
            tools: $tools_map,
            pkgconfig: $pkgconfig_map,
        } | to json --indent 2 | save --force $p
    } catch {
        # Cache write failure is non-fatal (read-only home/sandbox)
    }
}

def profile-bin-dirs []: nothing -> list<string> {
    let home = ($env.HOME? | default "")
    let user = ($env.USER? | default "")
    mut dirs = []
    if not ($home | is-empty) {
        $dirs = ($dirs | append ($home | path join ".cargo" "bin"))
        $dirs = ($dirs | append ($home | path join ".local" "bin"))
    }
    if not ($user | is-empty) {
        $dirs = ($dirs | append $"/etc/profiles/per-user/($user)/bin")
    }
    $dirs = ($dirs | append "/run/current-system/sw/bin")
    $dirs
}

def resolve-tool-fast [
    name: string
    bin: string
    prof_dirs: list<string>
    cached_tools: record
]: nothing -> record {
    let env_key = (($name | str replace --all "-" "_" | str uppercase) + "_BIN")
    let env_override = ($env | get -o $env_key | default "" | str trim)
    if (not ($env_override | is-empty)) and ($env_override | path exists) {
        return { found: true, path: ($env_override | path expand), source: $"env:($env_key)" }
    }

    let direct = (which $bin | get -o 0.path | default "")
    if (not ($direct | is-empty)) and ($direct | path exists) {
        return { found: true, path: $direct, source: "PATH" }
    }

    for d in $prof_dirs {
        let candidate = ($d | path join $bin)
        if ($candidate | path exists) {
            return { found: true, path: $candidate, source: $"profile:($d)" }
        }
    }

    let cached_path = ($cached_tools | get -o $name | default "")
    if (not ($cached_path | is-empty)) and ($cached_path | path exists) {
        let src = if ($cached_path | str starts-with "/mantle/store/") {
            "mantle_store_cache"
        } else if ($cached_path | str starts-with "/nix/store/") {
            "nix_store_cache"
        } else {
            "cache"
        }
        return { found: true, path: $cached_path, source: $src }
    }

    { found: false, path: "", source: "unresolved" }
}

def resolve-pkgconfig-fast [
    name: string
    pc_file: string
    cached_pc: record
]: nothing -> record {
    let existing_pc_path = ($env.PKG_CONFIG_PATH? | default "")
    if not ($existing_pc_path | is-empty) {
        for d in ($existing_pc_path | split row ":") {
            if (not ($d | is-empty)) and (($d | path join $pc_file) | path exists) {
                return { found: true, path: $d, pc_file_path: ($d | path join $pc_file), source: "PKG_CONFIG_PATH" }
            }
        }
    }

    let cached_dir = ($cached_pc | get -o $name | default "")
    if (not ($cached_dir | is-empty)) and (($cached_dir | path join $pc_file) | path exists) {
        let src = if ($cached_dir | str starts-with "/mantle/store/") {
            "mantle_store_cache"
        } else if ($cached_dir | str starts-with "/nix/store/") {
            "nix_store_cache"
        } else {
            "cache"
        }
        return { found: true, path: $cached_dir, pc_file_path: ($cached_dir | path join $pc_file), source: $src }
    }

    { found: false, path: "", pc_file_path: "", source: "unresolved" }
}

def query-store-candidates [
    store_roots: list<string>
    name_prefixes: list<string>
]: nothing -> list<string> {
    if ($name_prefixes | is-empty) {
        return []
    }
    let unique_prefixes = ($name_prefixes | uniq)
    mut candidates = []

    for root in $store_roots {
        if not ($root | path exists) {
            continue
        }
        if $root == "/nix/store" and ("/nix/var/nix/db/db.sqlite" | path exists) {
            # Fast read-only SQLite covering-index scan via Nushell built-in SQLite (zero `nix` binary!)
            let clauses = ($unique_prefixes | each {|pref|
                let safe = ($"-($pref)" | str replace --all "'" "''")
                $"instr\(path, '($safe)'\) > 0"
            } | str join " OR ")
            let sql = $"SELECT path FROM ValidPaths WHERE ($clauses)"
            let rows = try {
                open /nix/var/nix/db/db.sqlite | query db $sql | get path
            } catch {
                []
            }
            $candidates = ($candidates | append $rows)
        } else {
            for pref in $unique_prefixes {
                let hits = try {
                    glob --depth 1 ($root | path join $"*-($pref)*")
                } catch {
                    []
                }
                $candidates = ($candidates | append $hits)
            }
        }
    }

    $candidates | uniq
}

def store-name-key [store_path: string]: nothing -> string {
    let base = ($store_path | path basename)
    if ($base | str length) > 33 {
        $base | str substring 33..
    } else {
        $base
    }
}

def pick-tool-from-candidates [
    candidates: list<string>
    bin: string
    name_prefixes: list<string>
    exclude_patterns: list<string>
]: nothing -> record {
    for store_prefix in ["/mantle/store/" "/nix/store/"] {
        let prefix_label = if $store_prefix == "/mantle/store/" { "mantle_store" } else { "nix_store" }
        let scoped = ($candidates | where {|p| $p | str starts-with $store_prefix })
        if ($scoped | is-empty) {
            continue
        }
        for pref in $name_prefixes {
            let matching = (
                $scoped
                | each {|p| { path: $p, sort_key: (store-name-key $p) } }
                | where {|m|
                    ($m.sort_key | str starts-with $pref) and ($exclude_patterns | all {|ex| not ($m.path | str contains $ex) })
                }
                | sort-by sort_key --reverse
            )
            for m in $matching {
                let bin_path = ($m.path | path join "bin" $bin)
                if ($bin_path | path exists) {
                    return { found: true, path: $bin_path, source: $prefix_label }
                }
            }
        }
    }
    { found: false, path: "", source: "missing" }
}

def pick-pkgconfig-from-candidates [
    candidates: list<string>
    subdir: string
    pc_file: string
    name_prefixes: list<string>
    required_suffix: string
    exclude_patterns: list<string>
]: nothing -> record {
    for store_prefix in ["/mantle/store/" "/nix/store/"] {
        let prefix_label = if $store_prefix == "/mantle/store/" { "mantle_store" } else { "nix_store" }
        let scoped = ($candidates | where {|p| $p | str starts-with $store_prefix })
        if ($scoped | is-empty) {
            continue
        }
        for pref in $name_prefixes {
            let matching = (
                $scoped
                | each {|p| { path: $p, sort_key: (store-name-key $p) } }
                | where {|m|
                    let suffix_ok = if ($required_suffix | is-empty) { true } else { $m.sort_key | str ends-with $required_suffix }
                    ($m.sort_key | str starts-with $pref) and $suffix_ok and ($exclude_patterns | all {|ex| not ($m.path | str contains $ex) })
                }
                | sort-by sort_key --reverse
            )
            for m in $matching {
                let pc_dir = ($m.path | path join $subdir)
                let pc_full = ($pc_dir | path join $pc_file)
                if ($pc_full | path exists) {
                    return { found: true, path: $pc_dir, pc_file_path: $pc_full, source: $prefix_label }
                }
            }
        }
    }
    { found: false, path: "", pc_file_path: "", source: "missing" }
}

def resolve-devshell [
    repo_root: string
    use_cache: bool
    enable_accel: bool
]: nothing -> record {
    let t0 = (date now)
    let prof_dirs = (profile-bin-dirs)
    let cache = (load-cache $use_cache)
    let fallback = (native-fallback-spec)
    let devshell_ncl = ($repo_root | path join "mantle.devshell.ncl")

    # Step 1: Fast-resolve nickel so we can load mantle.devshell.ncl declaratively.
    mut nickel_res = (resolve-tool-fast "nickel" "nickel" $prof_dirs $cache.tools)
    mut prefetched_candidates = []
    mut queried_store = false

    # If nickel isn't cached/on PATH yet, collect ALL unresolved fallback prefixes in ONE store pass!
    if not $nickel_res.found {
        mut cold_prefixes = []
        for entry in ($fallback.required_tools | transpose name spec) {
            let r = (resolve-tool-fast $entry.name $entry.spec.bin $prof_dirs $cache.tools)
            if not $r.found {
                $cold_prefixes = ($cold_prefixes | append $entry.spec.store_name_prefixes)
            }
        }
        for entry in ($fallback.optional_tools | transpose name spec) {
            let r = (resolve-tool-fast $entry.name $entry.spec.bin $prof_dirs $cache.tools)
            if not $r.found {
                $cold_prefixes = ($cold_prefixes | append $entry.spec.store_name_prefixes)
            }
        }
        for entry in ($fallback.pkgconfig_deps | transpose name spec) {
            let r = (resolve-pkgconfig-fast $entry.name $entry.spec.pc_file $cache.pkgconfig)
            if not $r.found {
                $cold_prefixes = ($cold_prefixes | append $entry.spec.store_name_prefixes)
            }
        }
        $prefetched_candidates = (query-store-candidates $fallback.store_roots $cold_prefixes)
        $queried_store = true
        $nickel_res = (pick-tool-from-candidates $prefetched_candidates "nickel" $fallback.required_tools.nickel.store_name_prefixes $fallback.required_tools.nickel.exclude_patterns)
    }

    # Step 2: Export mantle.devshell.ncl via nickel (zero nix!) or native fallback.
    mut config_source = "native_fallback"
    mut spec = $fallback
    if $nickel_res.found and ($devshell_ncl | path exists) {
        let nickel_bin = $nickel_res.path
        let exported = (^$nickel_bin export --format json $devshell_ncl | complete)
        if $exported.exit_code == 0 {
            $spec = ($exported.stdout | from json)
            $config_source = "nickel_export"
        }
    }

    # Step 3: Fast-resolve all required tools, optional tools, and pkgconfig deps.
    mut req_resolved = {}
    mut opt_resolved = {}
    mut pc_resolved = {}
    mut missing_prefixes = []

    for entry in ($spec.required_tools | transpose name spec) {
        let r = if $entry.name == "nickel" and $nickel_res.found {
            $nickel_res
        } else {
            resolve-tool-fast $entry.name $entry.spec.bin $prof_dirs $cache.tools
        }
        if not $r.found {
            $missing_prefixes = ($missing_prefixes | append $entry.spec.store_name_prefixes)
        }
        $req_resolved = ($req_resolved | upsert $entry.name $r)
    }

    for entry in ($spec.optional_tools | transpose name spec) {
        let r = (resolve-tool-fast $entry.name $entry.spec.bin $prof_dirs $cache.tools)
        if not $r.found {
            $missing_prefixes = ($missing_prefixes | append $entry.spec.store_name_prefixes)
        }
        $opt_resolved = ($opt_resolved | upsert $entry.name $r)
    }

    for entry in ($spec.pkgconfig_deps | transpose name spec) {
        let r = (resolve-pkgconfig-fast $entry.name $entry.spec.pc_file $cache.pkgconfig)
        if not $r.found {
            $missing_prefixes = ($missing_prefixes | append $entry.spec.store_name_prefixes)
        }
        $pc_resolved = ($pc_resolved | upsert $entry.name $r)
    }

    # Step 4: If anything remained unresolved, resolve from store candidates (single pass).
    if not ($missing_prefixes | is-empty) {
        let candidates = if $queried_store {
            $prefetched_candidates
        } else {
            $queried_store = true
            query-store-candidates $spec.store_roots $missing_prefixes
        }

        for entry in ($spec.required_tools | transpose name spec) {
            let cur = ($req_resolved | get $entry.name)
            if not $cur.found {
                let picked = (pick-tool-from-candidates $candidates $entry.spec.bin $entry.spec.store_name_prefixes $entry.spec.exclude_patterns)
                $req_resolved = ($req_resolved | upsert $entry.name $picked)
            }
        }

        for entry in ($spec.optional_tools | transpose name spec) {
            let cur = ($opt_resolved | get $entry.name)
            if not $cur.found {
                let picked = (pick-tool-from-candidates $candidates $entry.spec.bin $entry.spec.store_name_prefixes $entry.spec.exclude_patterns)
                $opt_resolved = ($opt_resolved | upsert $entry.name $picked)
            }
        }

        for entry in ($spec.pkgconfig_deps | transpose name spec) {
            let cur = ($pc_resolved | get $entry.name)
            if not $cur.found {
                let req_suffix = ($entry.spec.required_suffix? | default "")
                let picked = (pick-pkgconfig-from-candidates $candidates $entry.spec.subdir $entry.spec.pc_file $entry.spec.store_name_prefixes $req_suffix $entry.spec.exclude_patterns)
                $pc_resolved = ($pc_resolved | upsert $entry.name $picked)
            }
        }
    }

    # Step 5: Persist self-validating cache if store was queried (and caching enabled).
    mut cache_tools = $cache.tools
    mut cache_pc = $cache.pkgconfig
    for entry in ($req_resolved | transpose name info) {
        if $entry.info.found {
            $cache_tools = ($cache_tools | upsert $entry.name $entry.info.path)
        }
    }
    for entry in ($opt_resolved | transpose name info) {
        if $entry.info.found {
            $cache_tools = ($cache_tools | upsert $entry.name $entry.info.path)
        }
    }
    for entry in ($pc_resolved | transpose name info) {
        if $entry.info.found {
            $cache_pc = ($cache_pc | upsert $entry.name $entry.info.path)
        }
    }
    if $use_cache and $queried_store {
        save-cache $cache_tools $cache_pc
    }

    # Step 6: Assemble deterministic zero-Nix environment.
    mut prepend_bin_dirs = []
    for tool_name in ["clang", "mold", "pkg-config", "ar", "rustc", "cargo", "nu", "nickel", "b3sum", "jq"] {
        let info = ($req_resolved | get -o $tool_name | default { found: false, path: "" })
        if $info.found {
            let d = ($info.path | path dirname)
            if not ($d in $prepend_bin_dirs) {
                $prepend_bin_dirs = ($prepend_bin_dirs | append $d)
            }
        }
    }
    for entry in ($req_resolved | transpose name info) {
        if $entry.info.found {
            let d = ($entry.info.path | path dirname)
            if not ($d in $prepend_bin_dirs) {
                $prepend_bin_dirs = ($prepend_bin_dirs | append $d)
            }
        }
    }
    for entry in ($opt_resolved | transpose name info) {
        if $entry.info.found {
            let d = ($entry.info.path | path dirname)
            if not ($d in $prepend_bin_dirs) {
                $prepend_bin_dirs = ($prepend_bin_dirs | append $d)
            }
        }
    }

    let current_path_list = ($env.PATH? | default [])
    let merged_path = ($prepend_bin_dirs | append $current_path_list | uniq)

    mut pc_dirs = []
    if $spec.env_policy.OPENSSL_PKG_CONFIG_AUTO {
        for entry in ($pc_resolved | transpose name info) {
            if $entry.info.found and (not ($entry.info.path in $pc_dirs)) {
                $pc_dirs = ($pc_dirs | append $entry.info.path)
            }
        }
    }
    let existing_pc = ($env.PKG_CONFIG_PATH? | default "")
    if not ($existing_pc | is-empty) {
        for d in ($existing_pc | split row ":") {
            if (not ($d | is-empty)) and (not ($d in $pc_dirs)) {
                $pc_dirs = ($pc_dirs | append $d)
            }
        }
    }
    let merged_pc_path = ($pc_dirs | str join ":")

    let accel_requested = ($enable_accel or (($env.MANTLE_CARGO_ACCEL? | default "0") == "1"))
    let rustc_wrapper = if $accel_requested {
        $spec.env_policy.RUSTC_WRAPPER_OPT_IN
    } else {
        $spec.env_policy.RUSTC_WRAPPER
    }

    mut resolved_env = {
        PATH: $merged_path,
        CARGO_INCREMENTAL: $spec.env_policy.CARGO_INCREMENTAL,
        TMPDIR: $spec.env_policy.TMPDIR,
        RUSTC_WRAPPER: $rustc_wrapper,
        MANTLE_DEVSHELL_SCHEMA: $spec.schema,
        MANTLE_DEVSHELL_ZERO_NIX: "1",
    }
    if not ($merged_pc_path | is-empty) {
        $resolved_env = ($resolved_env | upsert PKG_CONFIG_PATH $merged_pc_path)
    }
    if ($req_resolved.clang?.found? | default false) {
        $resolved_env = ($resolved_env | upsert CC $req_resolved.clang.path)
    }
    if ($req_resolved.ar?.found? | default false) {
        $resolved_env = ($resolved_env | upsert AR $req_resolved.ar.path)
    }
    if ($req_resolved."pkg-config"?.found? | default false) {
        $resolved_env = ($resolved_env | upsert PKG_CONFIG $req_resolved."pkg-config".path)
    }

    let missing_required = (
        $req_resolved
        | transpose name info
        | where {|e| not $e.info.found }
        | get name
    )
    let missing_pkgconfig = (
        $pc_resolved
        | transpose name info
        | where {|e| not $e.info.found }
        | get name
    )
    let all_ok = (($missing_required | is-empty) and ($missing_pkgconfig | is-empty))
    let t1 = (date now)
    let elapsed_ms = ((($t1 - $t0) / 1ms) | math round --precision 3)

    {
        schema: $spec.schema,
        ok: $all_ok,
        nix_invocations: $NIX_INVOCATIONS,
        elapsed_ms: $elapsed_ms,
        config_source: $config_source,
        devshell_ncl: $devshell_ncl,
        cache_hit: (not $queried_store),
        required_tools: $req_resolved,
        optional_tools: $opt_resolved,
        pkgconfig_deps: $pc_resolved,
        missing_required: $missing_required,
        missing_pkgconfig: $missing_pkgconfig,
        env_policy: $spec.env_policy,
        resolved_env: $resolved_env,
    }
}

def print-usage []: nothing -> nothing {
    print "Usage:"
    print "  nu scripts/mantle_shell.nu --check [--json] [--no-cache] [--repo-root <dir>]"
    print "  nu scripts/mantle_shell.nu --exec <cmd...>"
    print "  nu scripts/mantle_shell.nu --print-env [--json] [--accel]"
}

def --wrapped main [...raw_args: string] {
    mut mode = "check"
    mut as_json = false
    mut use_cache = true
    mut enable_accel = false
    mut explicit_root = ""
    mut exec_cmd = []

    mut i = 0
    let n = ($raw_args | length)
    while $i < $n {
        let arg = ($raw_args | get $i)
        if $arg == "--check" {
            $mode = "check"
            $i = ($i + 1)
        } else if $arg == "--json" {
            $as_json = true
            $i = ($i + 1)
        } else if $arg == "--no-cache" {
            $use_cache = false
            $i = ($i + 1)
        } else if $arg == "--accel" {
            $enable_accel = true
            $i = ($i + 1)
        } else if $arg == "--print-env" {
            $mode = "print-env"
            $i = ($i + 1)
        } else if $arg == "--repo-root" {
            if ($i + 1) >= $n {
                error make { msg: "--repo-root requires a directory argument" }
            }
            $explicit_root = ($raw_args | get ($i + 1))
            $i = ($i + 2)
        } else if $arg == "--exec" {
            $mode = "exec"
            if ($i + 1) >= $n {
                error make { msg: "--exec requires a command to execute" }
            }
            $exec_cmd = ($raw_args | skip ($i + 1))
            break
        } else if $arg == "--help" or $arg == "-h" {
            print-usage
            return
        } else {
            error make { msg: $"unknown option '($arg)'; use --check, --exec <cmd...>, or --print-env" }
        }
    }

    let repo_root = (resolve-repo-root $explicit_root)
    let res = (resolve-devshell $repo_root $use_cache $enable_accel)

    if $mode == "check" {
        let report = {
            schema: $res.schema,
            ok: $res.ok,
            nix_invocations: $res.nix_invocations,
            elapsed_ms: $res.elapsed_ms,
            config_source: $res.config_source,
            cache_hit: $res.cache_hit,
            required_tools: $res.required_tools,
            optional_tools: $res.optional_tools,
            pkgconfig_deps: $res.pkgconfig_deps,
            missing_required: $res.missing_required,
            missing_pkgconfig: $res.missing_pkgconfig,
            env_policy: $res.env_policy,
        }
        if $as_json {
            print ($report | to json --indent 2)
        } else {
            print $"[mantle-shell] ok=($res.ok) elapsed=($res.elapsed_ms)ms nix_invocations=($res.nix_invocations) config=($res.config_source) cache_hit=($res.cache_hit)"
            for entry in ($res.required_tools | transpose name info) {
                let tag = if $entry.info.found { "PASS" } else { "FAIL" }
                print $"  [($tag)] required ($entry.name): ($entry.info.path) \(($entry.info.source)\)"
            }
            for entry in ($res.pkgconfig_deps | transpose name info) {
                let tag = if $entry.info.found { "PASS" } else { "FAIL" }
                print $"  [($tag)] pkgconfig ($entry.name): ($entry.info.path) \(($entry.info.source)\)"
            }
            for entry in ($res.optional_tools | transpose name info) {
                let tag = if $entry.info.found { "OK" } else { "OPTIONAL_MISSING" }
                print $"  [($tag)] optional ($entry.name): ($entry.info.path) \(($entry.info.source)\)"
            }
        }
        if not $res.ok {
            exit 1
        }
        return
    }

    if $mode == "print-env" {
        let printable_env = ($res.resolved_env | upsert PATH ($res.resolved_env.PATH | str join ":"))
        if $as_json {
            print ($printable_env | to json --indent 2)
        } else {
            for entry in ($printable_env | transpose k v) {
                print $"($entry.k)=($entry.v)"
            }
        }
        if not $res.ok {
            exit 1
        }
        return
    }

    if $mode == "exec" {
        if not $res.ok {
            error make {
                msg: $"[mantle-shell] cannot --exec: missing required tools=($res.missing_required | to json -r) missing pkgconfig=($res.missing_pkgconfig | to json -r)"
            }
        }
        let prog = ($exec_cmd | first)
        let prog_args = ($exec_cmd | skip 1)
        with-env $res.resolved_env {
            ^$prog ...$prog_args
        }
        let code = ($env.LAST_EXIT_CODE? | default 0)
        if $code != 0 {
            exit $code
        }
    }
}
