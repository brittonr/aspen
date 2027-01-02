//! The bundle's structural bounds: entries, names, artifacts, paths and bytes. A bound that is
//! admitted but whose run holds no campaign content is refused only for its content.

type Input = super::super::super::bundle::Input;
type Run = super::super::super::bundle::Run<super::super::super::bundle::Locator>;
type Files = super::Files;
type Issue = super::Issue;

/// `count` plain files of `run_id`, inside its run directory but holding no campaign content.
fn plain(files: &mut Files, run_id: &str, count: usize) -> Vec<String> {
    let paths: Vec<String> = (0..count).map(|index| format!("{run_id}/bulk/{index:03}.bin")).collect();
    paths.iter().for_each(|path| drop(files.insert(path.clone(), path.clone().into_bytes())));
    paths
}

fn plain_runs(input: &mut Input, files: &mut Files, count: usize) {
    input.entries = (0..count)
        .map(|index| {
            let run_id = format!("run-{index:03}");
            let artifacts = plain(files, &run_id, 1)
                .iter()
                .map(|path| super::locator(crate::codec::FieldLabel("data"), path))
                .collect();
            Run { run_id, artifacts }
        })
        .collect();
}

#[test]
fn entries_are_non_empty_bounded_and_unique() {
    let max = super::super::super::bundle::MAX_ENTRIES;
    assert_eq!(super::denied(|input, files| plain_runs(input, files, max)), Issue::NoSummary);
    assert_eq!(super::denied(|input, files| plain_runs(input, files, max + 1)), Issue::Entries);
    assert_eq!(super::denied(|input, _| input.entries.clear()), Issue::Entries);
    let duplicate = |input: &mut Input, _: &mut Files| {
        input.entries[1].run_id = input.entries[0].run_id.clone();
        input.entries[1].artifacts = input.entries[0].artifacts.clone();
    };
    assert_eq!(super::denied(duplicate), Issue::DuplicateRun);
}

#[test]
fn run_ids_and_roles_are_bounded_names() {
    let long = "r".repeat(super::super::super::bundle::MAX_NAME_BYTES);
    assert!(super::outcome(|input, _| input.entries[1].artifacts[1].role = long.clone()).is_ok());
    let unsummarized = |input: &mut Input, files: &mut Files| {
        input.entries = vec![Run {
            run_id: long.clone(),
            artifacts: plain(files, &long, 1)
                .iter()
                .map(|path| super::locator(crate::codec::FieldLabel("data"), path))
                .collect(),
        }];
    };
    assert_eq!(super::denied(unsummarized), Issue::NoSummary);
    for name in ["", "run/a", "run a", format!("{long}r").as_str()] {
        assert_eq!(super::denied(|input, _| input.entries[1].artifacts[1].role = name.into()), Issue::Role);
        assert_eq!(super::denied(|input, _| input.entries[1].run_id = name.into()), Issue::RunId);
    }
}

#[test]
fn artifacts_are_non_empty_bounded_and_unique_by_role_and_path() {
    let fill = |count: usize| {
        move |input: &mut Input, files: &mut Files| {
            let run_id = input.entries[1].run_id.clone();
            input.entries[1].artifacts = plain(files, &run_id, count)
                .iter()
                .map(|path| super::locator(crate::codec::FieldLabel("data"), path))
                .collect();
        }
    };
    assert_eq!(super::denied(fill(super::super::super::bundle::MAX_ARTIFACTS)), Issue::NoSummary);
    assert_eq!(super::denied(fill(super::super::super::bundle::MAX_ARTIFACTS + 1)), Issue::Artifacts);
    assert_eq!(super::denied(|input, _| input.entries[0].artifacts.clear()), Issue::Artifacts);
    let shared = |input: &mut Input, _: &mut Files| {
        let path = input.entries[0].artifacts[0].path.clone();
        input.entries[0].artifacts.push(super::locator(crate::codec::FieldLabel("copy"), &path));
    };
    assert!(super::outcome(shared).is_ok());
    let repeated = |input: &mut Input, _: &mut Files| {
        let first = input.entries[0].artifacts[0].clone();
        input.entries[0].artifacts.push(first);
    };
    assert_eq!(super::denied(repeated), Issue::DuplicateArtifact);
}

