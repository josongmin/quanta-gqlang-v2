#!/usr/bin/env python3
"""Prove one Semgrep rule is non-vacuous and clean in one JSON scan."""

from __future__ import annotations

import json
import sys
from pathlib import Path
from subprocess import CompletedProcess

sys.path.insert(0, str(Path(__file__).resolve().parents[2]))
from tools.architecture.check_architecture import EXPECTED_WORKSPACE_MEMBERS  # noqa: E402
from tools.process_guard import run_bounded  # noqa: E402
from tools.lint.semantic_honesty import (  # noqa: E402
    node_text, parser, production_nodes, significant_named_children, walk,
)
from tools.lint.rust_module_guards import (  # noqa: E402
    TEST_SUPPORT, guarded_test_module_paths, validate_feature_test_support,
)

ROOT = Path(__file__).resolve().parents[2]
CONFIG = ROOT / ".semgrep/qglang-frontend.yml"
RULE = "qglang-v2-no-string-typed-error-results-in-core"
EXPECTED_PATH = "tools/lint/tests/fixtures/semgrep/%s.rs" % RULE
EXPECTED_LINES = {1, 5, 9}
# These consumers have separate adapter and public-facade contracts. Every
# other workspace member must be scanned, including newly introduced owners.
NON_CORE_CRATES = {
    "quanta-gqlang-v2-cli", "quanta-gqlang-v2-conformance",
    "quanta-gqlang-v2-diagnostics-stdio", "quanta-gqlang-v2-frontend-contract",
}


class SemgrepGateError(RuntimeError):
    pass


def expected_paths() -> set[str]:
    paths = set()
    for owner in sorted(EXPECTED_WORKSPACE_MEMBERS - NON_CORE_CRATES):
        sources = (ROOT / "crates" / owner / "src").rglob("*.rs")
        owner_paths = {path.relative_to(ROOT).as_posix() for path in sources if path.is_file()}
        if not owner_paths:
            raise SemgrepGateError(f"missing Rust source inventory for workspace owner {owner}")
        paths.update(owner_paths)
    validate_feature_test_support(ROOT)
    paths = {
        path for path in paths
        if path != TEST_SUPPORT and not path.startswith(TEST_SUPPORT.removesuffix(".rs") + "/")
    }
    paths.add(EXPECTED_PATH)
    return paths


def validate(document: object, expected_scanned: set[str]) -> dict[str, set[int]]:
    if not isinstance(document, dict):
        raise SemgrepGateError("Semgrep JSON root is not an object")
    errors = document.get("errors")
    results = document.get("results")
    if not isinstance(errors, list) or not isinstance(results, list):
        raise SemgrepGateError("Semgrep JSON lacks result/error arrays")
    paths = document.get("paths")
    scanned = paths.get("scanned") if isinstance(paths, dict) else None
    if not isinstance(scanned, list) or not all(isinstance(path, str) for path in scanned):
        raise SemgrepGateError("Semgrep JSON lacks scanned-path evidence")
    observed_scanned = set(scanned)
    if observed_scanned != expected_scanned:
        raise SemgrepGateError(
            "Semgrep target inventory drifted: missing=%d extra=%d"
            % (len(expected_scanned - observed_scanned), len(observed_scanned - expected_scanned))
        )
    if errors:
        raise SemgrepGateError("Semgrep reported %d engine errors" % len(errors))
    production: dict[str, set[int]] = {}
    fixture_lines = []
    for finding in results:
        if not isinstance(finding, dict):
            raise SemgrepGateError("Semgrep result is not an object")
        check_id, path = finding.get("check_id"), finding.get("path")
        if not isinstance(check_id, str) or check_id.rsplit(".", 1)[-1] != RULE:
            raise SemgrepGateError("unexpected Semgrep rule identity")
        if not isinstance(path, str) or path not in expected_scanned:
            raise SemgrepGateError("unexpected Semgrep finding path: %r" % path)
        start = finding.get("start")
        line = start.get("line") if isinstance(start, dict) else None
        if type(line) is not int or line < 1:
            raise SemgrepGateError("Semgrep finding lacks a line number")
        if path == EXPECTED_PATH:
            fixture_lines.append(line)
        else:
            production.setdefault(path, set()).add(line)
    if sorted(fixture_lines) != sorted(EXPECTED_LINES):
        raise SemgrepGateError("positive-fixture findings changed: %s" % sorted(fixture_lines))
    return production


