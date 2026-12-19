#!/usr/bin/env nu

# Pin-exact strict Cairn validation hook for Aspen.
#
# Always executes the exact pinned `cairn-validator` binary and its packaged
# `share/cairn/cairn-policy.json` matching `checks.<sys>.cairn-validate-strict`
# and `apps.<sys>.cairn-validate-strict` (never an unpinned PATH binary, never a
# sibling checkout, never a policy override).
#
# Resolves the pinned store path once per `(system, sha256(flake.lock), sha256(flake.nix))`
# via `nix eval --raw .#checks.<sys>.cairn-validate-strict.policy`, verifies the realized
# package on disk, and caches `{ flake_key, system, bin_path, policy_path, policy_sha256 }`
# under `$XDG_CACHE_HOME/aspen/` (or `$HOME/.cache/aspen/`).
#
# Subsequent runs verify the flake key and cached policy SHA-256 and execute the exact
# pinned `cairn validate --root . --policy <pinned-policy> --strict ...` directly in
# ~43ms (zero Nix eval, zero sandbox). Falls back to `nix run .#cairn-validate-strict`
# only when the pinned store path is not yet realized locally. Any validation failure
# exits immediately with `cairn`'s non-zero status (fail-closed).

def detect-nix-system []: nothing -> string {
    let info = $nu.os-info
    let os = match $info.name {
        "linux" => "linux"
        "macos" => "darwin"
        $other => {
            print -e $"error: unsupported host OS for cairn-validate-strict: ($other)"
            exit 1
        }
    }
    let arch = match $info.arch {
        "x86_64" => "x86_64"
        "aarch64" => "aarch64"
        $other => {
            print -e $"error: unsupported host architecture for cairn-validate-strict: ($other)"
            exit 1
        }
    }
    $"($arch)-($os)"
}

def is-usable-file [path: string]: nothing -> bool {
    if ($path | is-empty) {
        return false
    }
    if not ($path | path exists) {
        return false
    }
    let resolved_type = (try { $path | path expand | path type } catch { "" })
    $resolved_type == "file"
}

def compute-flake-key [repo_root: string, system: string]: nothing -> string {
    let lock_path = ($repo_root | path join "flake.lock")
    let nix_path = ($repo_root | path join "flake.nix")
    if not (is-usable-file $lock_path) or not (is-usable-file $nix_path) {
        print -e $"error: missing flake.lock or flake.nix under ($repo_root)"
        exit 1
    }
    let lock_hash = (open --raw $lock_path | hash sha256)
    let nix_hash = (open --raw $nix_path | hash sha256)
    $"($system)\n($lock_hash)\n($nix_hash)" | hash sha256
}

def resolve-cache-file []: nothing -> string {
    let xdg = ($env.XDG_CACHE_HOME? | default "" | str trim)
    let base = if not ($xdg | is-empty) {
        $xdg
    } else {
        let home = ($env.HOME? | default "" | str trim)
        if ($home | is-empty) {
            return ""
        }
        ($home | path join ".cache")
    }
    ($base | path join "aspen" "cairn-validate-strict-pin.json")
}

def verify-explicit-bin-matches-pin [pinned_bin: string]: nothing -> nothing {
    let explicit_bin = ($env.MANTLE_CAIRN_BIN? | default "" | str trim)
    if ($explicit_bin | is-empty) {
        return
    }
    if not (is-usable-file $explicit_bin) {
        print -e $"error: MANTLE_CAIRN_BIN does not point to an executable file: ($explicit_bin)"
        exit 1
    }
    let explicit_real = (try { $explicit_bin | path expand } catch { $explicit_bin })
    let pinned_real = (try { $pinned_bin | path expand } catch { $pinned_bin })
    if $explicit_real != $pinned_real {
        print -e $"error: MANTLE_CAIRN_BIN (($explicit_real)) does not match pinned cairnValidator (($pinned_real))"
        exit 1
    }
}

def load-valid-cache [cache_file: string, flake_key: string, system: string]: nothing -> record<hit: bool, bin_path: string, policy_path: string> {
    if ($cache_file | is-empty) or not (is-usable-file $cache_file) {
        return { hit: false, bin_path: "", policy_path: "" }
    }
    let parsed = (try { open $cache_file } catch { null })
    if $parsed == null {
        return { hit: false, bin_path: "", policy_path: "" }
    }
    let cached_key = ($parsed.flake_key? | default "")
    let cached_sys = ($parsed.system? | default "")
    let bin_path = ($parsed.bin_path? | default "")
    let policy_path = ($parsed.policy_path? | default "")
    let policy_sha256 = ($parsed.policy_sha256? | default "")

    if $cached_key != $flake_key or $cached_sys != $system {
        return { hit: false, bin_path: "", policy_path: "" }
    }
    if not ($bin_path | str starts-with "/nix/store/") or not ($policy_path | str starts-with "/nix/store/") {
        return { hit: false, bin_path: "", policy_path: "" }
    }
    if not ($policy_path | str ends-with "/share/cairn/cairn-policy.json") {
        return { hit: false, bin_path: "", policy_path: "" }
    }
    if not (is-usable-file $bin_path) or not (is-usable-file $policy_path) {
        return { hit: false, bin_path: "", policy_path: "" }
    }
    let actual_sha = (try { open --raw $policy_path | hash sha256 } catch { "" })
    if $actual_sha != $policy_sha256 or ($policy_sha256 | is-empty) {
        return { hit: false, bin_path: "", policy_path: "" }
    }
    { hit: true, bin_path: $bin_path, policy_path: $policy_path }
}

