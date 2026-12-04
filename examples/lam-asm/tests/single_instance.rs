//! The example as one app per user (`rustryx::primitives::single_instance`): a second start of
//! the binary hands its command line to the running instance and ends before anything opens.
//! The running instance here is this test, holding the off-screen run's name
//! (`LAM_ASM_HEADLESS=1`), so no window opens at all and an example the person has open is
//! left alone.

#![cfg(not(target_family = "wasm"))]

use std::process::{Command, Stdio};
use std::time::Duration;

use rustryx::primitives::single_instance::{self, Claim, Launch};
use rustryx_lam_asm_example::desktop;
use web_time::Instant;

#[test]
fn a_second_start_hands_its_command_line_over_and_ends() {
    let mut instance =
        match single_instance::claim_with(&desktop::instance_id(true), Launch::default()) {
            Claim::Primary(instance) => instance,
            Claim::Secondary => panic!("an off-screen run of the example is open: end it first"),
        };
    assert!(instance.is_single(), "{:?}", instance.unavailable());

    let mut second = Command::new(env!("CARGO_BIN_EXE_lam-asm-example"))
        .args(["--route", "/mt-stats"])
        .env("LAM_ASM_HEADLESS", "1")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("the example starts");
    let deadline = Instant::now() + Duration::from_secs(20);
    let status = loop {
        if let Some(status) = second.try_wait().unwrap() {
            break status;
        }
        if Instant::now() > deadline {
            // It opened the app (off-screen) instead of handing over.
            let _ = second.kill();
            panic!("the second start kept running");
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    assert!(status.success(), "{status:?}");

    let launch = loop {
        if let Some(launch) = instance.try_next_launch() {
            break launch;
        }
        assert!(Instant::now() < deadline, "the start never arrived");
        std::thread::sleep(Duration::from_millis(5));
    };
    assert_eq!(launch.value_of("--route"), Some("/mt-stats"));
    assert_eq!(launch.cwd, std::env::current_dir().ok());
}

#[test]
fn an_off_screen_run_has_a_name_of_its_own() {
    assert_eq!(desktop::instance_id(false), desktop::APP_ID);
    assert_ne!(desktop::instance_id(true), desktop::instance_id(false));
}
