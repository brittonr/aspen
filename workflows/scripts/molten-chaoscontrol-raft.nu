# Arm 0: molten-raft-runtime Iroh QUIC + Redb fault & recovery test suite.
# Pure Nushell (zero Python, zero POSIX).

def main [] {
    let repo_root = ($env.MOLTEN_REPO_ROOT? | default (pwd) | str trim)
    cd $repo_root

    let t0 = (date now | into int)
    let res = (^cargo test --locked -p molten-raft-runtime | complete)
    let t1 = (date now | into int)
    let wall_ms = ([1, (($t1 - $t0) // 1000000)] | math max)
    let combined = $"($res.stdout)\n($res.stderr)"

    let rows = (
        $combined
        | lines
        | where {|l| ($l | str starts-with "test result:") }
        | each {|l|
            let m = ($l | parse -r 'test result: \w+\. (?P<p>\d+) passed; (?P<f>\d+) failed; (?P<i>\d+) ignored')
            if ($m | is-empty) { { p: 0, f: 0, i: 0 } } else {
                let first = ($m | first)
                { p: ($first.p | into int), f: ($first.f | into int), i: ($first.i | into int) }
            }
        }
    )
    let passed = if ($rows | is-empty) { 0 } else { $rows | get p | math sum }
    let failed = if ($rows | is-empty) { 0 } else { $rows | get f | math sum }

    let out = {
        schema: "molten.chaoscontrol-gate.arm-raft.v1"
        crate_name: "molten-raft-runtime"
        passed: $passed
        failed: $failed
        wall_ms: $wall_ms
        exit_code: $res.exit_code
        verdict: (if ($res.exit_code == 0) and ($failed == 0) and ($passed >= 4) { "PASS" } else { "FAIL" })
    }
    print ($out | to json -r)
    if $out.verdict != "PASS" {
        exit 1
    }
}
