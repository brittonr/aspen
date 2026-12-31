//! Small retained campaign runs in the layout `molten reliability campaign` writes, one per
//! scenario family: a workload run's `live-reliability/` tree and `import-inputs/` (from the
//! intake's synthetic campaign), and the replay, membership-probe, runbook and soak transcripts,
//! each with the selection its summary binds. Replay requests carry real signatures under the
//! fixture controller's client key. The bundle and content tests build on them; [`committed`]
//! lists the runs copied to [`COMMITTED`] for the CLI harness.

#![cfg(test)]

pub(crate) type Files = std::collections::BTreeMap<String, Vec<u8>>;
type Scenario = crate::live_reliability::intake::fixture::Scenario;

pub(crate) const ENVIRONMENT: &str = "cli-harness-lan";
pub(crate) const REV: &str = "0123456789abcdef0123456789abcdef01234567";
/// The committed copies, relative to the crate root.
pub(crate) const COMMITTED: &str = "tests/fixtures/production-evidence";
const NODES: [&str; 3] = ["node-a", "node-b", "node-c"];
const RUNBOOK_KINDS: [&str; 4] = ["cold-restart", "grant-renewal", "rollback", "roll-forward"];
const NS_PER_MS: u64 = 1_000_000;

/// The environment and startup source binding a generated run ran on.
pub(crate) struct Site {
    pub environment: String,
    pub binding: String,
}

impl Site {
    /// The fixture cohort's own environment and binding.
    pub(crate) fn fixture() -> Self {
        Self::on(&crate::live_reliability::evidenceproof::tests::source_binding())
    }

    pub(crate) fn on(binding: &str) -> Self {
        Self {
            environment: ENVIRONMENT.into(),
            binding: binding.into(),
        }
    }
}

/// The runs the CLI harness bundles: one workload run of a class with one kind, the disk loss, and
/// every non-workload family.
pub(crate) fn committed() -> Vec<(&'static str, Files)> {
    let site = Site::fixture();
    vec![
        ("fixture-process-restart", workload(Scenario::restart(), "fixture-process-restart", &site)),
        ("fixture-disk-loss", workload(Scenario::disk_loss(), "fixture-disk-loss", &site)),
        ("fixture-stale-epoch-replay", replay("fixture-stale-epoch-replay", &site)),
        ("fixture-membership-probes", membership("fixture-membership-probes", &site)),
        ("fixture-operator-recovery", runbook("fixture-operator-recovery", &site)),
        ("fixture-resource-soak", soak("fixture-resource-soak", &site)),
    ]
}

/// A workload run of `scenario` as the cohort driver retains it, with the intake and import inputs.
pub(crate) fn workload(scenario: Scenario, run_id: &str, site: &Site) -> Files {
    let scenario = scenario.retained_as(run_id, &site.environment, &site.binding);
    let campaign = scenario.campaign();
    let selected = serde_json::json!({"kind":"workload","fault":scenario.operator.fault});
    let mut files = common(run_id, site, ("workload", "valid"), selected);
    files.insert("import-inputs/fault.json".into(), pretty(&scenario.operator.fault));
    let named = [
        ("profile.json", campaign.profile),
        ("targets.json", campaign.targets),
        ("product-profile.json", campaign.product_profile),
        ("operation-plan.json", campaign.plan),
        ("source-artifact.json", campaign.source_artifact),
        ("history.json", campaign.history),
        ("live-receipt.json", campaign.rail_receipt),
        ("teardown.json", campaign.teardown),
    ];
    let named = named.into_iter().map(|(name, bytes)| (name.to_owned(), bytes));
    let reports = campaign.reports.into_iter().map(|(checker, bytes)| (format!("report-{checker}.json"), bytes));
    let effects = campaign.effects.into_iter().map(|(id, bytes)| (format!("effects/{id}.json"), bytes));
    let readiness = campaign.readiness.into_iter().map(|(node, bytes)| (format!("readiness/{node}.json"), bytes));
    let tree = named.chain(reports).chain(effects).chain(readiness);
    files.extend(tree.map(|(name, bytes)| (format!("live-reliability/{name}"), bytes)));
    files
}

