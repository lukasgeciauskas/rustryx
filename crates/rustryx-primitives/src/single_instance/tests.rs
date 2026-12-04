//! Two processes (this test binary started again as the second launch), the protocol and the
//! main-thread delivery. No window opens.

use std::io::{Cursor, Read, Write};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use web_time::Instant;

use futures::channel::mpsc;

use super::*;

/// A name no other test (or run) uses.
fn unique_id(test: &str) -> String {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    format!("Rustryx.Test.{test}.{}.{n}", std::process::id())
}

/// The next start the instance hears, waiting up to ten seconds.
fn next_launch(primary: &mut Primary) -> Launch {
    assert!(primary.launches.is_some(), "a primary that listens");
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        if let Some(launch) = primary.try_next_launch() {
            return launch;
        }
        assert!(Instant::now() < deadline, "no start arrived");
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn primary(claim: Claim) -> Primary {
    match claim {
        Claim::Primary(primary) => primary,
        Claim::Secondary => panic!("expected to be the instance"),
    }
}

/// This test binary, started again to run one test (`name`) as another process.
fn run_child(name: &str, variable: &str, id: &str) -> std::process::Output {
    std::process::Command::new(std::env::current_exe().expect("the test binary"))
        .args([name, "--exact", "--nocapture", "--test-threads=1"])
        .env(variable, id)
        .output()
        .expect("the test binary runs")
}

const SECOND_LAUNCH: &str = "RUSTRYX_SINGLE_INSTANCE_SECOND";
const HOLD_AND_END: &str = "RUSTRYX_SINGLE_INSTANCE_HOLD";

#[test]
fn a_second_claim_hands_its_launch_to_the_first() {
    let id = unique_id("in-process");
    let mut first = primary(claim_with(&id, Launch::default()));
    assert!(first.is_single(), "{:?}", first.unavailable());
    let second = Launch {
        args: vec!["--route".into(), "/mt-stats".into()],
        cwd: Some("/somewhere".into()),
    };
    assert!(matches!(claim_with(&id, second.clone()), Claim::Secondary));
    assert_eq!(next_launch(&mut first), second);
    // And again: the instance keeps serving.
    let third = Launch {
        args: vec!["--gpui-notification-activated".into(), "-Embedding".into()],
        cwd: None,
    };
    assert!(matches!(claim_with(&id, third.clone()), Claim::Secondary));
    assert_eq!(next_launch(&mut first), third);
}

#[test]
fn a_second_process_hands_its_command_line_to_the_first() {
    let id = unique_id("two-processes");
    let mut first = primary(claim(&id));
    assert!(first.is_single(), "{:?}", first.unavailable());
    let child = run_child(
        "single_instance::tests::child_second_launch",
        SECOND_LAUNCH,
        &id,
    );
    assert!(
        child.status.success(),
        "the second launch failed: {}",
        String::from_utf8_lossy(&child.stdout)
    );
    let launch = next_launch(&mut first);
    // The child is this test binary, started with the harness's arguments.
    assert!(launch.has("--exact"), "{launch:?}");
    assert_eq!(
        launch.value_of("--test-threads"),
        Some("1"),
        "the value after an = too"
    );
    assert_eq!(launch.cwd, std::env::current_dir().ok());
}

/// The second launch of [`a_second_process_hands_its_command_line_to_the_first`], in a process
/// of its own; it does nothing in an ordinary run.
#[test]
fn child_second_launch() {
    let Ok(id) = std::env::var(SECOND_LAUNCH) else {
        return;
    };
    assert!(
        matches!(claim(&id), Claim::Secondary),
        "the first instance should have taken the start"
    );
}

#[test]
fn the_lock_ends_with_its_process() {
    let id = unique_id("ends");
    let child = run_child(
        "single_instance::tests::child_holds_and_ends",
        HOLD_AND_END,
        &id,
    );
    assert!(
        child.status.success(),
        "{}",
        String::from_utf8_lossy(&child.stdout)
    );
    // The child held the lock and ended without letting go of it itself (on Unix its socket
    // file is still there): this process takes it.
    let first = primary(claim(&id));
    assert!(first.is_single(), "{:?}", first.unavailable());
}

/// The holder of [`the_lock_ends_with_its_process`].
#[test]
fn child_holds_and_ends() {
    let Ok(id) = std::env::var(HOLD_AND_END) else {
        return;
    };
    let held = primary(claim(&id));
    assert!(held.is_single(), "{:?}", held.unavailable());
    // Ends with the lock held, as a crashed or killed app would.
    std::process::exit(0);
}

#[gpui::test]
fn listen_calls_back_on_the_main_thread_in_order(cx: &mut gpui::TestAppContext) {
    let (sender, receiver) = mpsc::unbounded();
    let instance = Primary {
        launches: Some(receiver),
        unavailable: None,
    };
    let early = Launch {
        args: vec!["early".into()],
        cwd: None,
    };
    // A start that arrived while the app was starting.
    sender.unbounded_send(early.clone()).unwrap();
    let heard = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    cx.update(|cx| {
        let heard = heard.clone();
        instance.listen(cx, move |launch, _| heard.borrow_mut().push(launch));
    });
    cx.run_until_parked();
    assert_eq!(*heard.borrow(), vec![early.clone()]);
    let later = Launch {
        args: vec!["later".into()],
        cwd: None,
    };
    sender.unbounded_send(later.clone()).unwrap();
    cx.run_until_parked();
    assert_eq!(*heard.borrow(), vec![early, later]);
}

#[test]
fn a_primary_without_the_lock_says_why() {
    let alone = Primary {
        launches: None,
        unavailable: Some("the running instance did not answer".into()),
    };
    assert!(!alone.is_single());
    assert_eq!(
        alone.unavailable(),
        Some("the running instance did not answer")
    );
}

#[test]
fn launch_reads_flags() {
    let launch = Launch {
        args: vec![
            "--tray".into(),
            "--route".into(),
            "/scheduler".into(),
            "--theme=butter".into(),
        ],
        cwd: None,
    };
    assert!(launch.has("--tray"));
    assert!(!launch.has("--route=/scheduler"));
    assert_eq!(launch.value_of("--route"), Some("/scheduler"));
    assert_eq!(launch.value_of("--theme"), Some("butter"));
    assert_eq!(launch.value_of("--mode"), None);
}

/// A stream that reads `input` and keeps what is written.
struct Duplex {
    input: Cursor<Vec<u8>>,
    output: Vec<u8>,
}

impl Read for Duplex {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        self.input.read(buf)
    }
}