def save-cache [cache_file: string, flake_key: string, system: string, bin_path: string, policy_path: string]: nothing -> nothing {
    if ($cache_file | is-empty) {
        return
    }
    let policy_sha256 = (try { open --raw $policy_path | hash sha256 } catch { "" })
    if ($policy_sha256 | is-empty) {
        return
    }
    let dir = ($cache_file | path dirname)
    try {
        mkdir $dir
        let tmp = $"($cache_file).tmp.($nu.pid)"
        {
            flake_key: $flake_key
            system: $system
            bin_path: $bin_path
            policy_path: $policy_path
            policy_sha256: $policy_sha256
        } | to json | save --force $tmp
        mv --force $tmp $cache_file
    } catch {
        # Best-effort cache write; validation already uses the verified pinned paths.
    }
}

def eval-pinned-paths [repo_root: string, system: string]: nothing -> record<ok: bool, bin_path: string, policy_path: string> {
    let nix_hits = (try { which nix | get path } catch { [] })
    if ($nix_hits | is-empty) {
        return { ok: false, bin_path: "", policy_path: "" }
    }
    let attr = $"($repo_root)#checks.($system).cairn-validate-strict.policy"
    let eval_res = (try {
        ^nix eval --raw $attr | complete
    } catch {
        { exit_code: 1, stdout: "", stderr: "" }
    })
    if $eval_res.exit_code != 0 {
        return { ok: false, bin_path: "", policy_path: "" }
    }
    let policy_path = ($eval_res.stdout | str trim)
    if not ($policy_path | str starts-with "/nix/store/") or not ($policy_path | str ends-with "/share/cairn/cairn-policy.json") {
        return { ok: false, bin_path: "", policy_path: "" }
    }
    let pkg_root = ($policy_path | path dirname | path dirname | path dirname)
    let bin_path = ($pkg_root | path join "bin" "cairn")
    { ok: true, bin_path: $bin_path, policy_path: $policy_path }
}

def run-cairn-validate-strict [bin: string, policy_path: string, extra_args: list<string>]: nothing -> nothing {
    if ($extra_args | is-empty) {
        ^$bin validate --root . --policy $policy_path --strict
    } else {
        ^$bin validate --root . --policy $policy_path --strict ...$extra_args
    }
    exit $env.LAST_EXIT_CODE
}

def run-nix-fallback [extra_args: list<string>]: nothing -> int {
    let nix_hits = (try { which nix | get path } catch { [] })
    if ($nix_hits | is-empty) {
        print -e "error: pinned `cairnValidator` is not cached locally and `nix` is unavailable for `.#cairn-validate-strict`"
        return 1
    }

    if ($extra_args | is-empty) {
        ^nix run .#cairn-validate-strict
    } else {
        ^nix run .#cairn-validate-strict -- ...$extra_args
    }
    $env.LAST_EXIT_CODE
}

def --wrapped main [...rest: string] {
    let repo_root = ($env.FILE_PWD | path dirname)
    let system = (detect-nix-system)
    let flake_key = (compute-flake-key $repo_root $system)
    let cache_file = (resolve-cache-file)

    # Fast path (<50ms, zero Nix eval): verified cache hit for exact (flake.lock, flake.nix, system).
    let cached = (load-valid-cache $cache_file $flake_key $system)
    if $cached.hit {
        verify-explicit-bin-matches-pin $cached.bin_path
        run-cairn-validate-strict $cached.bin_path $cached.policy_path $rest
    }

    # Resolve the exact pinned cairnValidator store path from the flake (zero build if already realized).
    let resolved = (eval-pinned-paths $repo_root $system)
    if $resolved.ok and (is-usable-file $resolved.bin_path) and (is-usable-file $resolved.policy_path) {
        verify-explicit-bin-matches-pin $resolved.bin_path
        save-cache $cache_file $flake_key $system $resolved.bin_path $resolved.policy_path
        run-cairn-validate-strict $resolved.bin_path $resolved.policy_path $rest
    }

    # Explicit MANTLE_CAIRN_BIN cannot match an unrealized or unresolvable pin; fail closed.
    let explicit_bin = ($env.MANTLE_CAIRN_BIN? | default "" | str trim)
    if not ($explicit_bin | is-empty) {
        print -e $"error: MANTLE_CAIRN_BIN (($explicit_bin)) cannot be verified against the pinned cairnValidator"
        exit 1
    }

    # Realize and execute via `nix run .#cairn-validate-strict` only when the pinned package is absent.
    let code = (run-nix-fallback $rest)
    if $code == 0 and $resolved.ok and (is-usable-file $resolved.bin_path) and (is-usable-file $resolved.policy_path) {
        save-cache $cache_file $flake_key $system $resolved.bin_path $resolved.policy_path
    }
    exit $code
}