/// The `class` bundle input listing every file of each run under `<run_id>/`, its role the path
/// with `/` as `.` (as the operator's bundle inputs name them), and every file by bundle path.
pub(crate) fn bundled(class: &str, site: &Site, runs: Vec<(&str, Files)>) -> (super::super::bundle::Input, Files) {
    let entries: Vec<_> = runs
        .iter()
        .map(|(run_id, files)| {
            let artifacts: Vec<_> = files
                .keys()
                .map(|path| serde_json::json!({"role":path.replace('/', "."),"path":format!("{run_id}/{path}")}))
                .collect();
            serde_json::json!({"run_id":run_id,"artifacts":artifacts})
        })
        .collect();
    let all: Files = runs
        .into_iter()
        .flat_map(|(run_id, files)| files.into_iter().map(move |(path, bytes)| (format!("{run_id}/{path}"), bytes)))
        .collect();
    let input = serde_json::json!({"schema":super::super::bundle::INPUT_SCHEMA,"class":class,"environment":site.environment,
        "aspen_rev":REV,"binding_ref":site.binding,"entries":entries});
    (serde_json::from_value(input).expect("bundle input"), all)
}

/// Assembles `input` over in-memory `files`, authenticated against the fixture cohort's
/// declaration in the input's environment.
pub(crate) fn assemble(
    input: &super::super::bundle::Input,
    files: &Files,
) -> Result<super::super::bundle::Assembled, super::super::bundle::Issue> {
    let declaration = super::super::admission::contentselections::declaration(&input.environment);
    super::super::bundle::assemble(input, &declaration, &mut |path: &str| {
        files.get(path).cloned().ok_or(super::super::bundle::Issue::Read)
    })
}

/// Re-parses one retained JSON file, edits it, and writes it back pretty.
pub(crate) fn edit(files: &mut Files, path: &str, change: impl FnOnce(&mut serde_json::Value)) {
    let mut value: serde_json::Value = serde_json::from_slice(&files[path]).expect("retained json");
    change(&mut value);
    files.insert(path.into(), pretty(&value));
}

/// A stale-epoch replay whose every resend was fenced and whose retries committed in later terms.
pub(crate) fn replay(run_id: &str, site: &Site) -> Files {
    let [a, b, c] = endpoints();
    let capture = request("replay:Capture:0", &a, (3, 1));
    let step = |kind: &str, endpoint: &str, at: u64, sent: &serde_json::Value, denial: Option<&str>| {
        let answered = response(sent["endpoint"].as_str().unwrap_or_default(), &sent["operation"]["id"], denial);
        serde_json::json!({"kind":kind,"endpoint":endpoint,"at_ns":at,"request":sent,"response":answered,"exit":null})
    };
    let stopped = |kind: &str, at: u64| serde_json::json!({"kind":kind,"endpoint":a,"at_ns":at,"exit":0});
    let fenced = "signed write is fenced to Raft term 3 but the leader term is 4";
    let steps = [
        step("capture", &a, 10, &capture, None),
        step("same-term-replay", &a, 20, &capture, Some("signed invocation already applied")),
        stopped("failover-stop", 30),
        step("failover-retry", &b, 40, &request("replay:FailoverRetry:0", &b, (4, 2)), None),
        step("failover-replay", &b, 50, &capture, Some(fenced)),
        step("failover-replay", &c, 51, &capture, Some(fenced)),
        stopped("restart", 60),
        step("restart-replay", &a, 70, &capture, Some(fenced)),
        step("resigned-retry", &a, 80, &request("replay:ResignedRetry:0", &a, (5, 3)), None),
    ];
    let transcript = serde_json::json!({"schema":crate::live_reliability::campaign::replay::SCHEMA,"run_id":run_id,
        "member":NODES[0],"steps":steps,"after":cohort(90)});
    let selected = serde_json::json!({"kind":"stale-epoch-replay","member":NODES[0]});
    transcribed(run_id, site, ("stale-epoch-replay", "replay-transcript.json"), (selected, &transcript))
}

