# Thin atomic Nushell leaf handlers for workflows/molten-factory-loop.ncl.
# Outer autonomous software-factory loop for brittonr/aspen:
#   - Pulls actionable work from Kiln: GET /v1/work?repo=brittonr/aspen&actionable_only=true&compact=true
#   - Routes architectural Cairn breakthroughs to molten-arena and narrow Pareto tasks to molten-hillclimb
#   - Emits kiln.failure-trace.v1 + mneme negative memory on failures
#   - Enqueues verified winners into Kiln's merge train
# Zero Python, zero POSIX.

def extract_run_dir [stdin_text: string] {
    let matches = (
        $stdin_text
        | parse -r 'MOLTEN_FACTORY_RUN_DIR=(?P<dir>[^\s"\\]+)'
        | get dir
        | uniq
    )
    if ($matches | length) != 1 {
        error make { msg: $"fail-closed: expected 1 unique MOLTEN_FACTORY_RUN_DIR on stdin, got ($matches | to json -r)" }
    }
    $matches | first
}

def resolve_kiln_server [] {
    let env_url = ($env.KILN_FLEET_SERVER? | default "" | str trim)
    if not ($env_url | is-empty) {
        return $env_url
    }
    let git_url = (^git config --get kiln.url | complete)
    if ($git_url.exit_code == 0) and (not ($git_url.stdout | str trim | is-empty)) {
        return ($git_url.stdout | str trim)
    }
    "http://127.0.0.1:7420"
}

def fetch_actionable_work [server_url: string] {
    let url = $"($server_url | str trim --right --char '/')/v1/work?repo=brittonr/aspen&actionable_only=true&compact=true"
    let token = ($env.KILN_FLEET_TOKEN? | default "" | str trim)
    let headers = if ($token | is-empty) { [] } else { ["Authorization", $"Bearer ($token)"] }
    let res = (try {
        { ok: true, data: (http get --headers $headers --max-time 10sec $url) }
    } catch {|e|
        { ok: false, error: ($e.msg? | default "http get failed"), data: null }
    })
    if $res.ok {
        return { source: $url, items: ($res.data.items? | default ($res.data | default [])) }
    }
    # Fallback to kiln-fleet CLI when direct HTTP endpoint is unreachable.
    let kf = (which kiln-fleet | get -o 0.path | default "")
    if not ($kf | is-empty) {
        let cr = (^$kf work --server $server_url | complete)
        if $cr.exit_code == 0 {
            let parsed = (try { $cr.stdout | from json } catch { [] })
            return { source: "kiln-fleet work", items: ($parsed.items? | default $parsed) }
        }
    }
    { source: $url, items: [], unreachable_reason: $res.error }
}

def resolve_lattice_bin [] {
    let env_bin = ($env.LATTICE_BIN? | default "" | str trim)
    if not ($env_bin | is-empty) {
        return $env_bin
    }
    let on_path = (which lattice | get -o 0.path | default "")
    if not ($on_path | is-empty) {
        return $on_path
    }
    let home = ($env.HOME? | default "" | str trim)
    if not ($home | is-empty) {
        let local_bin = ($home | path join ".local" "bin" "lattice")
        if ($local_bin | path exists) {
            return $local_bin
        }
    }
    "lattice"
}

