# Shared 20-plan catalog and pure helpers for workflows/sync-build-plans.ncl.
# Zero Python, zero POSIX.
# r[impl molten.project.modular_nix_flake_and_fast_ci]

export def build_plan_catalog [] {
    [
        {
            id: "workspace"
            plan_path: "build-plan.json"
            kind: "workspace"
            crate_name: "molten"
            expected_members: ["molten" "molten-core"]
            inputs_b3_path: ""
            no_std_guard: false
            unit2nix_args: ["--workspace"]
        }
        {
            id: "release-policy"
            plan_path: "release-policy-build-plan.json"
            kind: "release-policy"
            crate_name: "molten-release-policy"
            expected_members: ["molten-release-policy"]
            inputs_b3_path: ""
            no_std_guard: false
            unit2nix_args: ["-p" "molten-release-policy" "--bin" "molten-release-policy"]
        }
        {
            id: "molten-core-no-std"
            plan_path: "molten-core-no-std-build-plan.json"
            kind: "molten-core-no-std"
            crate_name: "molten-core"
            expected_members: ["molten-core"]
            inputs_b3_path: ""
            no_std_guard: true
            unit2nix_args: ["-p" "molten-core" "--no-default-features" "--features" "executable-extents"]
        }
        {
            id: "molten-capability-authority-core"
            plan_path: "nix/no-std-kernels/molten-capability-authority-core.build-plan.json"
            kind: "no-std-kernel"
            crate_name: "molten-capability-authority-core"
            expected_members: ["molten-capability-authority-core"]
            inputs_b3_path: "nix/no-std-kernels/molten-capability-authority-core.inputs.b3"
            no_std_guard: true
            unit2nix_args: ["-p" "molten-capability-authority-core"]
        }
        {
            id: "molten-catalog-upgrades-core"
            plan_path: "nix/no-std-kernels/molten-catalog-upgrades-core.build-plan.json"
            kind: "no-std-kernel"
            crate_name: "molten-catalog-upgrades-core"
            expected_members: ["molten-catalog-upgrades-core"]
            inputs_b3_path: "nix/no-std-kernels/molten-catalog-upgrades-core.inputs.b3"
            no_std_guard: true
            unit2nix_args: ["-p" "molten-catalog-upgrades-core"]
        }
        {
            id: "molten-composition-core"
            plan_path: "nix/no-std-kernels/molten-composition-core.build-plan.json"
            kind: "no-std-kernel"
            crate_name: "molten-composition-core"
            expected_members: ["molten-composition-core"]
            inputs_b3_path: "nix/no-std-kernels/molten-composition-core.inputs.b3"
            no_std_guard: true
            unit2nix_args: ["-p" "molten-composition-core"]
        }
        {
            id: "molten-coordination-core"
            plan_path: "nix/no-std-kernels/molten-coordination-core.build-plan.json"
            kind: "no-std-kernel"
            crate_name: "molten-coordination-core"
            expected_members: ["molten-coordination-core"]
            inputs_b3_path: "nix/no-std-kernels/molten-coordination-core.inputs.b3"
            no_std_guard: true
            unit2nix_args: ["-p" "molten-coordination-core"]
        }
        {
            id: "molten-dataspace-core"
            plan_path: "nix/no-std-kernels/molten-dataspace-core.build-plan.json"
            kind: "no-std-kernel"
            crate_name: "molten-dataspace-core"
            expected_members: ["molten-dataspace-core"]
            inputs_b3_path: "nix/no-std-kernels/molten-dataspace-core.inputs.b3"
            no_std_guard: true
            unit2nix_args: ["-p" "molten-dataspace-core"]
        }
        {
            id: "molten-evidence-proof-core"
            plan_path: "nix/no-std-kernels/molten-evidence-proof-core.build-plan.json"
            kind: "no-std-kernel"
            crate_name: "molten-evidence-proof-core"
            expected_members: ["molten-evidence-proof-core"]
            inputs_b3_path: "nix/no-std-kernels/molten-evidence-proof-core.inputs.b3"
            no_std_guard: true
            unit2nix_args: ["-p" "molten-evidence-proof-core"]
        }
        {
            id: "molten-fastpath-core"
            plan_path: "nix/no-std-kernels/molten-fastpath-core.build-plan.json"
            kind: "no-std-kernel"
            crate_name: "molten-fastpath-core"
            expected_members: ["molten-fastpath-core"]
            inputs_b3_path: "nix/no-std-kernels/molten-fastpath-core.inputs.b3"
            no_std_guard: true
            unit2nix_args: ["-p" "molten-fastpath-core"]
        }
        {
            id: "molten-job-dag-core"
            plan_path: "nix/no-std-kernels/molten-job-dag-core.build-plan.json"
            kind: "no-std-kernel"
            crate_name: "molten-job-dag-core"
            expected_members: ["molten-job-dag-core"]
            inputs_b3_path: "nix/no-std-kernels/molten-job-dag-core.inputs.b3"
            no_std_guard: true
            unit2nix_args: ["-p" "molten-job-dag-core"]
        }
        {
            id: "molten-preserves-core"
            plan_path: "nix/no-std-kernels/molten-preserves-core.build-plan.json"
            kind: "no-std-kernel"
            crate_name: "molten-preserves-core"
            expected_members: ["molten-preserves-core"]
            inputs_b3_path: "nix/no-std-kernels/molten-preserves-core.inputs.b3"
            no_std_guard: true
            unit2nix_args: ["-p" "molten-preserves-core"]
        }
        {
            id: "molten-protocol-session-core"
            plan_path: "nix/no-std-kernels/molten-protocol-session-core.build-plan.json"
            kind: "no-std-kernel"
            crate_name: "molten-protocol-session-core"
            expected_members: ["molten-protocol-session-core"]
            inputs_b3_path: "nix/no-std-kernels/molten-protocol-session-core.inputs.b3"
            no_std_guard: true
            unit2nix_args: ["-p" "molten-protocol-session-core"]
        }
        {
            id: "molten-raft-core"
            plan_path: "nix/no-std-kernels/molten-raft-core.build-plan.json"
            kind: "no-std-kernel"
            crate_name: "molten-raft-core"
            expected_members: ["molten-raft-core"]
            inputs_b3_path: "nix/no-std-kernels/molten-raft-core.inputs.b3"
            no_std_guard: true
            unit2nix_args: ["-p" "molten-raft-core"]
        }
        {
            id: "molten-reliability-model-core"
            plan_path: "nix/no-std-kernels/molten-reliability-model-core.build-plan.json"
            kind: "no-std-kernel"
            crate_name: "molten-reliability-model-core"
            expected_members: ["molten-reliability-model-core"]
            inputs_b3_path: "nix/no-std-kernels/molten-reliability-model-core.inputs.b3"
            no_std_guard: true
            unit2nix_args: ["-p" "molten-reliability-model-core"]
        }
        {
            id: "molten-resources-core"
            plan_path: "nix/no-std-kernels/molten-resources-core.build-plan.json"
            kind: "no-std-kernel"
            crate_name: "molten-resources-core"
            expected_members: ["molten-resources-core"]
            inputs_b3_path: "nix/no-std-kernels/molten-resources-core.inputs.b3"
            no_std_guard: true
            unit2nix_args: ["-p" "molten-resources-core"]
        }
        {
            id: "molten-retention-core"
            plan_path: "nix/no-std-kernels/molten-retention-core.build-plan.json"
            kind: "no-std-kernel"
            crate_name: "molten-retention-core"
            expected_members: ["molten-retention-core"]
            inputs_b3_path: "nix/no-std-kernels/molten-retention-core.inputs.b3"
            no_std_guard: true
            unit2nix_args: ["-p" "molten-retention-core"]
        }
        {
            id: "molten-runtime-admission-core"
            plan_path: "nix/no-std-kernels/molten-runtime-admission-core.build-plan.json"
            kind: "no-std-kernel"
            crate_name: "molten-runtime-admission-core"
            expected_members: ["molten-runtime-admission-core"]
            inputs_b3_path: "nix/no-std-kernels/molten-runtime-admission-core.inputs.b3"
            no_std_guard: true
            unit2nix_args: ["-p" "molten-runtime-admission-core"]
        }
        {
            id: "molten-service-fsm-core"
            plan_path: "nix/no-std-kernels/molten-service-fsm-core.build-plan.json"
            kind: "no-std-kernel"
            crate_name: "molten-service-fsm-core"
            expected_members: ["molten-service-fsm-core"]
            inputs_b3_path: "nix/no-std-kernels/molten-service-fsm-core.inputs.b3"
            no_std_guard: true
            unit2nix_args: ["-p" "molten-service-fsm-core"]
        }
        {
            id: "molten-wasm-policy-core"
            plan_path: "nix/no-std-kernels/molten-wasm-policy-core.build-plan.json"
            kind: "no-std-kernel"
            crate_name: "molten-wasm-policy-core"
            expected_members: ["molten-wasm-policy-core"]
            inputs_b3_path: "nix/no-std-kernels/molten-wasm-policy-core.inputs.b3"
            no_std_guard: true
            unit2nix_args: ["-p" "molten-wasm-policy-core"]
        }
    ]
}

