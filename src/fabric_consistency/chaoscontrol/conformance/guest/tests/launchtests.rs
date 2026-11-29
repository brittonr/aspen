//! Launch selection tests: environment or kernel command line, never both, never partial.

use super::*;

const CMDLINE: &str = "console=ttyS0 vm_id=1 molten.guest.input=/etc/molten/cohort.json molten.guest.id=1 \
                       molten.guest.mode=recover molten.guest.data=/data molten.guest.first_sequence=7";

fn environment(values: &[(&'static str, &'static str)]) -> impl Fn(&str) -> Option<String> {
    let values = values.to_vec();
    move |name| values.iter().find(|(key, _value)| *key == name).map(|(_key, value)| (*value).to_string())
}

fn full_environment() -> Vec<(&'static str, &'static str)> {
    vec![
        (GUEST_INPUT_ENV, "/etc/molten/cohort.json"),
        (GUEST_ID_ENV, "2"),
        (GUEST_MODE_ENV, "fresh"),
        (GUEST_DATA_ENV, "/data"),
        (GUEST_FIRST_SEQUENCE_ENV, "1"),
    ]
}

fn launch_error(values: &[(&'static str, &'static str)], cmdline: &str) -> String {
    guest_launch(environment(values), cmdline).expect_err("launch must deny").to_string()
}

// r[verify molten.testing.chaoscontrol_smr_profile]
#[test]
fn launch_reads_environment_or_kernel_command_line() {
    assert_eq!(guest_launch(environment(&[]), "console=ttyS0 vm_id=1").expect("not a guest"), None);
    let from_environment = guest_launch(environment(&full_environment()), "").expect("env").expect("guest");
    assert_eq!(from_environment, GuestLaunch {
        input: "/etc/molten/cohort.json".into(),
        guest_id: 2,
        mode: GuestMode::Fresh,
        data: "/data".into(),
        first_sequence: 1,
    });
    let from_cmdline = guest_launch(environment(&[]), CMDLINE).expect("cmdline").expect("guest");
    assert_eq!(from_cmdline.guest_id, 1);
    assert_eq!(from_cmdline.mode, GuestMode::Recover);
    assert_eq!(from_cmdline.first_sequence, 7);
}

// r[verify molten.testing.chaoscontrol_smr_profile]
#[test]
fn launch_denies_ambiguous_partial_and_relative_selection() {
    assert!(launch_error(&full_environment(), CMDLINE).contains("both select"));
    assert!(launch_error(&full_environment()[..4], "").contains("first_sequence is missing"));
    assert!(launch_error(&[], "molten.guest.id=1").contains("mode is missing"));
    let mut relative = full_environment();
    relative[0] = (GUEST_INPUT_ENV, "cohort.json");
    assert!(launch_error(&relative, "").contains("absolute"));
    relative[0] = (GUEST_INPUT_ENV, "/etc/../run/cohort.json");
    assert!(launch_error(&relative, "").contains("absolute"));
    let mut invalid = full_environment();
    invalid[2] = (GUEST_MODE_ENV, "restart");
    assert!(launch_error(&invalid, "").contains("fresh or recover"));
    invalid = full_environment();
    invalid[4] = (GUEST_FIRST_SEQUENCE_ENV, "0");
    assert!(launch_error(&invalid, "").contains("starts at 1"));
    invalid = full_environment();
    invalid[1] = (GUEST_ID_ENV, "node-b");
    assert!(launch_error(&invalid, "").contains("guest id"));
    assert!(launch_error(&[], "molten.guest.signal_dir=/run").contains("unknown"));
    assert!(launch_error(&[], "molten.guest.id=1 molten.guest.id=2").contains("duplicate"));
    assert!(launch_error(&[], "molten.guest.id").contains("without a value"));
}