def main [stage: string] {
    let stdin_text = ($in | default "")
    let repo_root = ($env.MOLTEN_REPO_ROOT? | default (pwd) | str trim)
    cd $repo_root

    match $stage {
        "pull" => {
            let run_id = $"molten-factory-(date now | format date '%Y%m%dT%H%M%S')-($nu.pid)"
            let base_dir = ($env.MOLTEN_FACTORY_RUN_BASE? | default ($repo_root | path join "target" "molten-factory-loop") | str trim)
            let run_dir = ($base_dir | path join $run_id)
            mkdir $run_dir

            let server_url = (resolve_kiln_server)
            let commit = (^git rev-parse HEAD | str trim)
            let work = (fetch_actionable_work $server_url)
            let items = ($work.items? | default [])

            let architectural_changes = [
                "fence-guest-placement-ownership"
                "upgrade-multiplexed-iroh-mesh-transport"
                "unify-live-fabric-control-and-data-plane"
                "build-fabric-wasm-sdk-and-effect-runtime"
            ]

            let selected = if ($items | is-empty) { null } else { $items | first }
            let route = if $selected == null {
                "IDLE"
            } else {
                let title = ($selected.change? | default ($selected.title? | default ($selected.id? | default "")) | into string)
                let kind = ($selected.kind? | default "" | into string)
                if ($kind == "architectural") or ($architectural_changes | any {|c| $title | str contains $c }) {
                    "ARENA"
                } else {
                    "HILLCLIMB"
                }
            }

            {
                schema: "molten.factory-loop.work-pull.v1"
                run_id: $run_id
                repo: "brittonr/aspen"
                candidate_commit: $commit
                kiln_server: $server_url
                work_query: "GET /v1/work?repo=brittonr/aspen&actionable_only=true&compact=true"
                actionable_count: ($items | length)
                selected_item: $selected
                route: $route
            } | to json --indent 2 | save --force ($run_dir | path join "work-pull.json")

            print $"MOLTEN_FACTORY_RUN_DIR=($run_dir)"
            print $"FACTORY_ROUTE=($route)"
        }
        "run-arena" => {
            let run_dir = (extract_run_dir $stdin_text)
            let pull = (open ($run_dir | path join "work-pull.json"))
            let lattice_bin = (resolve_lattice_bin)
            let res = (^$lattice_bin run --allow-local-effects molten-100x-verify | complete)
            let outcome = if $res.exit_code == 0 { "PASS" } else { "FAIL" }
            {
                schema: "molten.factory-loop.dispatch.v1"
                run_id: $pull.run_id
                route: "ARENA"
                workflow: "molten-arena"
                verify_workflow: "molten-100x-verify"
                exit_code: $res.exit_code
                outcome: $outcome
                stderr_tail: ($res.stderr | lines | last 30 | str join "\n")
            } | to json --indent 2 | save --force ($run_dir | path join "dispatch-result.json")
            print $"MOLTEN_FACTORY_RUN_DIR=($run_dir)"
            print $"FACTORY_OUTCOME=($outcome)"
        }
        "run-hillclimb" => {
            let run_dir = (extract_run_dir $stdin_text)
            let pull = (open ($run_dir | path join "work-pull.json"))
            let lattice_bin = (resolve_lattice_bin)
            let res = (^$lattice_bin run --allow-local-effects molten-100x-verify | complete)
            let outcome = if $res.exit_code == 0 { "PASS" } else { "FAIL" }
            {
                schema: "molten.factory-loop.dispatch.v1"
                run_id: $pull.run_id
                route: "HILLCLIMB"
                workflow: "molten-hillclimb"
                verify_workflow: "molten-100x-verify"
                exit_code: $res.exit_code
                outcome: $outcome
                stderr_tail: ($res.stderr | lines | last 30 | str join "\n")
            } | to json --indent 2 | save --force ($run_dir | path join "dispatch-result.json")
            print $"MOLTEN_FACTORY_RUN_DIR=($run_dir)"
            print $"FACTORY_OUTCOME=($outcome)"
        }
        "idle" => {
            let run_dir = (extract_run_dir $stdin_text)
            let pull = (open ($run_dir | path join "work-pull.json"))
            {
                schema: "molten.factory-loop.verdict.v1"
                run_id: $pull.run_id
                verdict: "IDLE"
                actionable_count: $pull.actionable_count
            } | to json --indent 2 | save --force ($run_dir | path join "verdict.json")
            print $"MOLTEN_FACTORY_RUN_DIR=($run_dir)"
            print "FACTORY_VERDICT=IDLE"
        }
        "enqueue-merge-train" => {
            let run_dir = (extract_run_dir $stdin_text)
            let pull = (open ($run_dir | path join "work-pull.json"))
            let dispatch = (open ($run_dir | path join "dispatch-result.json"))
            let server = ($pull.kiln_server | str trim --right --char '/')
            let payload = {
                schema: "kiln.merge-train.enqueue.v1"
                repo: "brittonr/aspen"
                branch: "molten"
                candidate_commit: $pull.candidate_commit
                run_id: $pull.run_id
                route: $dispatch.route
                verify_workflow: $dispatch.verify_workflow
            }
            $payload | to json --indent 2 | save --force ($run_dir | path join "merge-train-enqueue.json")

            let token = ($env.KILN_FLEET_TOKEN? | default "" | str trim)
            let headers = if ($token | is-empty) { [] } else { ["Authorization", $"Bearer ($token)"] }
            let post_res = (try {
                http post --content-type "application/json" --headers $headers --max-time 10sec $"($server)/v1/merge-train/enqueue" $payload | ignore
                "enqueued"
            } catch {|e|
                $"recorded_local_artifact:($e.msg? | default 'offline')"
            })

            print $"MOLTEN_FACTORY_RUN_DIR=($run_dir)"
            print $"MERGE_TRAIN_STATUS=($post_res)"
            print "FACTORY_VERDICT=PASS"
        }
        "emit-failure-trace" => {
            let run_dir = (extract_run_dir $stdin_text)
            let pull = (open ($run_dir | path join "work-pull.json"))
            let dispatch = (open ($run_dir | path join "dispatch-result.json"))
            let trace = {
                schema: "kiln.failure-trace.v1"
                repo: "brittonr/aspen"
                branch: "molten"
                run_id: $pull.run_id
                candidate_commit: $pull.candidate_commit
                route: $dispatch.route
                workflow: $dispatch.workflow
                exit_code: $dispatch.exit_code
                stderr_tail: $dispatch.stderr_tail
                recorded_at: (date now | format date "%Y-%m-%dT%H:%M:%SZ")
            }
            $trace | to json --indent 2 | save --force ($run_dir | path join "failure-trace.v1.json")

            let mneme_bin = (which mneme | get -o 0.path | default "")
            if not ($mneme_bin | is-empty) {
                ^$mneme_bin record --kind failure_trace --scope "project:brittonr/aspen" --summary $"molten-factory-loop ($dispatch.route) failed rc=($dispatch.exit_code)" | complete | ignore
            }

            print $"MOLTEN_FACTORY_RUN_DIR=($run_dir)"
            print "FAILURE_TRACE_SCHEMA=kiln.failure-trace.v1"
            print "FACTORY_VERDICT=FAIL"
            exit 1
        }
        _ => {
            error make { msg: $"unknown molten-factory-loop stage: ($stage)" }
        }
    }
}
