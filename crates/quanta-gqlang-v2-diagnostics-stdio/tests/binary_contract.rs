#![expect(
    clippy::expect_used,
    clippy::indexing_slicing,
    reason = "binary contract tests require successful process plumbing"
)]

use std::process::{Command, Output, Stdio};
use std::time::Duration;

#[path = "../../../tools/test_support/process.rs"]
mod process;

fn run(input: &[u8]) -> Output {
    let child = Command::new(env!("CARGO_BIN_EXE_quanta-gqlang-v2-diagnostics-stdio"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn diagnostics stdio");
    process::wait_bounded(child, Some(input.to_vec()), Duration::from_secs(10))
        .expect("bounded diagnostics stdio")
}

fn frames(stdout: &[u8]) -> Vec<serde_json::Value> {
    stdout
        .strip_suffix(b"\n")
        .expect("NDJSON must end with LF")
        .split(|byte| *byte == b'\n')
        .map(|line| serde_json::from_slice(line).expect("one JSON response per physical line"))
        .collect()
}

#[test]
fn protocol_failures_use_stdout_and_make_the_process_fail() {
    let output = run(br#"{not json}
{"id":4,"method":"v3_diagnostics","source_id":1,"source":"show capabilities"}
"#);
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stderr.is_empty());
    let responses = frames(&output.stdout);
    assert_eq!(responses.len(), 2);
    assert_eq!(responses[0]["id"], serde_json::Value::Null);
    assert_eq!(responses[0]["ok"], false);
    assert_eq!(responses[0]["error"]["code"], "invalid_request");
    assert_eq!(responses[1]["id"], 4);
    assert_eq!(responses[1]["ok"], true);
    assert_eq!(responses[1]["analysis_status"], "incomplete");
}

#[test]
fn method_rejection_and_semantic_diagnostics_keep_transport_successful() {
    let output = run(
        br#"{"id":"unsupported","method":"shutdown","source_id":1,"source":""}
{"id":3,"method":"v3_diagnostics","source_id":1,"source":"totally not a qglang root"}
"#,
    );
    assert_eq!(output.status.code(), Some(0));
    assert!(output.stderr.is_empty());
    let responses = frames(&output.stdout);
    assert_eq!(responses.len(), 2);
    assert_eq!(
        responses[0],
        serde_json::json!({
            "id": "unsupported", "ok": false,
            "error": {"code": "method_not_allowed", "message": "method `shutdown` is not allowed"},
        })
    );
    let response = &responses[1];
    assert_eq!(response["id"], 3);
    assert_eq!(response["ok"], true);
    assert_eq!(response["analysis_status"], "error");
    let diagnostics = response["diagnostics"]
        .as_array()
        .expect("diagnostics array");
    assert_eq!(diagnostics.len(), 1, "unexpected diagnostics: {response}");
    let diagnostic = &diagnostics[0];
    assert_eq!(diagnostic["stage"], "integrity");
    assert_eq!(diagnostic["code"], "surface.parse.unexpected_token");
    assert_eq!(diagnostic["severity"], "error");
    assert_eq!(
        diagnostic["message"],
        "expected a top-level item ('let', 'rule', 'from', or a v3 family keyword)"
    );
    assert_eq!(diagnostic["source_id"], 1);
    assert_eq!(diagnostic["span_start"], 0);
    assert_eq!(diagnostic["span_end"], 7);
}

#[cfg(unix)]
#[test]
fn broken_stdout_is_reported_as_an_io_error_on_stderr() {
    let mut child = Command::new(env!("CARGO_BIN_EXE_quanta-gqlang-v2-diagnostics-stdio"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn diagnostics stdio");
    drop(child.stdout.take().expect("child stdout"));
    let output = process::wait_bounded(
        child,
        Some(
            br#"{"id":3,"method":"v3_diagnostics","source_id":1,"source":"show capabilities"}
"#
            .to_vec(),
        ),
        Duration::from_secs(10),
    )
    .expect("bounded diagnostics stdio");
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
    let response: serde_json::Value =
        serde_json::from_slice(output.stderr.strip_suffix(b"\n").expect("newline"))
            .expect("stderr response json");
    assert_eq!(response["id"], serde_json::Value::Null);
    assert_eq!(response["ok"], false);
    assert_eq!(response["error"]["code"], "io_error");
}
