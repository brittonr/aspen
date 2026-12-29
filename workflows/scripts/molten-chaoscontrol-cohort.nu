# Arm 1: ChaosControl deterministic 3-node OnixOS fleet cohort probe for Aspen/Molten.
# Connects molten-raft-runtime to contracts/onixos-fleet-cohort/profile.ncl and emits
# kiln.failure-trace.v1 on any invariant violation or missing hypervisor artifact.
# Pure Nushell (zero Python, zero POSIX).

def emit_failure_trace [out_path: string, reason: string, missing_artifacts: list<string>, build_cmd: string] {
    let trace = {
        schema: "kiln.failure-trace.v1"
        source: "molten-chaoscontrol-gate"
        repo: "brittonr/aspen"
        cohort_contract: "contracts/onixos-fleet-cohort/profile.ncl"
        status: "violation_or_artifact_missing"
        reason: $reason
        missing_artifacts: $missing_artifacts
        remediation_command: $build_cmd
        invariants_targeted: [
            "kiln-raft-fencing"
            "aspen-molten-raft-consensus-snapshot"
            "grub-trial-rollback"
            "zero-downtime-drain"
            "mantle-cas-blake3-corruption-rejection"
            "iroh-only-liveness"
        ]
        fault_profiles: [
            "relay-kill"
            "asymmetric-partition"
            "leader-kill"
            "snapshot-integrity"
        ]
    }
    $trace | to json --indent 2 | save --force $out_path
    $trace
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
    let effective_chaos = (resolve_chaoscontrol_repo $repo_root)

    let runner = ($effective_chaos | path join "workflows" "scripts" "run-onixos-cohort.nu")
    let profile = ($effective_chaos | path join "contracts" "onixos-fleet-cohort" "profile.ncl")
    let fixture = ($effective_chaos | path join "contracts" "onixos-fleet-cohort" "fixtures" "valid" "aspen-fleet-3node.ncl")
    let build_cmd = "nix build .#chaoscontrol-vmm .#net-vmlinux .#initrd-molten-cohort-node .#molten-cohort-disk-image"
    let trace_dir = ($env.MOLTEN_CHAOS_TRACE_DIR? | default "/tmp/molten-chaoscontrol-gate")
    mkdir $trace_dir
    let trace_path = ($trace_dir | path join "kiln-failure-trace.json")

    if not ($profile | path exists) {
        let _ = (emit_failure_trace $trace_path "ChaosControl cohort profile.ncl not found at CHAOSCONTROL_REPO" [$profile] $build_cmd)
        print ({
            schema: "molten.chaoscontrol-gate.arm-cohort.v1"
            status: "pending_migration"
            claim_status: "non_claim"
            cohort_profile: $profile
            failure_trace_path: $trace_path
            failure_trace_schema: "kiln.failure-trace.v1"
            remediation_command: $build_cmd
        } | to json -r)
        return
    }

    if not ($runner | path exists) {
        let _ = (emit_failure_trace $trace_path "ChaosControl run-onixos-cohort.nu not found at CHAOSCONTROL_REPO" [$runner] $build_cmd)
        print ({
            schema: "molten.chaoscontrol-gate.arm-cohort.v1"
            status: "pending_migration"
            claim_status: "non_claim"
            cohort_profile: $profile
            failure_trace_path: $trace_path
            failure_trace_schema: "kiln.failure-trace.v1"
            remediation_command: $build_cmd
        } | to json -r)
        return
    }

    let dry_mode = (($env.MOLTEN_CHAOS_DRY_RUN? | default "1") == "1")
    let res = if $dry_mode {
        ^nu $runner --dry-run --profile $fixture --output-dir $trace_dir | complete
    } else {
        ^nu $runner --profile $fixture --output-dir $trace_dir | complete
    }

    let handoff = try {
        $res.stdout | str trim | from json
    } catch {
        {}
    }
    let cohort_status = ($handoff.status? | default "invalid_handoff")

    if ($res.exit_code == 0) and ($cohort_status == "passed") {
        print ({
            schema: "molten.chaoscontrol-gate.arm-cohort.v1"
            status: "executed_pass"
            claim_status: "verified"
            cohort_profile: $profile
            cohort_fixture: $fixture
            report_path: ($handoff.report_path? | default "")
            report_blake3: ($handoff.report_blake3? | default "")
            enforced_faults: ["relay-kill", "asymmetric-partition", "leader-kill", "snapshot-integrity"]
            failure_trace_schema: "kiln.failure-trace.v1"
        } | to json -r)
    } else if ($res.exit_code == 0) and ($cohort_status == "dry_run_validated") {
        print ({
            schema: "molten.chaoscontrol-gate.arm-cohort.v1"
            status: "contract_validated_dry_run"
            claim_status: "contract_only"
            cohort_profile: $profile
            cohort_fixture: $fixture
            report_path: ($handoff.report_path? | default "")
            report_blake3: ($handoff.report_blake3? | default "")
            enforced_faults: ["relay-kill", "asymmetric-partition", "leader-kill", "snapshot-integrity"]
            failure_trace_schema: "kiln.failure-trace.v1"
        } | to json -r)
    } else if $cohort_status == "artifact_build_required" {
        let effective_trace = ($handoff.failure_trace_path? | default $trace_path)
        if not ($effective_trace | path exists) {
            let _ = (emit_failure_trace $trace_path "Hypervisor vmlinux/initrd/disk-image artifacts require build before live execution" ["chaoscontrol-vmm", "net-vmlinux", "initrd-molten-cohort-node", "molten-cohort-disk-image"] $build_cmd)
        }
        print ({
            schema: "molten.chaoscontrol-gate.arm-cohort.v1"
            status: "artifact_build_required"
            claim_status: "non_claim"
            cohort_profile: $profile
            report_path: ($handoff.report_path? | default "")
            failure_trace_path: $effective_trace
            failure_trace_schema: "kiln.failure-trace.v1"
            remediation_command: ($handoff.build_command? | default $build_cmd)
        } | to json -r)
    } else {
        let _ = (emit_failure_trace $trace_path $"ChaosControl cohort gate failed \(status=($cohort_status), rc=($res.exit_code)\): ($res.stderr)" [] $build_cmd)
        print ({
            schema: "molten.chaoscontrol-gate.arm-cohort.v1"
            status: "violation_detected"
            claim_status: "failed"
            cohort_profile: $profile
            cohort_status: $cohort_status
            failure_trace_path: $trace_path
            failure_trace_schema: "kiln.failure-trace.v1"
            stderr: $res.stderr
        } | to json -r)
        exit 1
    }
}
