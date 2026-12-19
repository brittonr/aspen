#!/usr/bin/env nu

# Mantle-first strict Cairn validation hook for Aspen.
#
# Runs `cairn validate --root . --policy <policy> --strict ...` directly (<100ms,
# zero Nix eval/sandbox) whenever a compatible `cairn` binary is installed locally
# (explicit `MANTLE_CAIRN_BIN`, Mantle profile, PATH, or `/run/current-system/sw/bin/cairn`).
#
# Compatibility is verified fail-closed by probing `cairn policy --policy <policy>`
# against Aspen's pinned generated policy export (`cairn-policy/generated/cairn-policy.json`).
# Any validation failure exits immediately with `cairn`'s non-zero status (never weakened,
# never skipped). Falls back to `nix run .#cairn-validate-strict` ONLY when no compatible
# local `cairn` binary is present.

def resolve-policy-path [repo_root: string]: nothing -> string {
    let explicit = ($env.MANTLE_CAIRN_POLICY? | default "" | str trim)
    if not ($explicit | is-empty) {
        if not (is-usable-file $explicit) {
            print -e $"error: MANTLE_CAIRN_POLICY does not point to a readable file: ($explicit)"
            exit 1
        }
        return $explicit
    }

    let cwd_policy = ($env.PWD | path join "cairn-policy" "generated" "cairn-policy.json")
    if (is-usable-file $cwd_policy) {
        return $cwd_policy
    }

    let root_policy = ($repo_root | path join "cairn-policy" "generated" "cairn-policy.json")
    if (is-usable-file $root_policy) {
        return $root_policy
    }

    ""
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

def collect-candidate-bins []: nothing -> list<string> {
    mut raw: list<string> = []

    let mantle_profile = ($env.MANTLE_PROFILE? | default "" | str trim)
    if not ($mantle_profile | is-empty) {
        $raw = ($raw | append ($mantle_profile | path join "bin" "cairn"))
    }

    let path_hits = (try { which -a cairn | get path } catch { [] })
    for hit in $path_hits {
        $raw = ($raw | append $hit)
    }

    $raw = ($raw | append "/run/current-system/sw/bin/cairn")

    let home = ($env.HOME? | default "" | str trim)
    if not ($home | is-empty) {
        $raw = ($raw | append ($home | path join ".local" "state" "mantle" "profiles" "default" "bin" "cairn"))
    }

    mut seen: list<string> = []
    mut deduped: list<string> = []
    for candidate in $raw {
        if not (is-usable-file $candidate) {
            continue
        }
        let canonical = (try { $candidate | path expand } catch { $candidate })
        if not ($canonical in $seen) {
            $seen = ($seen | append $canonical)
            $deduped = ($deduped | append $candidate)
        }
    }
    $deduped
}

def probe-policy-compatible [bin: string, policy_path: string]: nothing -> record<ok: bool, detail: string> {
    let probe = (try {
        ^$bin policy --policy $policy_path | complete
    } catch {|err|
        { exit_code: 1, stdout: "", stderr: ($err.msg? | default "failed to execute cairn") }
    })

    if $probe.exit_code == 0 {
        { ok: true, detail: "" }
    } else {
        let detail = ($probe.stderr | str trim)
        {
            ok: false
            detail: (if ($detail | is-empty) { $"exit code ($probe.exit_code)" } else { $detail })
        }
    }
}

def run-cairn-validate-strict [bin: string, policy_path: string, extra_args: list<string>]: nothing -> nothing {
    if ($extra_args | is-empty) {
        ^$bin validate --root . --policy $policy_path --strict
    } else {
        ^$bin validate --root . --policy $policy_path --strict ...$extra_args
    }
    exit $env.LAST_EXIT_CODE
}

def run-nix-fallback [extra_args: list<string>]: nothing -> nothing {
    let nix_hits = (try { which nix | get path } catch { [] })
    if ($nix_hits | is-empty) {
        print -e "error: no compatible local `cairn` binary found and `nix` is unavailable for `.#cairn-validate-strict` fallback"
        exit 1
    }

    if ($extra_args | is-empty) {
        ^nix run .#cairn-validate-strict
    } else {
        ^nix run .#cairn-validate-strict -- ...$extra_args
    }
    exit $env.LAST_EXIT_CODE
}

def --wrapped main [...rest: string] {
    let repo_root = ($env.FILE_PWD | path dirname)
    let policy_path = (resolve-policy-path $repo_root)

    let explicit_bin = ($env.MANTLE_CAIRN_BIN? | default "" | str trim)
    if not ($explicit_bin | is-empty) {
        if not (is-usable-file $explicit_bin) {
            print -e $"error: MANTLE_CAIRN_BIN does not point to an executable file: ($explicit_bin)"
            exit 1
        }
        if ($policy_path | is-empty) {
            print -e "error: pinned Cairn policy export not found at cairn-policy/generated/cairn-policy.json"
            exit 1
        }
        let probe = (probe-policy-compatible $explicit_bin $policy_path)
        if not $probe.ok {
            print -e $"error: MANTLE_CAIRN_BIN (($explicit_bin)) rejected pinned policy ($policy_path): ($probe.detail)"
            exit 1
        }
        run-cairn-validate-strict $explicit_bin $policy_path $rest
    }

    if not ($policy_path | is-empty) {
        let candidates = (collect-candidate-bins)
        for bin in $candidates {
            let probe = (probe-policy-compatible $bin $policy_path)
            if $probe.ok {
                run-cairn-validate-strict $bin $policy_path $rest
            }
            print -e $"cairn-validate-strict: skipping incompatible local binary ($bin): ($probe.detail)"
        }
    }

    run-nix-fallback $rest
}