export def resolve_candidate_commit [] {
    let jj_bin = (which jj | get -o 0.path | default "")
    if not ($jj_bin | is-empty) {
        let jj_res = (^$jj_bin log -r "@" -n 1 --no-graph -T "commit_id" | complete)
        if ($jj_res.exit_code == 0) and (not ($jj_res.stdout | str trim | is-empty)) {
            return ($jj_res.stdout | str trim)
        }
    }
    let git_res = (^git rev-parse HEAD | complete)
    if ($git_res.exit_code == 0) and (not ($git_res.stdout | str trim | is-empty)) {
        return ($git_res.stdout | str trim)
    }
    error make { msg: "fail-closed: unable to resolve candidate commit via jj or git" }
}

export def extract_run_dir [stdin_text: string] {
    let matches = (
        $stdin_text
        | parse -r 'MOLTEN_SYNC_PLANS_RUN_DIR=(?P<dir>[^\s"\\]+)'
        | get dir
        | uniq
    )
    if ($matches | length) != 1 {
        error make { msg: $"fail-closed: expected 1 unique MOLTEN_SYNC_PLANS_RUN_DIR on stdin, got ($matches | to json -r)" }
    }
    $matches | first
}

export def sha256_file [path: string] {
    open --raw $path | hash sha256
}

export def expected_kernel_inputs [plan: record] {
    let local_manifests = (
        $plan.crates
        | values
        | where {|c| ($c.source?.type? | default "") == "local" }
        | each {|c| $"($c.source.path)/Cargo.toml" }
    )
    [
        ".cargo/config.toml"
        "Cargo.lock"
        "Cargo.toml"
        "rust-toolchain.toml"
    ]
    | append $local_manifests
    | uniq
    | sort
}

export def parse_inputs_b3_paths [b3_path: string] {
    open --raw $b3_path
    | lines
    | where {|l| not ($l | str trim | is-empty) }
    | each {|l| $l | split row "  " | last }
    | uniq
    | sort
}
