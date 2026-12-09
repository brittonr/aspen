# Fail-Closed Verdict Gate for molten-chaoscontrol-gate.
# Pure Nushell (zero Python, zero POSIX).

def decode_arm [val: any] {
    let kind = ($val | describe)
    if ($kind | str starts-with "record") {
        $val
    } else if $kind == "string" {
        let trimmed = ($val | str trim)
        if ($trimmed | is-empty) {
            {}
        } else {
            try { $trimmed | from json } catch { {} }
        }
    } else {
        {}
    }
}

def main [] {
    let raw_in = ($in | default "" | str trim)
    let parsed = if ($raw_in | is-empty) {
        {}
    } else {
        try { $raw_in | from json } catch { {} }
    }

    let raft_arm = (decode_arm ($parsed.arm_raft? | default {}))
    let cohort_arm = (decode_arm ($parsed.arm_cohort? | default {}))

    let raft_verdict = ($raft_arm.verdict? | default "UNKNOWN")
    let cohort_status = ($cohort_arm.status? | default "UNKNOWN")

    let verdict = if ($raft_verdict == "PASS") and ($cohort_status == "executed_pass") {
        "PASS"
    } else if ($raft_verdict == "PASS") and (($cohort_status == "contract_validated_dry_run") or ($cohort_status == "artifact_build_required") or ($cohort_status == "pending_migration")) {
        "ARTIFACT_BUILD_REQUIRED"
    } else {
        "FAIL"
    }

    print $"MOLTEN_CHAOSCONTROL_GATE_VERDICT=($verdict)"
    print $"raft_arm=($raft_verdict) cohort_arm=($cohort_status)"
    if $verdict == "FAIL" {
        exit 1
    } else if $verdict == "ARTIFACT_BUILD_REQUIRED" {
        exit 2
    }
}
