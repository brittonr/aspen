#!/usr/bin/env nu

# Symlink-safe `cargo octet check` pre-commit/pre-push wrapper for Aspen.
#
# Resolves the effective Cargo target directory cleanly even when `./target` is
# a symlink whose destination directory does not yet exist (avoiding
# `mkdir target: File exists`), and isolates both `TMPDIR` and
# `--artifact-dir` inside the resolved target directory.

def resolve-symlink-target [link_path: string]: nothing -> string {
    let parent = ($link_path | path dirname)
    let matches = (ls -la $parent | where name == $link_path)
    if ($matches | is-empty) {
        return ""
    }
    let raw_target = ($matches | get target.0 | default "")
    if ($raw_target | is-empty) {
        return ""
    }
    if ($raw_target | str starts-with "/") {
        $raw_target
    } else {
        ($parent | path join $raw_target | path expand --no-symlink)
    }
}

def resolve-symlink-chain [start_path: string]: nothing -> string {
    mut current = $start_path
    for _ in 0..8 {
        let kind = (try { $current | path type } catch { "" })
        if $kind != "symlink" {
            return $current
        }
        let next = (resolve-symlink-target $current)
        if ($next | is-empty) {
            return ""
        }
        $current = $next
    }
    ""
}

def ensure-target-dir [candidate: string, label: string]: nothing -> string {
    let kind = (try { $candidate | path type } catch { "" })
    let resolved = if $kind == "symlink" {
        let dest = (resolve-symlink-chain $candidate)
        if ($dest | is-empty) {
            print -e $"error: unable to resolve symlink target for ($label): ($candidate)"
            exit 1
        }
        $dest
    } else {
        $candidate
    }

    let final_kind = (try { $resolved | path type } catch { "" })
    if $final_kind == "file" {
        print -e $"error: ($label) points to a regular file, not a directory: ($resolved)"
        exit 1
    }

    mkdir $resolved
    $resolved
}

def resolve-target-dir []: nothing -> string {
    let env_target = ($env.CARGO_TARGET_DIR? | default "" | str trim)
    if not ($env_target | is-empty) {
        let expanded = if ($env_target | str starts-with "/") {
            ($env_target | path expand --no-symlink)
        } else {
            ($env.PWD | path join $env_target | path expand --no-symlink)
        }
        return (ensure-target-dir $expanded "CARGO_TARGET_DIR")
    }

    let default_target = ($env.PWD | path join "target")
    ensure-target-dir $default_target "target"
}

def --wrapped main [...rest: string] {
    let target_dir = (resolve-target-dir)
    let tmp_dir = ($target_dir | path join "tmp")
    let artifact_dir = ($target_dir | path join "octet-precommit")

    mkdir $tmp_dir $artifact_dir

    with-env {
        TMPDIR: $tmp_dir
        CARGO_TARGET_DIR: $target_dir
    } {
        if ($rest | is-empty) {
            ^cargo octet check --artifact-dir $artifact_dir
        } else {
            ^cargo octet check --artifact-dir $artifact_dir ...$rest
        }
    }
    exit $env.LAST_EXIT_CODE
}