impl Write for Duplex {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.output.write(buf)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

#[test]
fn the_protocol_answers_a_start_and_refuses_anything_else() {
    let launch = Launch {
        args: vec!["--route".into(), "/console".into()],
        cwd: Some("C:/Users/someone".into()),
    };
    let mut stream = Duplex {
        input: Cursor::new(encode(&launch).unwrap()),
        output: Vec::new(),
    };
    assert_eq!(receive(&mut stream).unwrap(), launch);
    assert_eq!(stream.output, [ACK]);

    // The sender reads the answer.
    let mut sender = Duplex {
        input: Cursor::new(vec![ACK]),
        output: Vec::new(),
    };
    send(&mut sender, &encode(&launch).unwrap()).unwrap();
    assert_eq!(sender.output, encode(&launch).unwrap());

    // Something else on the line, or a start too long to be one, gets no answer.
    for input in [
        b"GET / HTTP/1.1\r\n\r\n".to_vec(),
        [MAGIC.as_slice(), &(MAX_LAUNCH as u32 + 1).to_le_bytes()].concat(),
    ] {
        let mut stream = Duplex {
            input: Cursor::new(input),
            output: Vec::new(),
        };
        assert!(receive(&mut stream).is_err());
        assert!(stream.output.is_empty());
    }
}

#[test]
fn names_keep_to_safe_characters() {
    assert_eq!(file_name("Rustryx.LamAsmExample"), "Rustryx.LamAsmExample");
    assert_eq!(file_name("a/b\\c d"), "a_b_c_d");
    assert_eq!(file_name(""), "app");
    assert_eq!(file_name(&"x".repeat(200)).len(), 64);
}
