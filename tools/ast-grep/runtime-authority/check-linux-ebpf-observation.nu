#!/usr/bin/env nu

def scan-dir [dir: string, rule_path: string, paths: list<string>] {
    let result = (
        do {
            cd $dir
            ^ast-grep scan --rule $rule_path --json=compact --no-ignore vcs --no-ignore dot --no-ignore parent ...$paths
        } | complete
    )
    $result
}

def check-fixtures [
    authority: string
    tmp: string
    rule: string
    expected: list<string>
    probes: list<string>
] {
    let rule_path = ($authority | path join "rules" $"($rule).yml")

    let denied = (scan-dir ($tmp | path join "denied") $rule_path $probes)
    if $denied.exit_code != 1 {
        error make { msg: $"($rule): denied fixture expected ast-grep diagnostic status 1, got ($denied.exit_code)\n($denied.stderr)" }
    }
    let denied_items = ($denied.stdout | from json)
    let all_matching_meta = ($denied_items | all {|item| $item.ruleId == $rule and $item.severity == "error" })
    if not $all_matching_meta {
        error make { msg: $"Unexpected findings metadata for ($rule) \(denied\):\n($denied.stdout)" }
    }
    let actual_pairs = (
        $denied_items
        | each {|item| { file: $item.file, text: $item.text } }
        | sort-by file text
    )
    let expected_pairs = (
        $probes
        | each {|p| $expected | each {|e| { file: $p, text: $e } } }
        | flatten
        | sort-by file text
    )
    if $actual_pairs != $expected_pairs {
        error make { msg: $"Unexpected findings for ($rule) \(denied\):\nactual: ($actual_pairs | to json)\nexpected: ($expected_pairs | to json)" }
    }

    let safe = (scan-dir ($tmp | path join "safe") $rule_path $probes)
    if $safe.exit_code != 0 {
        error make { msg: $"($rule): safe fixture expected exit code 0, got ($safe.exit_code)\n($safe.stdout)\n($safe.stderr)" }
    }
    let safe_items = ($safe.stdout | from json)
    if ($safe_items | length) != 0 {
        error make { msg: $"Unexpected findings for ($rule) \(safe\):\n($safe.stdout)" }
    }
}

def main [src: string] {
    let authority = ($src | path join "tools/ast-grep/runtime-authority")
    let tmp = ($env.TMPDIR? | default "/tmp")
    let boundary = "ebpf-observation-mutation-boundary"
    let extension = "extension-bpf-mutation-handles"
    let loader = "molten-bpf-loader-library"
    let example = "examples/ebpf-observe.rs"
    let node = "crates/molten-cli/src/cli/ops/node/lifecycle/hosting/linuxobservation.rs"
    let admission = "src/fabric_observability/nodeadmission.rs"
    let observer = "src/fabric_observability/nodeadmission"
    let adapter_dirs = [
        "src/fabric_observability/kernel"
        "crates/molten-core/src/fabric_observability/ebpf"
    ]
    let extension_dirs = [
        "src/system_extension"
        "crates/molten-core/src/system_extension"
    ]
    let adapter_probes = (
        ($adapter_dirs | each {|d| $"($d)/mod.rs"})
        | append [$admission $"($observer)/observerpoll.rs" $node $example]
    )
    let extension_probes = ($extension_dirs | each {|d| $"($d)/mod.rs"})
    let loader_probes = ($adapter_probes | append $extension_probes)

    let pos_fixture = ($authority | path join "fixtures/positive/ebpf_observation_boundary.rs")
    let neg_fixture = ($authority | path join "fixtures/negative/ebpf_observation_read.rs")

    # Mirror real source paths so the plants exercise the rules' production globs.
    # Both fixtures are parsed as text only. Never build or execute them.
    for probe in $loader_probes {
        let real_path = ($src | path join $probe)
        if not (($real_path | path exists) and (($real_path | path type) == "file")) {
            error make { msg: $"missing expected source probe: ($real_path)" }
        }
        let denied_dst = ($tmp | path join "denied" $probe)
        let safe_dst = ($tmp | path join "safe" $probe)
        mkdir ($denied_dst | path dirname)
        mkdir ($safe_dst | path dirname)
        cp -f $pos_fixture $denied_dst
        cp -f $neg_fixture $safe_dst
    }

    check-fixtures $authority $tmp $boundary [
        "aya"
        "MapMut"
        "LinkFd"
        "libc::syscall(PLANTED_ONLY)"
        "std::fs::read_dir(PLANTED_ONLY)"
        '"/sys/fs/bpf"'
        'r"/proc/planted-only"'
        "caps::set(PLANTED_ONLY)"
        "planted_root.write(PLANTED_ONLY)"
    ] $adapter_probes

    check-fixtures $authority $tmp $extension ["aya" "MapMut" "LinkFd"] $extension_probes
    check-fixtures $authority $tmp $loader ["aya"] $loader_probes

    # Production scans
    let ext_res = (scan-dir $src ($authority | path join "rules" $"($extension).yml") $extension_dirs)
    if $ext_res.exit_code != 0 or (($ext_res.stdout | from json | length) != 0) {
        error make { msg: $"Unexpected findings for ($extension) \(production\):\n($ext_res.stdout)\n($ext_res.stderr)" }
    }

    let loader_res = (scan-dir $src ($authority | path join "rules" $"($loader).yml") ["src" "crates" $example])
    if $loader_res.exit_code != 0 or (($loader_res.stdout | from json | length) != 0) {
        error make { msg: $"Unexpected findings for ($loader) \(production\):\n($loader_res.stdout)\n($loader_res.stderr)" }
    }

    # Allow only the example's own-status locator and the node's exact read of the
    # running boot ID. All endpoint and profile reads stay capability-relative.
    let boundary_targets = ($adapter_dirs | append [$admission $observer $node $example])
    let bound_res = (scan-dir $src ($authority | path join "rules" $"($boundary).yml") $boundary_targets)
    let bound_items = ($bound_res.stdout | from json)
    let ok = if $bound_res.exit_code == 0 {
        ($bound_items | length) == 0
    } else if $bound_res.exit_code == 1 {
        let expected_example_line = '    let own_process = std::path::PathBuf::from(format!("/proc/{}", std::process::id()));'
        let expected_node_line = '    std::fs::File::open("/proc/sys/kernel/random/boot_id")'
        (($bound_items | length) > 0) and ($bound_items | all {|item|
            let trimmed_lines = ($item.lines | str trim --right --char "\n")
            let is_example = (
                $item.file == $example
                and $item.text == '"/proc/{}"'
                and $trimmed_lines == $expected_example_line
            )
            let is_node = (
                $item.file == $node
                and (
                    $item.text == '"/proc/sys/kernel/random/boot_id"'
                    or $item.text == 'std::fs::File::open("/proc/sys/kernel/random/boot_id")'
                )
                and $trimmed_lines == $expected_node_line
            )
            $item.ruleId == $boundary and $item.severity == "error" and ($is_example or $is_node)
        })
    } else {
        false
    }

    if not $ok {
        error make { msg: $"Unexpected findings for ($boundary) \(production, exit=($bound_res.exit_code)\):\n($bound_res.stdout)\n($bound_res.stderr)" }
    }
}