def type_name(source: bytes, node) -> str | None:
    while node.type in {"tuple_type", "parenthesized_type"}:
        members = significant_named_children(node)
        if len(members) != 1 or any(child.type == "," for child in node.children):
            return None
        node = members[0]
    if node.type == "type_identifier":
        return node_text(source, node)
    if node.type == "scoped_type_identifier":
        name = node.child_by_field_name("name")
        return node_text(source, name) if name is not None else None
    return None


def result_arguments(source: bytes, node):
    if node is None or node.type != "generic_type":
        return ()
    children = significant_named_children(node)
    if len(children) != 2 or type_name(source, children[0]) != "Result":
        return ()
    return significant_named_children(children[1])


def result_error_lines(source: bytes, rust_parser, regex_hits: set[int]) -> tuple[set[int], set[int]]:
    """Classify the outer Result error type, including nested generic returns."""
    root = rust_parser.parse(source).root_node
    if root.has_error:
        raise SemgrepGateError("cannot classify return types in invalid Rust")
    string_errors, inner_string_errors = set(), set()
    for node, _ in production_nodes(root, source):
        if node.type != "function_item":
            continue
        if not any(child.type == "visibility_modifier" for child in node.named_children):
            continue
        arguments = result_arguments(source, node.child_by_field_name("return_type"))
        if len(arguments) != 2:
            continue
        line = node.start_point[0] + 1
        if type_name(source, arguments[1]) == "String":
            string_errors.add(line)
        elif line in regex_hits:
            for inner in walk(arguments[0]):
                nested = result_arguments(source, inner)
                if len(nested) == 2 and type_name(source, nested[1]) == "String":
                    inner_string_errors.add(line)
                    break
    return string_errors, inner_string_errors


def validate_ast(expected_scanned: set[str], production: dict[str, set[int]]) -> None:
    rust_parser = parser()
    tests = guarded_test_module_paths(ROOT)
    unexpected = sorted(tests & production.keys())
    if unexpected:
        raise SemgrepGateError(f"unexpected Semgrep findings in guarded test modules: {unexpected}")
    for path in sorted(expected_scanned - tests):
        hits = production.get(path, set())
        try:
            lines, inner_string_errors = result_error_lines((ROOT / path).read_bytes(), rust_parser, hits)
        except SemgrepGateError as error:
            raise SemgrepGateError(f"{path}: {error}") from error
        expected = EXPECTED_LINES if path == EXPECTED_PATH else set()
        if lines != expected:
            raise SemgrepGateError(
                "Rust AST return-type inventory drifted at %s: expected=%s observed=%s"
                % (path, sorted(expected), sorted(lines))
            )
        # The regex can match an inner Result<_, String> in the success type.
        # Only dismiss that specific false positive on the same signature line.
        unconfirmed = hits - inner_string_errors
        if unconfirmed:
            raise SemgrepGateError(f"{path}: unexpected Semgrep findings at lines {sorted(unconfirmed)}")


def scan(root: Path, *targets: str, timeout_s: float) -> CompletedProcess[str]:
    """Run the pinned native CLI with an explicit root for anchored rule paths."""
    root = root.resolve()
    # The default 1.157 dispatch can exec the Python frontend, loading its
    # full command tree even for a local scan with metrics disabled.
    command = [
        "semgrep",
        "--experimental",
        "--project-root", str(root),
        "--config", str(CONFIG),
        "--json",
        "--quiet",
        "--metrics=off",
        "--disable-version-check",
        *targets,
    ]
    return run_bounded(command, cwd=root, timeout_s=timeout_s, capture_output=True, text=True)


def main() -> int:
    try:
        paths = expected_paths()
        result = scan(ROOT, "crates", EXPECTED_PATH, timeout_s=300)
        if result.returncode:
            raise SemgrepGateError(
                "Semgrep exited %d: %s" % (result.returncode, (result.stderr or "").strip())
            )
        production = validate(json.loads(result.stdout or ""), paths)
        validate_ast(paths, production)
    except (OSError, ValueError, RuntimeError) as error:
        print("semgrep gate: " + str(error), file=sys.stderr)
        return 2
    print("semgrep gate passed: production=0 positive_fixture=%d rule=%s" % (len(EXPECTED_LINES), RULE))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
