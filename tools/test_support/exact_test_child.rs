//! Run stack-sensitive work in a bounded copy of the current test harness.

#![expect(
    clippy::expect_used,
    reason = "test harness failures must identify the child and the work it was assigned"
)]

#[path = "process.rs"]
mod process;

use std::ffi::{OsStr, OsString};
use std::process::{Command, Output, Stdio};
use std::time::Duration;

const CHILD_CASE: &str = "QGLANG_EXACT_TEST_CHILD_CASE";

pub(crate) fn selected_case() -> Option<OsString> {
    std::env::var_os(CHILD_CASE)
}

pub(crate) fn spawn_case(test: &str, case: &str) -> Output {
    let child = Command::new(std::env::current_exe().expect("test executable"))
        .args(["--exact", test, "--nocapture"])
        .env(CHILD_CASE, case)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("start exact test child");
    process::wait_bounded(child, None, Duration::from_secs(10))
        .expect("exact test child finishes within watchdog")
}

fn marker(test: &str, case: &str) -> String {
    format!("qglang-child-completed:{test}:{case}")
}

pub(crate) fn completed(output: &Output, test: &str, case: &str) -> bool {
    let expected = marker(test, case);
    output.status.success()
        && String::from_utf8_lossy(&output.stdout)
            .lines()
            .filter(|line| *line == expected)
            .count()
            == 1
}

pub(crate) fn run_cases(test: &str, cases: &[&str], work: impl FnOnce(&str)) {
    if let Some(selected) = selected_case() {
        let case = cases
            .iter()
            .copied()
            .find(|&case| OsStr::new(case) == selected.as_os_str())
            .expect("test child was assigned a registered case");
        work(case);
        println!("{}", marker(test, case));
        return;
    }
    for case in cases {
        let output = spawn_case(test, case);
        assert!(
            completed(&output, test, case),
            "{test} ({case}) status: {}; stdout: {}; stderr: {}",
            output.status,
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
    }
}
