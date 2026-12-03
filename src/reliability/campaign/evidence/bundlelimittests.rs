//! The bundle's structural bounds: entries, names, artifacts, paths and bytes. A bound that is
//! admitted but whose run holds no campaign content is refused only for its content.

type Input = super::super::bundle::Input;
type Run = super::super::bundle::Run<super::super::bundle::Locator>;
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
            let artifacts = plain(files, &run_id, 1).iter().map(|path| super::locator("data", path)).collect();
            Run { run_id, artifacts }
        })
        .collect();
}

#[test]
fn entries_are_non_empty_bounded_and_unique() {
    let max = super::super::bundle::MAX_ENTRIES;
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
    let long = "r".repeat(super::super::bundle::MAX_NAME_BYTES);
    assert!(super::outcome(|input, _| input.entries[1].artifacts[1].role = long.clone()).is_ok());
    let unsummarized = |input: &mut Input, files: &mut Files| {
        input.entries = vec![Run {
            run_id: long.clone(),
            artifacts: plain(files, &long, 1).iter().map(|path| super::locator("data", path)).collect(),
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
            input.entries[1].artifacts =
                plain(files, &run_id, count).iter().map(|path| super::locator("data", path)).collect();
        }
    };
    assert_eq!(super::denied(fill(super::super::bundle::MAX_ARTIFACTS)), Issue::NoSummary);
    assert_eq!(super::denied(fill(super::super::bundle::MAX_ARTIFACTS + 1)), Issue::Artifacts);
    assert_eq!(super::denied(|input, _| input.entries[0].artifacts.clear()), Issue::Artifacts);
    let shared = |input: &mut Input, _: &mut Files| {
        let path = input.entries[0].artifacts[0].path.clone();
        input.entries[0].artifacts.push(super::locator("copy", &path));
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
    let longest = "p".repeat(super::super::bundle::MAX_PATH_BYTES);
    for path in ["a", "a/b.c/d", "...", ".hidden/x", longest.as_str()] {
        assert!(super::super::bundle::path_admitted(path), "{path}");
    }
    let too_long = format!("{longest}p");
    let absolute = ["", "/etc/passwd", "../x", "a/../b", "a/./b"];
    let malformed = ["./a", "a//b", "a/", "a\\b", "a\nb", too_long.as_str()];
    for path in absolute.into_iter().chain(malformed) {
        assert!(!super::super::bundle::path_admitted(path), "{path:?}");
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
    assert!(super::super::bundle::artifact_len_admitted(super::super::bundle::MAX_ARTIFACT_BYTES));
    assert!(!super::super::bundle::artifact_len_admitted(super::super::bundle::MAX_ARTIFACT_BYTES + 1));
    assert_eq!(super::denied(|_, files| drop(files.remove("run-b/live-reliability/history.json"))), Issue::Read);
}
