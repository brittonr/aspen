# Preflight & Cross-Repo Contract Binding for molten-chaoscontrol-gate.
# Pure Nushell (zero Python, zero POSIX).

def find_nickel [] {
    let direct = (which nickel | get -o 0.path | default "")
    if not ($direct | is-empty) {
        return $direct
    }
    let store_bins = (glob "/nix/store/*nickel*/bin/nickel" | sort | reverse)
    if not ($store_bins | is-empty) {
        return ($store_bins | first)
    }
    ""
}

def resolve_chaoscontrol_repo [repo_root: string] {
    let env_repo = ($env.CHAOSCONTROL_REPO? | default "" | str trim)
    if not ($env_repo | is-empty) {
        return $env_repo
    }
    let env_root = ($env.CHAOSCONTROL_REPO_ROOT? | default "" | str trim)
    if not ($env_root | is-empty) {
        return $env_root
    }
    let candidates = [
        ($repo_root | path join ".." "chaoscontrol")
        ($repo_root | path join ".." ".." "OnixResearch" "chaoscontrol")
    ]
    let existing = ($candidates | where {|p| ($p | path exists) } | get -o 0 | default "")
    if not ($existing | is-empty) {
        return ($existing | path expand)
    }
    ($candidates | first)
}

def main [] {
    let repo_root = ($env.MOLTEN_REPO_ROOT? | default (pwd) | str trim)
    cd $repo_root

    let commit_res = (^git rev-parse HEAD | complete)
    let commit = if $commit_res.exit_code == 0 { $commit_res.stdout | str trim } else { "unknown" }

    let effective_chaos = (resolve_chaoscontrol_repo $repo_root)

    let profile_path = ($effective_chaos | path join "contracts" "onixos-fleet-cohort" "profile.ncl")
    let fixture_path = ($effective_chaos | path join "contracts" "onixos-fleet-cohort" "fixtures" "valid" "aspen-fleet-3node.ncl")
    let nickel_bin = (find_nickel)

    let profile_status = if ($profile_path | path exists) and (not ($nickel_bin | is-empty)) {
        let tc = (^$nickel_bin typecheck $profile_path | complete)
        if $tc.exit_code == 0 { "verified" } else { "invalid_contract" }
    } else if ($profile_path | path exists) {
        "present_unverified"
    } else {
        "pending_migration"
    }

    let transport_rs = ($repo_root | path join "crates" "molten-raft-runtime" "src" "transport.rs")
    let transport_present = ($transport_rs | path exists)

    let out = {
        schema: "molten.chaoscontrol-gate.preflight.v1"
        candidate_commit: $commit
        repo_root: $repo_root
        chaoscontrol_root: $effective_chaos
        cohort_profile_path: $profile_path
        cohort_fixture_path: $fixture_path
        cohort_profile_status: $profile_status
        molten_raft_transport_present: $transport_present
        enforced_invariants: [
            "kiln-raft-fencing"
            "aspen-molten-raft-consensus-snapshot"
            "grub-trial-rollback"
            "zero-downtime-drain"
            "mantle-cas-blake3-corruption-rejection"
            "iroh-only-liveness"
        ]
    }
    print ($out | to json -r)
    if ($profile_status == "invalid_contract") or (not $transport_present) {
        exit 1
    }
}