/// Every declared membership probe denied with its expected diagnostic, then a serving cohort.
pub(crate) fn membership(run_id: &str, site: &Site) -> Files {
    let [a, _, _] = endpoints();
    let teardown = "teardown-outside-local-endpoint";
    let scripted = |id: &str, expect: &str| {
        serde_json::json!({"id":id,"kind":id,"host":NODES[0],"target":null,
            "script":format!("molten reliability live-authority --probe {id}"),"expect":expect})
    };
    let probes = [
        scripted("non-member-grant", "cohort has no such member"),
        scripted("substituted-membership", "live cohort names, keys or grant lifetime are not admitted"),
        serde_json::json!({"id":"foreign-teardown","kind":"foreign-teardown","host":NODES[0],"target":NODES[1],
            "script":null,"expect":teardown}),
    ];
    let observed = probes.iter().zip(1_u64..).map(|(probe, n)| match probe["script"].as_str() {
        Some(_) => serde_json::json!({"probe":probe,"at_ns":n * 10,"exit":1,
            "output":format!("error: invalid harness artifact: {}\n", probe["expect"].as_str().unwrap_or_default()),
            "response":null}),
        None => serde_json::json!({"probe":probe,"at_ns":n * 10,"exit":null,"output":"",
            "response":response(&a, &serde_json::Value::Null, Some(teardown))}),
    });
    let transcript = serde_json::json!({"schema":crate::live_reliability::campaign::membership::SCHEMA,
        "run_id":run_id,"probes":observed.collect::<Vec<_>>(),"after":cohort(40)});
    let selected = serde_json::json!({"kind":"membership-probes","probes":probes});
    transcribed(run_id, site, ("membership-probes", "membership-transcript.json"), (selected, &transcript))
}

/// Every runbook step's action ran on every member and succeeded, and the cohort served after each.
pub(crate) fn runbook(run_id: &str, site: &Site) -> Files {
    let steps = RUNBOOK_KINDS.into_iter().zip(1_u64..).map(|(kind, n)| {
        let executed = NODES.map(|node| {
            serde_json::json!({"host":node,"command":format!("runbook {kind}"),"at_ns":n * 100,"exit":0,
                "stdout_b3":crate::live_reliability::campaign::digest(b"")})
        });
        serde_json::json!({"id":kind,"kind":kind,"started_ns":n * 100,"executed":executed,"after":cohort(n * 100 + 50)})
    });
    let transcript = serde_json::json!({"schema":crate::live_reliability::campaign::runbook::SCHEMA,
        "run_id":run_id,"steps":steps.collect::<Vec<_>>()});
    let planned = RUNBOOK_KINDS.map(
        |kind| serde_json::json!({"id":kind,"kind":kind,"actions":[{"host":"all","script":format!("runbook {kind}")}]}),
    );
    let selected = serde_json::json!({"kind":"operator-recovery","steps":planned});
    transcribed(run_id, site, ("operator-recovery", "runbook-transcript.json"), (selected, &transcript))
}

/// A two-second soak of every member, one sample a second, within every declared bound.
pub(crate) fn soak(run_id: &str, site: &Site) -> Files {
    let declared = crate::live_reliability::campaign::soak::Declared {
        hosts: NODES.map(str::to_owned).into(),
        duration_ms: 2_000,
        interval_ms: 1_000,
        max_gap_ms: 1_500,
        redb_max_bytes: 1_048_576,
    };
    let samples: Vec<_> = (0..3_u64).flat_map(|round| (0..3_u64).map(move |member| sample(round, member))).collect();
    let report = crate::live_reliability::campaign::soak::evaluate(&declared, &samples).expect("soak within bounds");
    let soak = crate::live_reliability::campaign::sampler::Soak {
        schema: crate::live_reliability::campaign::sampler::SCHEMA.into(),
        run_id: run_id.into(),
        samples,
        failures: std::collections::BTreeMap::new(),
        report: Some(report),
        issue: None,
    };
    let value = serde_json::to_value(&soak).expect("soak json");
    let selected = serde_json::json!({"kind":"resource-soak","declared":declared,
        "redb":"/var/lib/molten/ledger/coordination/fabric-durability.redb"});
    transcribed(run_id, site, ("resource-soak", "soak.json"), (selected, &value))
}

fn sample(round: u64, member: u64) -> crate::live_reliability::campaign::soak::Sample {
    crate::live_reliability::campaign::soak::Sample {
        host: NODES[usize::try_from(member).expect("member index")].into(),
        at_ns: round * 1_000 * NS_PER_MS + member * NS_PER_MS,
        main_pid: 900 + member,
        restarts: 0,
        active_state: "active".into(),
        memory_current: 8_388_608 + round * 4_096,
        memory_peak: 9_437_184,
        memory_max: Some(4_294_967_296),
        tasks_current: 4,
        tasks_max: Some(1_024),
        cpu_usage_ns: round * 7_000_000,
        limit_nofile: Some(8_192),
        fds: 12,
        redb_bytes: 548_864,
    }
}

