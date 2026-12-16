#![expect(
    clippy::expect_used,
    reason = "integration tests fail with exact shipped-example path context"
)]

//! CLI file ingress, bounded formatter output, and stdout re-entry.

mod support;

use std::path::{Path, PathBuf};

use support::{cli_stderr_v1, cli_stdout_v1, run_cli_argv_v1};

struct FormatFixture(PathBuf);

impl FormatFixture {
    fn new(name: &str, bytes: &[u8]) -> Self {
        let path =
            std::env::temp_dir().join(format!("qglang-fmt-{}-{name}.qglang", std::process::id()));
        std::fs::write(&path, bytes).expect("write format fixture");
        Self(path)
    }

    fn format(&self) -> std::process::Output {
        run_cli_argv_v1(&[
            "fmt",
            "--file",
            self.0.to_str().expect("UTF-8 fixture path"),
        ])
    }
}

impl Drop for FormatFixture {
    fn drop(&mut self) {
        let _removed = std::fs::remove_file(&self.0);
    }
}

#[test]
fn cli_rejects_output_token_and_byte_overflow_before_writing_stdout() {
    let keys = vec!["a"; 1_024].join(", ");
    let token_source = format!("from t{}", format!(" | order by {keys}").repeat(44));
    let byte_source = format!("let x = \"{}\"", "\n".repeat(600_000));
    for (name, source, expected_message, expected_code) in [
        (
            "tokens",
            token_source,
            "canonical output: tokens budget exhausted: limit 131072, observed 131073",
            "surface.resource_exhausted",
        ),
        (
            "bytes",
            byte_source,
            "canonical output exceeds the frontend budget's max_source_bytes",
            "frontend.resource_limit_exceeded",
        ),
    ] {
        let output = FormatFixture::new(name, source.as_bytes()).format();
        assert_eq!(output.status.code(), Some(1));
        assert!(
            output.stdout.is_empty(),
            "failed formatting must not emit a success artifact"
        );
        assert_eq!(cli_stderr_v1(&output), format!(
            "cli.error.class=command\nanalysis.status=error\nanalysis.diagnostic_count=1\ndiagnostic[0].stage=resource\ndiagnostic[0].code={expected_code}\ndiagnostic[0].severity=error\ndiagnostic[0].source_id=0\ndiagnostic[0].span=0..{}\ndiagnostic[0].message={expected_message}\n", source.len()
        ));
    }
}

#[test]
fn cli_exact_source_byte_cap_is_a_refeedable_fixed_point() {
    let cap = 1_048_576;
    let canonical = format!("let x = \"{}\"", "x".repeat(cap - 10));
    assert_eq!(canonical.len(), cap);
    let first = FormatFixture::new("exact-bytes", canonical.as_bytes()).format();
    assert_eq!(first.status.code(), Some(0));
    assert!(first.stderr.is_empty());
    assert_eq!(first.stdout, canonical.as_bytes());
    let second = FormatFixture::new("exact-bytes-refeed", &first.stdout).format();
    assert_eq!(second.status.code(), Some(0));
    assert!(second.stderr.is_empty());
    assert_eq!(second.stdout, first.stdout);
}

#[test]
fn shipped_example_uses_both_cli_file_frontdoors() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .expect("CLI crate lives at <repo>/crates/<crate>")
        .join("examples/composition/let_with_find.qglang");
    let source_path = path.to_str().expect("shipped path is UTF-8");
    let formatted = run_cli_argv_v1(&["fmt", "--file", source_path]);
    assert_eq!(formatted.status.code(), Some(0), "{source_path}");
    assert!(formatted.stderr.is_empty(), "{source_path}");
    assert_eq!(
        cli_stdout_v1(&formatted),
        "let suspects = sample query=\"auth\" | mode=semantic | limit=3 find taint api.entry -> db.write | depth=3 with suspects\n"
    );

    let queried = run_cli_argv_v1(&["query", "--file", source_path]);
    assert_eq!(queried.status.code(), Some(1), "{source_path}");
    assert!(queried.stderr.is_empty(), "{source_path}");
    let stdout = cli_stdout_v1(&queried);
    assert!(
        stdout.starts_with("analysis.status=incomplete\n"),
        "{source_path}: {stdout}"
    );
    assert!(
        stdout.lines().any(|line| line == "analysis.item_count=1"),
        "{stdout}"
    );
}

#[test]
fn inline_formatting_emits_canonical_text_that_can_be_refed() {
    let source = "let  x =  1 +  2*3";
    let first = run_cli_argv_v1(&["v3-fmt", source]);
    assert_eq!(first.status.code(), Some(0));
    assert!(first.stderr.is_empty());
    assert_eq!(cli_stdout_v1(&first), "let x = 1 + 2 * 3\n");

    let second = run_cli_argv_v1(&["fmt", &cli_stdout_v1(&first)]);
    assert_eq!(second.status.code(), Some(0));
    assert!(second.stderr.is_empty());
    assert_eq!(second.stdout, first.stdout);
}
