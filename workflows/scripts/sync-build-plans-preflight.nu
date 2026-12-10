# Node 1 of workflows/sync-build-plans.ncl:
# Preflight, 20-plan inventory verification, and Cargo.lock / flake.lock / crate-hashes.json binding.
# Receives bound crate-hashes.json bytes on stdin from Node 0 (Lattice capability-bound file read).
# Zero Python, zero POSIX.
# r[impl molten.project.modular_nix_flake_and_fast_ci]

use sync-build-plans-catalog.nu [build_plan_catalog resolve_candidate_commit sha256_file]

def parse_git_source [source_str: string] {
    let without_prefix = ($source_str | str replace --regex '^git\+' '')
    let base = ($without_prefix | split row "#" | first)
    let parts = ($base | split row "?rev=")
    if ($parts | length) != 2 {
        return null
    }
    {
        url: ($parts | get 0)
        rev: ($parts | get 1)
    }
}

def locked_flake_nar_hash [flake_lock: record, rev: string] {
    let matches = (
        $flake_lock.nodes
        | values
        | where {|n|
            let locked = ($n.locked? | default null)
            if $locked == null {
                false
            } else {
                (($locked.rev? | default "") == $rev) and (not ($locked.submodules? | default false))
            }
        }
        | each {|n| $n.locked.narHash? | default "" }
        | where {|h| not ($h | is-empty) }
        | uniq
    )
    if ($matches | length) == 1 {
        $matches | first
    } else {
        ""
    }
}