#[test]
fn paths_are_relative_normalized_bounded_and_inside_their_run() {
    let longest = "p".repeat(super::super::super::bundle::MAX_PATH_BYTES);
    for path in ["a", "a/b.c/d", "...", ".hidden/x", longest.as_str()] {
        assert!(super::super::super::bundle::path_admitted(path), "{path}");
    }
    let too_long = format!("{longest}p");
    let absolute = ["", "/etc/passwd", "../x", "a/../b", "a/./b"];
    let malformed = ["./a", "a//b", "a/", "a\\b", "a\nb", too_long.as_str()];
    for path in absolute.into_iter().chain(malformed) {
        assert!(!super::super::super::bundle::path_admitted(path), "{path:?}");
    }
    let escaping = |input: &mut Input, files: &mut Files| {
        files.insert("../outside.json".into(), b"{}".to_vec());
        input.entries[0].artifacts[0].path = "../outside.json".into();
    };
    assert_eq!(super::denied(escaping), Issue::Path);
    // Entry 0 is `run-b`; a file of `run-a` (or `run-bb`) is not inside its run directory.
    for path in ["run-a/summary.json", "run-bb/summary.json", "run-b"] {
        let (mut input, mut files) = super::fixture();
        files.insert(path.into(), b"{}".to_vec());
        input.entries[0].artifacts[0].path = path.into();
        assert_eq!(super::assemble(&input, &files).err(), Some(Issue::RunPath), "{path}");
    }
}

#[test]
fn artifact_bytes_are_bounded_and_read_failures_propagate() {
    assert!(super::super::super::bundle::artifact_len_admitted(super::super::super::bundle::MAX_ARTIFACT_BYTES));
    assert!(!super::super::super::bundle::artifact_len_admitted(
        super::super::super::bundle::MAX_ARTIFACT_BYTES + 1
    ));
    assert_eq!(super::denied(|_, files| drop(files.remove("run-b/live-reliability/history.json"))), Issue::Read);
}

/// The bundle's reads as `files` serves them, in order, and the assembly's outcome.
fn logged(
    input: &Input,
    files: &Files,
    judged_bytes: u64,
) -> (Vec<String>, Result<super::super::super::bundle::Assembled, Issue>) {
    let declaration = super::super::super::admission::contentselections::declaration(&input.environment);
    let mut reads = Vec::new();
    let outcome = super::super::super::bundle::assemble_within(
        input,
        &declaration,
        &mut |path: &str| {
            reads.push(path.to_owned());
            files.get(path).cloned().ok_or(Issue::Read)
        },
        judged_bytes,
    );
    (reads, outcome)
}

// r[verify molten.fabric_consistency.production_evidence_content]
#[test]
fn runs_are_judged_one_at_a_time_from_only_their_judged_files_within_a_bound() {
    let (input, files) = super::fixture();
    let (reads, outcome) = logged(&input, &files, super::super::super::bundle::MAX_JUDGED_BYTES);
    assert!(outcome.is_ok(), "{outcome:?}");
    let listed: Vec<&str> = input.entries.iter().flat_map(|entry| &entry.artifacts).map(|a| a.path.as_str()).collect();
    let (digested, judged) = reads.split_at(listed.len());
    assert_eq!(
        digested.iter().map(String::as_str).collect::<std::collections::BTreeSet<_>>(),
        listed.iter().copied().collect(),
        "every artifact is digested before any run is judged"
    );
    let mut runs: Vec<&str> = judged.iter().filter_map(|path| path.split('/').next()).collect();
    let judged_order = runs.clone();
    runs.dedup();
    assert_eq!(runs, ["run-a", "run-b"], "one run at a time, each judged: {judged_order:?}");
    let unjudged = judged.iter().find(|path| path.ends_with("effects.jsonl"));
    assert_eq!(unjudged, None, "an unjudged file is never re-read");
    // One run's judged files, in bytes: the bound admits exactly them and refuses one byte less.
    let run = super::super::super::content::contentfixtures::workload(
        crate::live_reliability::intake::fixture::Scenario::restart(),
        "run-a",
        &super::Site::fixture(),
    );
    let (single, files) =
        super::super::super::content::contentfixtures::bundled("crash-and-restart", &super::Site::fixture(), vec![(
            "run-a", run,
        )]);
    let (reads, _) = logged(&single, &files, super::super::super::bundle::MAX_JUDGED_BYTES);
    let artifacts = single.entries[0].artifacts.len();
    let judged_bytes: u64 = reads[artifacts..].iter().map(|path| files[path].len() as u64).sum();
    assert!(logged(&single, &files, judged_bytes).1.is_ok());
    assert_eq!(logged(&single, &files, judged_bytes - 1).1.err(), Some(Issue::JudgedBytes));
}

/// A bundle is judged only against the declaration of its own environment.
// r[verify molten.fabric_consistency.production_evidence_keys]
#[test]
fn a_declaration_of_another_environment_is_refused() {
    let (input, files) = super::fixture();
    let declaration = super::super::super::admission::contentselections::declaration("another-lan");
    let outcome = super::super::super::bundle::assemble(&input, &declaration, &mut |path: &str| {
        files.get(path).cloned().ok_or(Issue::Read)
    });
    assert_eq!(outcome.err(), Some(Issue::Declaration));
}