/// The summary, the selection it binds, the import inputs and the effect log every scenario
/// retains.
fn common(run_id: &str, site: &Site, (scenario, verdict): (&str, &str), selected: serde_json::Value) -> Files {
    let operator = Scenario::restart().operator;
    let effects = format!("{{\"at_ns\":1,\"host\":\"{}\",\"command\":\"true\",\"exit\":0}}\n", NODES[0]).into_bytes();
    let selection = super::super::admission::contentselections::selection(run_id, site, selected);
    let summary = serde_json::json!({"schema":super::super::SUMMARY_SCHEMA,"run_id":run_id,"environment":site.environment,
        "aspen_rev":REV,"mode":"live","production_admission":super::super::DENIAL_MODE,"scenario":scenario,
        "classification":"bounded-live-valid","checker_verdict":verdict,"exit":{},"issues":[],
        "effects_ref":super::super::digest(&effects),"selection_ref":super::super::digest(&selection),
        "source_binding_ref":site.binding});
    Files::from([
        ("summary.json".to_owned(), pretty(&summary)),
        (super::super::content::SELECTION_FILE.to_owned(), selection),
        ("effects.jsonl".to_owned(), effects),
        ("import-inputs/checker.json".to_owned(), pretty(&operator.checker)),
        ("import-inputs/identities.json".to_owned(), pretty(&operator.identities)),
    ])
}

fn transcribed(
    run_id: &str,
    site: &Site,
    (scenario, name): (&str, &str),
    (selected, transcript): (serde_json::Value, &serde_json::Value),
) -> Files {
    let mut files = common(run_id, site, (scenario, "not-applicable"), selected);
    files.insert(name.into(), pretty(transcript));
    files
}

fn endpoints() -> [String; 3] {
    ["192.168.1.1", "192.168.1.2", "192.168.1.3"].map(crate::live_reliability::intake::fixture::endpoint)
}

/// One endpoint's read after a phase, alike on every member.
fn cohort(at_ms: u64) -> serde_json::Value {
    let reads = endpoints()
        .map(|endpoint| serde_json::json!({"endpoint":endpoint,"outcome":"ok","value":{"type":"integer","value":1}}));
    serde_json::json!({"at_ns":at_ms * NS_PER_MS,"units_active":true,"agreed_term":5,"reads":reads})
}

/// A write fenced to `term` with a nonce of `nonce` bytes, signed by the controller's client key.
fn request(id: &str, endpoint: &str, (term, nonce): (u64, u8)) -> serde_json::Value {
    let unsigned = serde_json::json!({"schema":"onixos.live-client.v1","phase":"invoke",
        "run_id":super::super::admission::contentselections::COHORT_RUN,"endpoint":endpoint,"operation":{"id":id,"process":"client-0",
        "object_key":"key","function":"write","value":{"type":"integer","value":1}},"deadline_ms":10_000});
    let mut request: crate::live_reliability::protocol::Request = serde_json::from_value(unsigned).expect("request");
    let scope = crate::live_reliability::intake::fixture::reference("client scope");
    let key = super::super::admission::contentselections::client_key();
    let signed = crate::live_reliability::authority::sign_invocation(&key, &scope, &request, [nonce; 32], term);
    request.authorization = Some(signed.expect("signed request"));
    serde_json::to_value(&request).expect("request json")
}

/// `ok`, or a pre-effect denial carrying `denial`, answering a request to `endpoint`.
fn response(endpoint: &str, operation_id: &serde_json::Value, denial: Option<&str>) -> serde_json::Value {
    serde_json::json!({"schema":"onixos.live-client.v1","run_id":super::super::admission::contentselections::COHORT_RUN,
        "endpoint":endpoint,"operation_id":operation_id,"outcome":if denial.is_some() { "fail" } else { "ok" },
        "value":null,"diagnostic":denial,"pre_effect_denial":denial.is_some()})
}

fn pretty<T: serde::Serialize>(value: &T) -> Vec<u8> {
    serde_json::to_vec_pretty(value).expect("fixture json")
}