def main [] {
    let bound_crate_hashes_raw = ($in | default "" | str trim)
    let repo_root = ($env.MOLTEN_REPO_ROOT? | default (pwd) | str trim)
    cd $repo_root

    # Zero Python/POSIX ratchet under workflows/.
    let forbidden = (glob "workflows/**/*.{py,sh}")
    if not ($forbidden | is-empty) {
        print --stderr $"fail-closed: forbidden Python/POSIX files under workflows/: ($forbidden | to json -r)"
        exit 1
    }

    let mode = ($env.MOLTEN_SYNC_PLANS_MODE? | default "check" | str trim)
    if not ($mode in ["check" "sync"]) {
        print --stderr $"fail-closed: unsupported MOLTEN_SYNC_PLANS_MODE='($mode)' \(expected 'check' or 'sync'\)"
        exit 1
    }

    let catalog = (build_plan_catalog)
    if ($catalog | length) != 20 {
        print --stderr $"fail-closed: expected exactly 20 cataloged build plans, found ($catalog | length)"
        exit 1
    }

    # Verify the live nix/no-std-kernels directory matches the exact 17 cataloged kernel plans.
    let catalog_kernel_paths = (
        $catalog
        | where {|p| $p.kind == "no-std-kernel" }
        | get plan_path
        | sort
    )
    let live_kernel_paths = (
        glob "nix/no-std-kernels/*.build-plan.json"
        | each {|p| $p | path relative-to $repo_root }
        | sort
    )
    if $live_kernel_paths != $catalog_kernel_paths {
        print --stderr $"fail-closed: nix/no-std-kernels/*.build-plan.json drift: expected=($catalog_kernel_paths | to json -r) actual=($live_kernel_paths | to json -r)"
        exit 1
    }

    # Parse bound crate-hashes.json delivered by Node 0 (capability-bound workspace file read).
    if ($bound_crate_hashes_raw | is-empty) {
        print --stderr "fail-closed: Node 0 delivered empty crate-hashes.json content on stdin"
        exit 1
    }
    let crate_hashes = (try { $bound_crate_hashes_raw | from json } catch {|e|
        print --stderr $"fail-closed: invalid crate-hashes.json JSON on stdin: ($e.msg)"
        exit 1
    })

    # Verify every key in crate-hashes.json is revision-qualified (?rev=).
    let unversioned_keys = (
        $crate_hashes
        | columns
        | where {|k| not ($k | str contains "?rev=") }
    )
    if not ($unversioned_keys | is-empty) {
        print --stderr $"fail-closed: crate-hashes.json contains keys without ?rev=: ($unversioned_keys | to json -r)"
        exit 1
    }

    if not ("Cargo.lock" | path exists) {
        print --stderr "fail-closed: missing Cargo.lock"
        exit 1
    }
    if not ("flake.lock" | path exists) {
        print --stderr "fail-closed: missing flake.lock"
        exit 1
    }

    let cargo_lock_sha256 = (sha256_file "Cargo.lock")
    let lock_doc = (open --raw "Cargo.lock" | from toml)
    let packages = ($lock_doc.package? | default [])
    let flake_lock = (open --raw "flake.lock" | from json)

    # Build registry checksum lookup map: "name@version" -> checksum.
    let registry_checksums = (
        $packages
        | where {|p|
            ((($p.source? | default "") | str starts-with "registry+")
            and (not (($p.checksum? | default "") | is-empty)))
        }
        | reduce -f {} {|p, acc|
            $acc | upsert $"($p.name)@($p.version)" $p.checksum
        }
    )

    # Extract distinct git (url, rev) sources from Cargo.lock.
    let git_sources = (
        $packages
        | where {|p| ($p.source? | default "") | str starts-with "git+" }
        | each {|p| parse_git_source $p.source }
        | where {|s| $s != null }
        | uniq-by url rev
        | sort-by url rev
    )

    let crate_hash_entries = ($crate_hashes | transpose key value)
    mut hash_errors = []

    for src in $git_sources {
        let prefix = $"($src.url)?rev=($src.rev)#"
        let matching = (
            $crate_hash_entries
            | where {|e| ($e.key | str starts-with $prefix) and ($e.value | str starts-with "sha256-") }
        )
        if ($matching | length) != 1 {
            $hash_errors = ($hash_errors | append $"crate-hashes.json lacks exactly one revision-qualified SRI hash for ($src.url) at ($src.rev)")
            continue
        }
        let bound_hash = ($matching | first | get value)
        let locked_hash = (locked_flake_nar_hash $flake_lock $src.rev)
        if (not ($locked_hash | is-empty)) and ($bound_hash != $locked_hash) {
            $hash_errors = ($hash_errors | append $"crate-hashes.json hash ($bound_hash) for ($src.url) at ($src.rev) differs from flake.lock narHash ($locked_hash)")
        }
    }

    # Build url?rev=rev -> sha256 lookup map for per-plan verification nodes.
    let bound_git_hashes = (
        $crate_hash_entries
        | reduce -f {} {|e, acc|
            let key = ($e.key | split row "#" | first)
            $acc | upsert $key $e.value
        }
    )

    let commit = (resolve_candidate_commit)
    let run_id = $"sync-build-plans-(date now | format date '%Y%m%dT%H%M%S%f')-($nu.pid)"
    let base_dir = ($env.MOLTEN_SYNC_PLANS_RUN_BASE? | default ($repo_root | path join "target" "sync-build-plans") | str trim)
    let run_dir = ($env.MOLTEN_SYNC_PLANS_RUN_DIR? | default ($base_dir | path join $run_id) | str trim)
    mkdir ($run_dir | path join "plans")
    mkdir ($run_dir | path join "stage")

    let started_ms = ((date now | into int) // 1000000)
    let meta = {
        schema: "molten.sync-build-plans.run-meta.v1"
        run_id: $run_id
        candidate_commit: $commit
        repo_root: $repo_root
        run_dir: $run_dir
        mode: $mode
        started_epoch_ms: $started_ms
        plan_count: ($catalog | length)
        cargo_lock_sha256: $cargo_lock_sha256
        crate_hashes_sha256: ($bound_crate_hashes_raw | hash sha256)
        git_source_count: ($git_sources | length)
        bound_git_hashes: $bound_git_hashes
        registry_checksums: $registry_checksums
        preflight_hash_errors: $hash_errors
        catalog: $catalog
    }
    $meta | to json | save --force ($run_dir | path join "run-meta.json")

    if not ($hash_errors | is-empty) {
        {
            schema: "molten.sync-build-plans.preflight-failure.v1"
            run_id: $run_id
            candidate_commit: $commit
            verdict: "FAIL"
            errors: $hash_errors
        } | to json | save --force ($run_dir | path join "preflight-failure.json")
        print --stderr $"fail-closed: preflight crate-hashes.json drift: ($hash_errors | to json -r)"
        exit 1
    }

    print $"MOLTEN_SYNC_PLANS_RUN_DIR=($run_dir)"
    print $"MOLTEN_SYNC_PLANS_RUN_ID=($run_id)"
    print $"MOLTEN_SYNC_PLANS_MODE=($mode)"
    print $"MOLTEN_SYNC_PLANS_PLANS=($catalog | length)"
    print "MOLTEN_SYNC_PLANS_PREFLIGHT=PASS"
}
