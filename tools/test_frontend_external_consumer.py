#!/usr/bin/env python3
"""External-consumer gate for the pinned qglang-v3 frontend facade (lane W4-H).

The gate proves the facade is a *sufficient and minimal* seam for a sibling
repository. It never modifies tracked checkout files; the public-API probe
reuses the checkout's gitignored Cargo target:

1. materialize ``tools/frontend_external_consumer/`` at one locked, owned path
   under this checkout's ignored ``target/`` directory, rewrite its single
   ``path = ...`` dependency to an absolute path into this repository, copy
   the fixture-owned ``Cargo.lock`` for offline locked resolution, and reuse
   only that checkout's fixture build cache;

2. ask Cargo to parse the complete dependency tables, require exactly one
   unconditional facade path edge for the fixture and exactly two facade
   owner edges (pipeline + execution-contract),
   and assert the facade source shape (zero glob re-exports, zero public
   modules, curated allowlist == the pinned literal);

3. build the positive consumer with Cargo JSON diagnostics, select the binary
   artifact Cargo just reported, and execute that artifact separately. Its
   ``#![deny(unused_imports)]`` plus typed method signatures and exhaustive
   enum matches make rustc type-check its curated API uses; require exit 0
   plus the exact marker ``external-consumer positive: ok``;

4. check every registered privacy bin in one Cargo run. Require its exact
   source, terminal result, and a single diagnostic whose code, message,
   and primary span identify the forbidden expression. Struct update can
   also report private fields inherited at ``..base``;

5. diff ``cargo public-api -p quanta-gqlang-v2-frontend-contract --simplified``
   against the pinned allowlist literal (extra/missing names). This invocation
   runs in the repository checkout and reuses only that checkout's Cargo target;
   the fixture keeps its separate target;

6. compare ``Cargo.lock`` sha256, gate-owned source bytes, and
   ``git status --porcelain`` before/after. This detects gate-owned writes and
   status-shape changes, not content edits to an already-dirty foreign path;
   clean committed-HEAD qualification attests an exact source snapshot.

Exit codes: 0 = every expectation matched; 1 = the gate found a contract or
case violation; 2 = the gate could not judge (infrastructure failure: the
repository tree does not compile, a case failed for a non-fixture reason, or a
required tool is missing). Exit 2 is never a pass.

``--preflight`` checks the fixture and repository workspace locked dependency
sources with Cargo's offline resolver before expensive CI rails. The latter is
also needed by ``cargo public-api``. It does not build or materialize the
fixture and reports an unavailable source as exit 2.

Standard library only: the repository Python is 3.9, which has no ``tomllib``.
Cargo's ``read-manifest`` parses the full TOML dependency grammar without
writing a lockfile or requiring a second TOML implementation here.

The cargo toolchain is pinned to the repository's ``rust-toolchain.toml``
channel via ``RUSTUP_TOOLCHAIN`` because the fixture lives outside the
checkout, where that file would otherwise not apply and the expected
diagnostic codes would drift with the machine default toolchain.
"""

from __future__ import annotations

import argparse
import fcntl
import hashlib
import json
import os
import re
import subprocess
import sys
from dataclasses import dataclass, field
from pathlib import Path
from typing import Dict, IO, Iterator, List, NamedTuple, Optional, Sequence, Tuple

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from tools.process_guard import ProcessTimeoutError, run_bounded  # noqa: E402
from tools.ci.doctor import DoctorError, read_lock  # noqa: E402
from tools.ci.evidence import (  # noqa: E402
    EvidencePathError, consume_json_evidence, read_json_evidence, write_json_evidence,
)
from tools.ci.environment import sanitized_environment, valid_run_id  # noqa: E402

REPOSITORY_ROOT = Path(__file__).resolve().parents[1]
FIXTURE_DIR = REPOSITORY_ROOT / "tools" / "frontend_external_consumer"
NEGATIVES_DIR = FIXTURE_DIR / "negatives"
FACADE_DIR = REPOSITORY_ROOT / "crates" / "quanta-gqlang-v2-frontend-contract"
FACADE_MANIFEST = FACADE_DIR / "Cargo.toml"
FACADE_SOURCE = FACADE_DIR / "src" / "lib.rs"
LOCKFILE = REPOSITORY_ROOT / "Cargo.lock"
FIXTURE_LOCKFILE = FIXTURE_DIR / "Cargo.lock"
CACHE_ROOT = REPOSITORY_ROOT / "target" / "external-consumer-gate"
PREFLIGHT_STAMP = REPOSITORY_ROOT / "target" / "ci" / "external-preflight.json"
CI_EVIDENCE_ROOT = REPOSITORY_ROOT / "target"
VECTOR_PATH = (
    REPOSITORY_ROOT
    / "crates"
    / "quanta-gqlang-v2-pipeline"
    / "tests"
    / "fixtures"
    / "execution-v3-vectors.tsv"
)
FACADE_PACKAGE = "quanta-gqlang-v2-frontend-contract"
FIXTURE_PACKAGE = "quanta-gqlang-v2-frontend-external-consumer"
PIPELINE_PACKAGE = "quanta-gqlang-v2-pipeline"
FACADE_DEP_LINE = 'path = "../../crates/quanta-gqlang-v2-frontend-contract"'
FACADE_OWNER_CRATES = ("quanta_gqlang_v2_execution_contract", "quanta_gqlang_v2_pipeline")
EXECUTION_CONTRACT_PACKAGE = "quanta-gqlang-v2-execution-contract"

POSITIVE_MARKER = "external-consumer positive: ok"

EXIT_OK = 0
EXIT_GATE_FAILED = 1
EXIT_INFRASTRUCTURE = 2

# The pinned curated surface (W4-C / F-01): closed/open entries plus the
# parse-only source-root classifier, the
# assembled-document DTOs, the planning DTOs, the authority/budget/diagnostic
# vocabulary, and the inert closure types. Public-API over-claiming is a
# violation in both directions (extra and missing).
PINNED_ALLOWLIST: Tuple[str, ...] = (
    "execution_operator_descriptor_v3",
    "ExecutionOperatorDescriptorV3",
    "ExecutionOperatorDescriptorErrorV3",
    "ExecutionOperatorKindV3",
    "analyze_source_document_v2",
    "census_source_lexical_materialization_v3",
    "classify_single_source_root_v3",
    "classify_single_source_root_with_lexical_owner_v1",
    "classify_single_source_root_with_request_owner_v3",
    "compile_scalar_parsed_source_with_request_owner_v3",
    "compile_scalar_source_with_request_owner_v3",
    "compile_source_parsed_with_request_owner_v3",
    "compile_source_document_v3",
    "compile_source_document_with_lexical_owner_v1",
    "check_source_document_with_request_owner_v3",
    "parse_source_document_with_request_owner_v3",
    "CheckedRequestSourceV3",
    "FrontendRequestCheckErrorV3",
    "ParsedRequestSourceV3",
    "AdmittedScalarExecutionDocumentV3",
    "AdmittedSourceExecutionDocumentV3",
    "SharedAdmittedScalarExecutionDocumentV3",
    "AdmittedOneLetExecutionDocumentV3",
    "SharedAdmittedOneLetExecutionDocumentV3",
    "AdmittedOneLetCompositionReadV3",
    "AdmittedOneLetBindingReadV3",
    "AdmittedBindingIdentityReadV3",
    "AdmittedProjectScanReadV3",
    "AdmittedCanonicalFilesScalarReadV3",
    "ExecutionBindingReadV3",
    "ExecutionBindingSliceReadV3",
    "ExecutionCallTargetReadV3",
    "ExecutionCorrelationReadV3",
    "ExecutionCorrelationSliceReadV3",
    "ExecutionExistentialTermReadV3",
    "ExecutionExistentialTermSliceReadV3",
    "ExecutionExpressionReadV3",
    "ExecutionExpressionShapeReadV3",
    "ExecutionExpressionSliceReadV3",
    "ExecutionFieldReadV3",
    "ExecutionFieldSliceReadV3",
    "ExecutionLiteralReadV3",
    "ExecutionOperatorReadV3",
    "ExecutionOrderKeyReadV3",
    "ExecutionOrderKeySliceReadV3",
    "ExecutionRecordExpressionSliceReadV3",
    "ExecutionRecordFieldReadV3",
    "ExecutionRecordFieldSliceReadV3",
    "ExecutionRelationReadV3",
    "ExecutionRelationalOperatorReadV3",
    "ExecutionRelationalOperatorSliceReadV3",
    "ExecutionSchemaReadV3",
    "ExecutionSourceReadV3",
    "ExecutionStringSliceReadV3",
    "ExecutionUnionVariantReadV3",
    "ExecutionUnionVariantSliceReadV3",
    "ExecutionValueTypeReadV3",
    "ExecutionValueTypeShapeReadV3",
    "ExecutionValueTypeSliceReadV3",
    "ScalarExecutionRequestErrorV3",
    "ScalarSourceCompileRequestErrorV3",
    "CANONICAL_WORKSPACE_FILES_FIELD_NAME_V2",
    "CANONICAL_WORKSPACE_FILES_PROVENANCE_NAMESPACE_V2",
    "CANONICAL_WORKSPACE_FILES_QUALIFIED_NAME_V2",
    "format_source_document_v2",
    "LexicalMaterializationCensusV1",
    "admit_show_syntax_v2",
    "AdmittedShowDocumentV2",
    "ShowSyntaxAdmissionErrorV2",
    "AdmittedLexicalCompiledSourceDocumentV1",
    "FrontendLexicalHostCeilingV1",
    "FrontendLexicalMaterializationRootV1",
    "FrontendRequestMaterializationRootV3",
    "FrontendRequestStoragePermitV3",
    "FrontendRequestStorageSinkV3",
    "FrontendRetainedStoragePermitV3",
    "FrontendStorageRefusalV3",
    "AnalysisDocumentV2",
    "AnalysisItemV2",
    "AnalysisStatusV2",
    "CompiledSourceDocumentV3",
    "CompiledItemV2",
    "CompiledRuleProgramV2",
    "ExecutionAuthorityV3",
    "ExecutionBindingV3",
    "ExecutionCallTargetV3",
    "ExecutionCardinalityV3",
    "ExecutionCatalogIdentityV3",
    "ExecutionCheckV3",
    "ExecutionCompareMetricV3",
    "ExecutionCommandPhaseV3",
    "ExecutionConfirmModeV3",
    "ExecutionCompositionBindingV3",
    "ExecutionCompositionBodyV3",
    "ExecutionCompositionProducerV3",
    "ExecutionCompositionV3",
    "ExecutionCorrelationV3",
    "ExecutionDeterminismV3",
    "ExecutionDetectionModeV3",
    "ExecutionDigestV3",
    "ExecutionDocumentV3",
    "ExecutionEffectV3",
    "ExecutionEmitModeV3",
    "ExecutionEvidenceV3",
    "ExecutionEvidenceModeV3",
    "ExecutionExplainTargetV3",
    "ExecutionExportFormatV3",
    "ExecutionExistentialTermV3",
    "ExecutionExistsPolarityV3",
    "ExecutionExpressionShapeV3",
    "ExecutionExpressionV3",
    "ExecutionFamilyV3",
    "ExecutionFiniteFloatV3",
    "ExecutionFieldV3",
    "ExecutionGraphCapabilityV3",
    "ExecutionGraphDedupIdentityV3",
    "ExecutionGraphDirectionV3",
    "ExecutionGraphKindV3",
    "ExecutionGraphQueryV3",
    "ExecutionGraphReferenceKindV3",
    "ExecutionGraphReferenceRoleV3",
    "ExecutionGraphReferenceV3",
    "ExecutionGraphRelationShapeV3",
    "ExecutionGraphTargetV3",
    "ExecutionGraphWitnessTieBreakV3",
    "ExecutionItemV3",
    "ExecutionJoinModeV3",
    "ExecutionLiteralV3",
    "ExecutionLogicalQuantifierV3",
    "ExecutionNullOrderV3",
    "ExecutionNestedGraphV3",
    "ExecutionOperatorV3",
    "ExecutionOrderKeyV3",
    "ExecutionPlanV3",
    "ExecutionPolicyFamilyV3",
    "ExecutionPresentationKindV3",
    "ExecutionRecordFieldV3",
    "ExecutionRenameCommandV3",
    "ExecutionRelationAuthorityV3",
    "ExecutionRelationV3",
    "ExecutionRelationalOperatorV3",
    "ExecutionScalarTypeV3",
    "ExecutionSampleModeV3",
    "ExecutionSchemaV3",
    "ExecutionShowCategoryV3",
    "ExecutionSortDirectionV3",
    "ExecutionSourceKindV3",
    "ExecutionSourceV3",
    "ExecutionSymbolTargetV3",
    "ExecutionTruthModeV3",
    "ExecutionUnionVariantV3",
    "ExecutionValueTypeV3",
    "PlannedItemV2",
    "RuleProgramMemberV2",
    "UnresolvedAnalysisFactV2",
    "ANALYSIS_DIAGNOSTIC_LIMIT_CODE",
    "OPEN_AUTHORITY_INCOMPLETE_CODE",
    "NoPlanReasonV2",
    "SemanticPlanV2",
    "ClosedFrontendAuthorityBuilderV2",
    "ClosedFrontendAuthorityV2",
    "FrontendAuthorityErrorV2",
    "FrontendAuthorityLocationV2",
    "FrontendAuthoritySourceV2",
    "FrontendBudgetV2",
    "FrontendCallableParameterInputV2",
    "FrontendCatalogAssetInputV2",
    "FrontendCatalogPayloadV2",
    "FrontendDiagnosticV2",
    "FrontendFailureV2",
    "FrontendGraphReferenceInputV2",
    "FrontendLanguageVersionV2",
    "FrontendLockfileInputV2",
    "FrontendPackInputV2",
    "FrontendRelationAuthorityV2",
    "FrontendRelationCardinalityV2",
    "FrontendRelationFieldInputV2",
    "FrontendRelationInputV2",
    "FrontendScalarTypeV2",
    "FrontendSeverityV2",
    "FrontendSourceRootClassificationErrorV3",
    "FrontendSourceRootFamilyV3",
    "FrontendSymbolTargetInputV3",
    "FrontendStageV2",
    "FrontendTransactionErrorV2",
    "GraphReferenceKindV2",
    "OpenAnalysisAuthorityV2",
    "SemanticItemIdV2",
    "AlgebraFamilyV2",
    "CheckedLocatedSpanV2",
    "LocatedSpanV2",
    "SourceIdV2",
    "SourceQualifiedNodeIdV2",
    "SpanV1",
)

class NegativeCase(NamedTuple):
    code: str
    message: str
    anchor: str
    label: str = ""
    update_struct: str = ""


NEGATIVE_CASES = {
    "d01_read_diagnostic_stage": NegativeCase(
        "E0616", "field `stage` of struct `FrontendDiagnosticV2` is private", "diagnostic.stage",
    ),
    "d02_write_diagnostic_severity": NegativeCase(
        "E0616",
        "field `severity` of struct `FrontendDiagnosticV2` is private",
        "diagnostic.severity",
    ),
    "d03_literal_budget_field": NegativeCase(
        "E0451", "field `max_source_bytes` of struct `FrontendBudgetV2` is private",
        "max_source_bytes:", update_struct="FrontendBudgetV2",
    ),
    "d04_read_analysis_items": NegativeCase(
        "E0616", "field `items` of struct `AnalysisDocumentV2` is private", "document.items",
    ),
    "d05_read_plan_authority_lane": NegativeCase(
        "E0616", "field `authority_lane` of struct `SemanticPlanV2` is private", "plan.authority_lane",
    ),
    "d06_read_checked_span_location": NegativeCase(
        "E0616",
        "field `location` of struct `CheckedLocatedSpanV2` is private",
        "span.location",
    ),
    "d07_read_unresolved_code": NegativeCase(
        "E0616", "field `code` of struct `UnresolvedAnalysisFactV2` is private", "fact.code",
    ),
    "d08_read_closed_authority_modules": NegativeCase(
        "E0616",
        "field `modules` of struct `ClosedFrontendAuthorityV2` is private",
        "authority.modules",
    ),
    "d09_literal_plan_field": NegativeCase(
        "E0451", "field `authority_lane` of struct `SemanticPlanV2` is private",
        "authority_lane:", update_struct="SemanticPlanV2",
    ),
    "d10_private_plan_from_parts": NegativeCase(
        "E0624", "associated function `from_parts` is private", "SemanticPlanV2::from_parts;",
    ),
    "d11_private_rule_member_new": NegativeCase(
        "E0624", "associated function `new` is private", "RuleProgramMemberV2::new;",
    ),
    "d12_read_budget_max_source_bytes": NegativeCase(
        "E0616",
        "field `max_source_bytes` of struct `FrontendBudgetV2` is private",
        "budget.max_source_bytes",
    ),
    "d13_read_execution_composition_bindings": NegativeCase(
        "E0616",
        "field `bindings` of struct `ExecutionCompositionV3` is private",
        "composition.bindings",
    ),
    "d14_import_retired_compiled_item_v1": NegativeCase(
        "E0432", "unresolved import `quanta_gqlang_v2_frontend_contract::CompiledItemV1`",
        "use quanta_gqlang_v2_frontend_contract::CompiledItemV1;",
    ),
    "d15_private_execution_document_new": NegativeCase(
        "E0624", "associated function `new` is private", "ExecutionDocumentV3::new(",
    ),
    "d16_import_generic_request_owner": NegativeCase(
        "E0432", "unresolved import `quanta_gqlang_v2_frontend_contract::FrontendRequestOwnedValueV3`",
        "use quanta_gqlang_v2_frontend_contract::FrontendRequestOwnedValueV3;",
    ),
    "d17_read_parsed_request_owner": NegativeCase(
        "E0616", "field `owner` of struct `ParsedRequestSourceV3` is private", "parsed.owner",
    ),
    "d18_map_checked_request_owner": NegativeCase(
        "E0599", "no method named `try_map_v3` found for struct `CheckedRequestSourceV3`",
        "checked.try_map_v3(",
    ),
    "d19_read_scalar_execution_owner": NegativeCase(
        "E0616", "field `owner` of struct `AdmittedScalarExecutionDocumentV3` is private",
        "document.owner",
    ),
    "d20_read_shared_scalar_payload": NegativeCase(
        "E0616", "field `0` of struct `SharedAdmittedScalarExecutionDocumentV3` is private",
        "document.0",
    ),
    "d21_clone_scalar_execution_owner": NegativeCase(
        "E0599", "no method named `clone` found for struct `AdmittedScalarExecutionDocumentV3`",
        "document.clone()",
    ),
    "d22_read_canonical_files_name": NegativeCase(
        "E0616", "field `source_name` of struct `AdmittedCanonicalFilesScalarReadV3` is private",
        "read.source_name",
    ),
    "d23_detach_canonical_files_read": NegativeCase(
        "E0515", "cannot return value referencing function parameter `value`",
        "value.canonical_files_scalar_read_v3()",
    ),
    "d24_import_execution_projection": NegativeCase(
        "E0432", "unresolved import `quanta_gqlang_v2_frontend_contract::ExecutionProjectionV3`",
        "use quanta_gqlang_v2_frontend_contract::ExecutionProjectionV3;",
    ),
    "d25_read_shared_onelet_payload": NegativeCase(
        "E0616", "field `0` of struct `SharedAdmittedOneLetExecutionDocumentV3` is private",
        "document.0",
    ),
    "d26_detach_onelet_composition_read": NegativeCase(
        "E0515", "cannot return value referencing function parameter `value`",
        "value.composition_read_v3()",
    ),
    "d27_detach_raw_relation_callback": NegativeCase(
        "E0599", "no method named `with_sealed_relation_v3` found for reference `&SharedAdmittedScalarExecutionDocumentV3`",
        ".with_sealed_relation_v3(",
    ),
    "d28_clone_safe_relation_read_as_dto": NegativeCase(
        "E0308", "mismatched types", ".clone()",
        label="expected `ExecutionRelationV3`, found `ExecutionRelationReadV3<'_>`",
    ),
    "d29_detach_safe_relation_read": NegativeCase(
        "E0515", "cannot return value referencing function parameter `value`",
        "value.relation_read_v3()",
    ),
    "d30_clone_nested_operator_read_as_dto": NegativeCase(
        "E0308", "mismatched types", ".clone()",
        label="expected `ExecutionRelationalOperatorV3`, found `ExecutionRelationalOperatorReadV3<'_>`",
    ),
}

PUB_USE_RE = re.compile(r"pub use\s+([A-Za-z0-9_]+)::(?:\{([^}]*)\}|([A-Za-z0-9_]+))\s*;", re.DOTALL)
GLOB_RE = re.compile(r"^[ \t]*pub use .*::\*", re.MULTILINE)
MODULE_RE = re.compile(r"^[ \t]*pub mod", re.MULTILINE)


class InfrastructureError(RuntimeError):
    """The gate cannot judge: the failure is not the fixture's own surface."""


def sha256_of(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def write_bytes_if_changed(path: Path, content: bytes) -> None:
    """Keep a warm Cargo fixture stable when its checked source is unchanged."""
    if not path.is_file() or path.read_bytes() != content:
        path.write_bytes(content)


def run(command: Sequence[str], cwd: Path, env: Dict[str, str]) -> subprocess.CompletedProcess:
    try:
        return run_bounded(
            command,
            cwd=cwd,
            env=env,
            capture_output=True,
            text=True,
            timeout_s=300 if command[0] == "cargo" else 30,
        )
    except ProcessTimeoutError as error:
        raise InfrastructureError(str(error)) from error
    except OSError as error:
        raise InfrastructureError("%s is not runnable: %s" % (command[0], error))


def git_status_bytes() -> bytes:
    try:
        result = run_bounded(
            ["git", "status", "--porcelain"],
            cwd=REPOSITORY_ROOT,
            capture_output=True,
            timeout_s=60,
        )
    except ProcessTimeoutError as error:
        raise InfrastructureError(str(error)) from error
    if result.returncode != 0:
        raise InfrastructureError("git status --porcelain failed in the checkout")
    return result.stdout


# Paths this gate is allowed to exist in: a change to any of them is the gate's
# own doing (or cargo's, through the lock file or the target directory) and is a
# contract violation. Anything else that moves during a run is a concurrent
# writer in a shared checkout: reported, never attributed to the gate.
GATE_WRITABLE_PREFIXES = (
    "Cargo.lock",
    "target/",
    "tools/frontend_external_consumer/",
    "tools/test_frontend_external_consumer.py",
)


def gate_writable_fingerprint() -> Dict[str, str]:
    """Content hash of every path this gate owns or must not change."""
    paths = [LOCKFILE, REPOSITORY_ROOT / "tools" / "test_frontend_external_consumer.py"]
    paths.extend(sorted(path for path in FIXTURE_DIR.rglob("*") if path.is_file()))
    return {
        str(path.relative_to(REPOSITORY_ROOT)): sha256_of(path)
        for path in paths
        if path.is_file()
    }


def status_delta(before: bytes, after: bytes) -> List[str]:
    before_lines = set(before.decode("utf-8", "replace").splitlines())
    after_lines = set(after.decode("utf-8", "replace").splitlines())
    return sorted(before_lines.symmetric_difference(after_lines))


def delta_path(status_line: str) -> str:
    rest = status_line[3:].strip() if len(status_line) > 3 else status_line.strip()
    if " -> " in rest:
        rest = rest.split(" -> ")[-1]
    return rest.strip().strip('"')


def manifest_dependencies(manifest: Path) -> List[Dict[str, object]]:
    """Return every Cargo-parsed dependency, including table and target forms."""
    result = run(
        ["cargo", "read-manifest", "--manifest-path", str(manifest)],
        manifest.parent,
        cargo_env(REPOSITORY_ROOT / "target", repo_toolchain_channel()),
    )
    if result.returncode != 0:
        raise InfrastructureError("Cargo could not parse %s:\n%s" % (manifest, result.stderr.strip()))
    package = json.loads(result.stdout)
    dependencies = package.get("dependencies")
    if not isinstance(dependencies, list):
        raise InfrastructureError("Cargo returned no dependency list for %s" % manifest)
    return dependencies


def exact_path_dependency(dependencies: List[Dict[str, object]], name: str, path: Path) -> bool:
    """One default-feature path edge, with no alias, target, or optional form."""
    if len(dependencies) != 1:
        return False
    dependency = dependencies[0]
    raw_path = dependency.get("path")
    return (
        dependency.get("name") == name
        and dependency.get("kind") is None
        and dependency.get("target") is None
        and dependency.get("rename") is None
        and dependency.get("source") is None
        and dependency.get("optional") is False
        and dependency.get("uses_default_features") is True
        and dependency.get("features") == []
        and isinstance(raw_path, str)
        and Path(raw_path).resolve() == path.resolve()
    )


def cargo_events(result: subprocess.CompletedProcess, stage: str) -> Iterator[dict]:
    for line in result.stdout.splitlines():
        try:
            event = json.loads(line)
        except json.JSONDecodeError as error:
            raise InfrastructureError("Cargo %s emitted invalid JSON: %s" % (stage, error)) from error
        if not isinstance(event, dict):
            raise InfrastructureError("Cargo %s emitted a non-object JSON event" % stage)
        yield event


def fixture_bin(event: dict, fixture: Path, name: str, source: Path) -> bool:
    target = event.get("target")
    manifest = event.get("manifest_path")
    return (
        isinstance(target, dict) and target.get("name") == name and target.get("kind") == ["bin"]
        and isinstance(target.get("src_path"), str)
        and Path(target["src_path"]).resolve() == source
        and isinstance(manifest, str) and Path(manifest).resolve() == (fixture / "Cargo.toml").resolve()
    )


def positive_compile_errors(build: subprocess.CompletedProcess, fixture: Path) -> List[str]:
    """Find compiler errors attributed to the exact fixture binary, not rendered stderr."""
    source = (fixture / "src/main.rs").resolve()
    failures = []
    if build.returncode != 101:
        return failures
    for event in cargo_events(build, "positive build"):
        if event.get("reason") != "compiler-message":
            continue
        diagnostic = event.get("message")
        if not isinstance(diagnostic, dict) or diagnostic.get("level") != "error":
            continue
        if not fixture_bin(event, fixture, FIXTURE_PACKAGE, source):
            return []
        # Link and other tool failures lack a primary span in the fixture.
        try:
            error = fixture_source_error(diagnostic, fixture, source)
        except InfrastructureError:
            return []
        if error is not None:
            failures.append(error.message)
    return failures


def positive_outcome(
    build: subprocess.CompletedProcess,
    execution: Optional[subprocess.CompletedProcess],
    fixture: Path,
) -> Tuple[str, str]:
    """Classify a fixture build separately from its runtime behavior."""
    if build.returncode != 0:
        errors = positive_compile_errors(build, fixture)
        if errors:
            return "violation", "positive program failed to compile: %s" % "; ".join(errors)
        return "infrastructure", "Cargo did not build the positive fixture:\n%s" % build.stderr.strip()
    if execution is None:
        return "infrastructure", "the positive program was built but not executed"
    if execution.returncode != 0:
        return "violation", "positive consumer program failed during execution"
    if execution.stdout.strip() != POSITIVE_MARKER:
        return "violation", "positive program printed %r, expected %r" % (
            execution.stdout.strip(),
            POSITIVE_MARKER,
        )
    return "pass", ""


def positive_executable(build: subprocess.CompletedProcess, fixture: Path, target_dir: Path) -> Path:
    """Select the one fixture binary from this successful Cargo build's artifacts."""
    candidates: List[Path] = []
    expected_source = (fixture / "src" / "main.rs").resolve()
    owned_target = target_dir.resolve()
    for message in cargo_events(build, "positive build"):
        if message.get("reason") != "compiler-artifact":
            continue
        target = message.get("target")
        if not isinstance(target, dict) or target.get("name") != FIXTURE_PACKAGE or target.get("kind") != ["bin"]:
            continue
        source = target.get("src_path")
        executable = message.get("executable")
        if not isinstance(source, str) or Path(source).resolve() != expected_source:
            raise InfrastructureError("Cargo reported a fixture binary with the wrong source path")
        if not isinstance(executable, str):
            raise InfrastructureError("Cargo reported a fixture binary without an executable path")
        candidate = Path(executable)
        if not candidate.is_absolute():
            raise InfrastructureError("Cargo reported a relative fixture binary path")
        try:
            resolved_candidate = candidate.resolve(strict=True)
            resolved_candidate.relative_to(owned_target)
        except ValueError as error:
            raise InfrastructureError("Cargo fixture binary is outside the owned build cache") from error
        except (OSError, RuntimeError) as error:
            raise InfrastructureError("Cargo fixture binary is missing or redirected") from error
        relative = None
        relative_root = None
        for root in (target_dir, owned_target):
            try:
                relative = candidate.relative_to(root)
                relative_root = root
                break
            except ValueError:
                continue
        redirected = relative is None or ".." in relative.parts
        current = relative_root
        if relative is not None and current is not None:
            for part in relative.parts:
                current = current / part
                if current.is_symlink():
                    redirected = True
                    break
        if redirected or not resolved_candidate.is_file():
            raise InfrastructureError("Cargo fixture binary is missing or redirected")
        candidates.append(resolved_candidate)
    if len(candidates) != 1:
        raise InfrastructureError("Cargo reported %d fixture binary artifacts, expected one" % len(candidates))
    return candidates[0]


def facade_allowlist(text: str) -> List[str]:
    """Names re-exported from the pinned compiler and DTO owners, in source order."""
    names: List[str] = []
    for match in PUB_USE_RE.finditer(text):
        if match.group(1) not in FACADE_OWNER_CRATES:
            continue
        if match.group(2) is not None:
            for part in match.group(2).split(","):
                part = part.strip()
                if part:
                    names.append(part)
        elif match.group(3) is not None:
            names.append(match.group(3))
    return names


def facade_owner_crates(text: str) -> List[str]:
    return sorted({match.group(1) for match in PUB_USE_RE.finditer(text)})


def facade_symbol_owner_mismatches(text: str) -> List[str]:
    mismatches = []
    for match in PUB_USE_RE.finditer(text):
        parts = match.group(2).split(",") if match.group(2) is not None else [match.group(3)]
        for part in parts:
            name = part.strip()
            if not name:
                continue
            expected = (FACADE_OWNER_CRATES[0] if name.startswith("Execution")
                        or name == "execution_operator_descriptor_v3" else FACADE_OWNER_CRATES[1])
            if match.group(1) != expected:
                mismatches.append("%s from %s (expected %s)" % (name, match.group(1), expected))
    return mismatches


def exact_facade_dependencies(dependencies: List[Dict[str, object]]) -> bool:
    expected = (PIPELINE_PACKAGE, EXECUTION_CONTRACT_PACKAGE)
    return len(dependencies) == len(expected) and all(
        exact_path_dependency(
            [dep for dep in dependencies if dep.get("name") == name],
            name, REPOSITORY_ROOT / "crates" / name,
        ) for name in expected
    )


def public_api_roots(output: str) -> Tuple[List[str], List[str]]:
    """Split the simplified API into curated re-export roots and forbidden items."""
    crate_name = FACADE_PACKAGE.replace("-", "_")
    crate_root = "pub mod %s" % crate_name
    prefix = "pub use %s::" % crate_name
    observed: List[str] = []
    unexpected: List[str] = []
    for raw_line in output.splitlines():
        line = raw_line.strip()
        if not line or line == crate_root:
            continue
        if line.startswith(prefix):
            name = line[len(prefix):].strip()
            if name:
                observed.append(name)
            else:
                unexpected.append(line)
        else:
            # A direct public fn/type/module/constant is outside the curated
            # re-export-only facade even when all pinned roots remain present.
            unexpected.append(line)
    return observed, unexpected


def public_api_inventory(observed: List[str], pinned: List[str]) -> Tuple[List[str], List[str], List[str]]:
    """Compare the entire simplified API inventory, including multiplicity."""
    from collections import Counter

    actual, expected = Counter(observed), Counter(pinned)
    duplicates = sorted(name for name, count in actual.items() if count > expected[name])
    extra = sorted(actual.keys() - expected.keys())
    missing = sorted(expected.keys() - actual.keys())
    return extra, missing, duplicates


def repo_toolchain_channel() -> str:
    manifest = REPOSITORY_ROOT / "rust-toolchain.toml"
    if not manifest.is_file():
        raise InfrastructureError("rust-toolchain.toml is missing; cannot pin the fixture toolchain")
    match = re.search(r'^\s*channel\s*=\s*"([^"]+)"', manifest.read_text(), re.MULTILINE)
    if match is None:
        raise InfrastructureError("rust-toolchain.toml has no channel; cannot pin the fixture toolchain")
    return match.group(1)


def cargo_env(target_dir: Path, channel: Optional[str]) -> Dict[str, str]:
    env = sanitized_environment()
    env["CARGO_TARGET_DIR"] = str(target_dir)
    env["CARGO_NET_OFFLINE"] = "true"
    env["CARGO_TERM_COLOR"] = "never"
    if channel:
        env["RUSTUP_TOOLCHAIN"] = channel
    return env


def tool_version(executable: str, cwd: Path, env: Dict[str, str]) -> str:
    result = run([executable, "--version"], cwd=cwd, env=env)
    if result.returncode != 0:
        raise InfrastructureError("%s --version failed: %s" % (executable, result.stderr.strip()))
    version = result.stdout.strip()
    prefix = executable + " "
    return version[len(prefix):] if version.startswith(prefix) else version


def lock_cache(cache_root: Path, repo_root: Path) -> IO[str]:
    if cache_root.is_symlink():
        raise InfrastructureError("external-consumer cache root must not be a symlink")
    cache_root.mkdir(parents=True, exist_ok=True)
    lock_path = cache_root / ".lock"
    if lock_path.is_symlink():
        raise InfrastructureError("external-consumer cache lock must not be a symlink")
    lock = lock_path.open("a+")
    try:
        try:
            fcntl.flock(lock.fileno(), fcntl.LOCK_EX | fcntl.LOCK_NB)
        except BlockingIOError as error:
            raise InfrastructureError("another external-consumer gate owns the fixture cache") from error
        marker = cache_root / ".owner"
        expected = "%s\n%s\n" % (repo_root.resolve(), cache_root.resolve())
        if marker.is_symlink():
            raise InfrastructureError("external-consumer cache owner must not be a symlink")
        if marker.exists():
            if not marker.is_file() or marker.read_text() != expected:
                raise InfrastructureError("external-consumer cache belongs to another checkout")
        else:
            foreign = sorted(path.name for path in cache_root.iterdir() if path.name != ".lock")
            if foreign:
                raise InfrastructureError("unowned external-consumer cache contains %s" % foreign)
            marker.write_text(expected)
        unexpected = sorted(
            path.name for path in cache_root.iterdir()
            if path.name not in {".lock", ".owner", "fixture", "build"}
        )
        if unexpected:
            raise InfrastructureError("external-consumer cache contains unexpected paths %s" % unexpected)
        build = cache_root / "build"
        if build.is_symlink() or (build.exists() and not build.is_dir()):
            raise InfrastructureError("external-consumer build cache is redirected")
        return lock
    except (OSError, InfrastructureError):
        lock.close()
        raise


def materialize_fixture(cache_root: Path) -> Path:
    fixture = cache_root / "fixture"
    if fixture.is_symlink():
        raise InfrastructureError("external-consumer fixture must not be a symlink")
    fixture.mkdir(exist_ok=True)
    unexpected = sorted(
        path.name for path in fixture.iterdir()
        if path.name not in {"Cargo.toml", "Cargo.lock", "src"}
    )
    if unexpected:
        raise InfrastructureError("external-consumer fixture contains unexpected paths %s" % unexpected)
    src = fixture / "src"
    if src.is_symlink():
        raise InfrastructureError("external-consumer fixture src must not be a symlink")
    src.mkdir(exist_ok=True)
    if [path.name for path in src.iterdir() if path.name not in {"main.rs", "bin"}]:
        raise InfrastructureError("external-consumer fixture src contains unexpected paths")
    bin_dir = src / "bin"
    if bin_dir.exists() and (bin_dir.is_symlink() or not bin_dir.is_dir()):
        raise InfrastructureError("external-consumer negative bin directory is redirected")
    for path in (fixture / "Cargo.toml", fixture / "Cargo.lock", src / "main.rs"):
        if path.is_symlink() or (path.exists() and not path.is_file()):
            raise InfrastructureError("external-consumer fixture file is redirected: %s" % path)
    manifest = fixture / "Cargo.toml"
    text = (FIXTURE_DIR / "Cargo.toml").read_text()
    if text.count(FACADE_DEP_LINE) != 1:
        raise InfrastructureError(
            "the fixture manifest must carry exactly one %r dependency line" % FACADE_DEP_LINE
        )
    write_bytes_if_changed(
        manifest,
        text.replace(FACADE_DEP_LINE, 'path = "%s"' % FACADE_DIR).encode(),
    )
    write_bytes_if_changed(fixture / "Cargo.lock", FIXTURE_LOCKFILE.read_bytes())
    write_bytes_if_changed(src / "main.rs", (FIXTURE_DIR / "src" / "main.rs").read_bytes())
    return fixture


def materialize_negative_bins(fixture: Path) -> Path:
    """Create the exact registered probe inventory without invalidating warm files."""
    bin_dir = fixture / "src" / "bin"
    if bin_dir.is_symlink() or (bin_dir.exists() and not bin_dir.is_dir()):
        raise InfrastructureError("external-consumer negative bin directory is redirected")
    bin_dir.mkdir(exist_ok=True)
    expected = {name + ".rs" for name in NEGATIVE_CASES}
    observed = {path.name for path in bin_dir.iterdir()}
    if observed - expected:
        raise InfrastructureError(
            "external-consumer negative bin cache contains unexpected paths: %s"
            % sorted(observed - expected)
        )
    for name in sorted(NEGATIVE_CASES):
        source = NEGATIVES_DIR / (name + ".rs")
        destination = bin_dir / (name + ".rs")
        if destination.is_symlink() or (destination.exists() and not destination.is_file()):
            raise InfrastructureError("external-consumer negative bin is redirected: " + name)
        write_bytes_if_changed(destination, source.read_bytes())
    return bin_dir


class PrimarySpan(NamedTuple):
    start: int
    end: int
    label: Optional[str]


class SourceDiagnostic(NamedTuple):
    code: Optional[str]
    message: str
    spans: List[PrimarySpan]


@dataclass
class NegativeObservation:
    compiled: bool = False
    errors: List[SourceDiagnostic] = field(default_factory=list)


RUSTC_ABORT_SUMMARY = re.compile(r"aborting due to \d+ previous errors?(?:; \d+ warnings? emitted)?")


def fixture_source_error(diagnostic: dict, fixture: Path, source: Path) -> Optional[SourceDiagnostic]:
    """Decode one rustc error. Only its own primary spans can witness a probe."""
    message, spans, code = (diagnostic.get(key) for key in ("message", "spans", "code"))
    if not isinstance(message, str) or not isinstance(spans, list):
        raise InfrastructureError("invalid rustc error event for %s" % source.name)
    if code is not None and (not isinstance(code, dict) or not isinstance(code.get("code"), str)):
        raise InfrastructureError("invalid rustc error code for %s" % source.name)
    if not spans and code is None and RUSTC_ABORT_SUMMARY.fullmatch(message):
        return None

    primary = []
    for span in spans:
        if not isinstance(span, dict) or span.get("is_primary") is not True:
            continue
        file_name, start, end, label = (
            span.get(key) for key in ("file_name", "byte_start", "byte_end", "label")
        )
        if not isinstance(file_name, str) or (fixture / file_name).resolve() != source:
            raise InfrastructureError("Cargo diagnostic is not anchored to %s" % source.name)
        if type(start) is not int or type(end) is not int or not 0 <= start <= end:
            raise InfrastructureError("invalid rustc byte span for %s" % source.name)
        if label is not None and not isinstance(label, str):
            raise InfrastructureError("invalid rustc span label for %s" % source.name)
        primary.append(PrimarySpan(start, end, label))
    if not primary:
        raise InfrastructureError("unattributed rustc error for %s: %s" % (source.name, message))
    return SourceDiagnostic(code["code"] if code else None, message, primary)


def negative_observations(
    result: subprocess.CompletedProcess, fixture: Path, names: Sequence[str],
) -> Dict[str, NegativeObservation]:
    """Require one complete Cargo batch and a terminal result for every requested bin."""
    observations = {name: NegativeObservation() for name in names}
    sources = {name: (fixture / "src/bin" / (name + ".rs")).resolve() for name in names}
    finished = None
    for message in cargo_events(result, "negative check"):
        if finished is not None:
            raise InfrastructureError("Cargo negative check emitted an event after build-finished")
        reason = message.get("reason")
        if reason == "build-finished":
            finished = message.get("success")
            if not isinstance(finished, bool):
                raise InfrastructureError("Cargo negative check reported an invalid build-finished status")
            continue
        if reason not in {"compiler-message", "compiler-artifact"}:
            continue
        target = message.get("target")
        if not isinstance(target, dict):
            raise InfrastructureError("Cargo negative event has no target object")
        diagnostic = message.get("message")
        if reason == "compiler-message":
            if not isinstance(diagnostic, dict) or not isinstance(diagnostic.get("level"), str):
                raise InfrastructureError("Cargo negative event has no compiler diagnostic")
            if diagnostic["level"] != "error":
                continue
        name = target.get("name")
        if not isinstance(name, str):
            raise InfrastructureError("Cargo negative event has no target name")
        if name not in observations:
            if reason == "compiler-message":
                raise InfrastructureError(
                    "Cargo negative check failed outside its probes (%s): %s"
                    % (name, diagnostic.get("message"))
                )
            continue
        source = target.get("src_path")
        if not isinstance(source, str) or Path(source).resolve() != sources[name]:
            raise InfrastructureError("Cargo negative target %s has the wrong source path" % name)
        if not fixture_bin(message, fixture, name, sources[name]):
            raise InfrastructureError("Cargo negative target %s is not a fixture bin" % name)
        observation = observations[name]
        if reason == "compiler-artifact":
            if observation.compiled:
                raise InfrastructureError("Cargo negative target %s emitted duplicate artifacts" % name)
            observation.compiled = True
        else:
            error = fixture_source_error(diagnostic, fixture, sources[name])
            if error is not None:
                observation.errors.append(error)

    if finished is None or result.returncode != (0 if finished else 101):
        raise InfrastructureError(
            "inconsistent Cargo negative batch status: exit=%d build-finished=%s"
            % (result.returncode, finished)
        )
    for name, observation in observations.items():
        if observation.compiled == bool(observation.errors):
            raise InfrastructureError(
                "Cargo negative target %s must emit either an artifact or source errors" % name
            )
    if finished != all(observation.compiled for observation in observations.values()):
        raise InfrastructureError("Cargo negative batch status disagrees with its probe results")
    return observations


def negative_anchor(content: bytes, source: Path, anchor: str) -> Tuple[int, int]:
    needle = anchor.encode("utf-8")
    start = content.find(needle)
    if start < 0 or content.find(needle, start + 1) >= 0:
        raise InfrastructureError("diagnostic anchor %r is not unique in %s" % (anchor, source.name))
    return start, start + len(needle)


def negative_matches(
    case: NegativeCase, source: Path, errors: List[SourceDiagnostic],
) -> Tuple[bool, bool, str]:
    """Match code, message and location from the same error, never its rendering."""
    content = source.read_bytes()
    anchor_start, anchor_end = negative_anchor(content, source, case.anchor)
    update_start, update_end = negative_anchor(content, source, "..base") if case.update_struct else (0, 0)
    primary = []
    for error in errors:
        if any(span.end > len(content) for span in error.spans):
            raise InfrastructureError("rustc error span is outside %s" % source.name)
        # Struct update diagnoses each inherited private field at `..base`.
        # They may accompany the explicit-field rejection, never replace it.
        if case.update_struct and error.code == "E0451" and error.message != case.message and (
            re.fullmatch(r"field `[^`]+` of struct `%s` is private" % case.update_struct, error.message)
        ) and all(update_start <= span.start < span.end <= update_end for span in error.spans):
            continue
        primary.append(error)

    if len(primary) > 1:
        raise InfrastructureError("additional compiler errors for %s: %s" % (
            source.name, "; ".join(error.message for error in primary),
        ))
    if not primary:
        return False, False, "the explicit probe expression emitted no diagnostic"
    (error,) = primary
    at_anchor = any(
        span.start < span.end and span.start < anchor_end and anchor_start < span.end
        and (not case.label or span.label == case.label)
        for span in error.spans
    )
    return error.code == case.code, error.message.startswith(case.message) and at_anchor, (
        "%s %s at %s" % (error.code or "uncoded", error.message, error.spans)
    )


def offline_dependency_preflight() -> int:
    """Ask Cargo whether both locked source graphs are available offline."""
    try:
        before_lock = sha256_of(LOCKFILE)
        before_status = git_status_bytes()
        before_fingerprint = gate_writable_fingerprint()
        before_manifests = {path: path.read_bytes() for path in preflight_manifests()}
        env = cargo_env(REPOSITORY_ROOT / "target", repo_toolchain_channel())
        try:
            public_api_nightly = read_lock()["public_api_nightly"]
        except (DoctorError, OSError) as error:
            raise InfrastructureError("invalid public API toolchain lock: %s" % error) from error
        public_api_env = cargo_env(
            REPOSITORY_ROOT / "target" / ("public-api-" + public_api_nightly),
            public_api_nightly,
        )
        # `fetch` resolves complete locked graphs and requires source archives,
        # unlike metadata --no-deps. The fixture is a standalone workspace;
        # cargo public-api later uses the repository workspace and its lock.
        failure = None
        for graph, manifest, graph_env in (
            ("fixture", FIXTURE_DIR / "Cargo.toml", env),
            ("workspace", REPOSITORY_ROOT / "Cargo.toml", env),
            ("public-api workspace", REPOSITORY_ROOT / "Cargo.toml", public_api_env),
        ):
            command = [
                "cargo", "fetch", "--locked", "--offline", "--manifest-path",
                str(manifest),
            ]
            try:
                result = run_bounded(
                    command,
                    cwd=REPOSITORY_ROOT,
                    env=graph_env,
                    capture_output=True,
                    text=True,
                    timeout_s=30,
                )
                if result.returncode:
                    failure = (
                        "Cargo could not resolve or fetch the locked %s dependency graph offline "
                        "(exit %d):\n%s" % (graph, result.returncode, result.stderr.strip())
                    )
                    break
            except (ProcessTimeoutError, OSError) as error:
                failure = "Cargo offline %s dependency preflight could not run: %s" % (graph, error)
                break

        # Cargo is allowed to populate its global cache. It must not change
        # the tracked checkout, including the source fixture's lockfile.
        if sha256_of(LOCKFILE) != before_lock:
            failure = "Cargo.lock changed during the offline dependency preflight"
        elif gate_writable_fingerprint() != before_fingerprint:
            failure = "the external-consumer fixture or gate source changed during the offline dependency preflight"
        elif any(not path.is_file() or path.is_symlink() or path.read_bytes() != content
                 for path, content in before_manifests.items()):
            failure = "a workspace manifest changed during the offline dependency preflight"
        elif git_status_bytes() != before_status:
            failure = "git status --porcelain changed during the offline dependency preflight"
        if failure:
            print("infrastructure failure: %s" % failure, file=sys.stderr, flush=True)
            return EXIT_INFRASTRUCTURE
        run_id = os.environ.get("QGLANG_CI_RUN_ID")
        if run_id:
            write_preflight_stamp(run_id)
        print("external-consumer offline dependency preflight: ready", flush=True)
        return EXIT_OK
    except (InfrastructureError, OSError) as error:
        print("infrastructure failure: %s" % error, file=sys.stderr, flush=True)
        return EXIT_INFRASTRUCTURE


def preflight_payload(run_id: str) -> dict:
    if not valid_run_id(run_id):
        raise InfrastructureError("invalid local CI run identity")
    manifests = preflight_manifests()
    manifest_digest = hashlib.sha256()
    for path in manifests:
        manifest_digest.update(str(path.relative_to(REPOSITORY_ROOT)).encode("utf-8"))
        manifest_digest.update(b"\0")
        manifest_digest.update(path.read_bytes())
        manifest_digest.update(b"\0")
    return {
        "schema": 1,
        "run_id": run_id,
        "repository": str(REPOSITORY_ROOT.resolve()),
        "workspace_lock_sha256": sha256_of(LOCKFILE),
        "fixture_lock_sha256": sha256_of(FIXTURE_LOCKFILE),
        "manifest_count": len(manifests),
        "manifest_sha256": manifest_digest.hexdigest(),
        "toolchain_sha256": sha256_of(REPOSITORY_ROOT / "rust-toolchain.toml"),
        "tool_lock_sha256": sha256_of(REPOSITORY_ROOT / "tools/ci/toolchain.lock.toml"),
        "gate_sha256": sha256_of(Path(__file__)),
    }


def preflight_manifests() -> List[Path]:
    env = cargo_env(REPOSITORY_ROOT / "target", repo_toolchain_channel())
    try:
        result = run_bounded(
            ("cargo", "metadata", "--no-deps", "--format-version", "1", "--locked", "--offline"),
            cwd=REPOSITORY_ROOT, env=env, capture_output=True, text=True, timeout_s=30,
        )
    except (OSError, ProcessTimeoutError) as error:
        raise InfrastructureError("cannot enumerate workspace manifests: %s" % error) from error
    if result.returncode:
        raise InfrastructureError("cannot enumerate workspace manifests: %s" % result.stderr.strip())
    try:
        document = json.loads(result.stdout)
        members = set(document["workspace_members"])
        member_paths = {
            Path(package["manifest_path"])
            for package in document["packages"] if package["id"] in members
        }
    except (ValueError, KeyError, TypeError) as error:
        raise InfrastructureError("invalid cargo metadata manifest inventory") from error
    paths = sorted({REPOSITORY_ROOT / "Cargo.toml", FIXTURE_DIR / "Cargo.toml", *member_paths})
    if not members or len(member_paths) != len(members):
        raise InfrastructureError("cargo metadata omitted a workspace member manifest")
    for path in paths:
        if not path.is_file() or path.is_symlink() or not path.resolve().is_relative_to(REPOSITORY_ROOT):
            raise InfrastructureError("workspace manifest is missing or redirected: %s" % path)
    return paths


def write_preflight_stamp(run_id: str) -> None:
    try:
        write_json_evidence(
            PREFLIGHT_STAMP, preflight_payload(run_id),
            owned_root=CI_EVIDENCE_ROOT, prefix="external-preflight",
        )
    except EvidencePathError as error:
        raise InfrastructureError(str(error)) from error


def consume_preflight_stamp(run_id: str) -> None:
    try:
        observed, raw = read_json_evidence(PREFLIGHT_STAMP, owned_root=CI_EVIDENCE_ROOT)
    except (EvidencePathError, OSError) as error:
        raise InfrastructureError("cannot read external preflight stamp: %s" % error) from error
    if observed != preflight_payload(run_id):
        raise InfrastructureError("external preflight stamp does not match this run and source")
    try:
        consume_json_evidence(PREFLIGHT_STAMP, raw, owned_root=CI_EVIDENCE_ROOT)
    except (EvidencePathError, OSError) as error:
        raise InfrastructureError("cannot consume external preflight stamp: %s" % error) from error


def main(argv: Optional[Sequence[str]] = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--verbose", action="store_true", help="print every case and its verdict")
    parser.add_argument(
        "--preflight", action="store_true",
        help="check locked fixture and workspace dependency sources offline before full CI",
    )
    args = parser.parse_args(argv)
    if args.preflight:
        return offline_dependency_preflight()

    def say(message: str) -> None:
        print(message, flush=True)

    def trace(message: str) -> None:
        if args.verbose:
            say(message)

    violations: List[str] = []
    mismatches: List[str] = []
    infrastructure: List[str] = []
    counts: Dict[str, int] = {
        "positive_selected": 1,
        "positive_executed": 0,
        "positive_marker": 0,
        "negative_selected": len(NEGATIVE_CASES),
        "negative_executed": 0,
        "code_matched": 0,
        "needle_matched": 0,
        "globs": 0,
        "pub_mods": 0,
        "allowlist_observed": 0,
        "allowlist_pinned": len(PINNED_ALLOWLIST),
        "fixture_deps": 0,
        "facade_normal_deps": 0,
        "fixture_exact_dep": 0,
        "facade_exact_dep": 0,
        "public_api_observed": 0,
        "public_api_extra": 0,
        "public_api_missing": 0,
        "public_api_duplicates": 0,
        "public_api_direct": 0,
    }
    cache_lock: Optional[IO[str]] = None
    fixture: Optional[Path] = None
    positive_main: Optional[bytes] = None
    cargo_version = "unknown"
    rustc_version = "unknown"
    before_lock = ""
    before_vector = ""
    before_status = b""
    before_fingerprint: Dict[str, str] = {}

    try:
        # ---- stage 0: repository shape ------------------------------------
        before_lock = sha256_of(LOCKFILE)
        before_vector = sha256_of(VECTOR_PATH)
        before_status = git_status_bytes()
        before_fingerprint = gate_writable_fingerprint()

        fixture_deps = manifest_dependencies(FIXTURE_DIR / "Cargo.toml")
        counts["fixture_deps"] = len(fixture_deps)
        counts["fixture_exact_dep"] = int(
            exact_path_dependency(fixture_deps, FACADE_PACKAGE, FACADE_DIR)
        )
        if not counts["fixture_exact_dep"]:
            violations.append(
                "fixture must have exactly one unconditional facade path dependency, got %s"
                % fixture_deps
            )

        facade_deps = manifest_dependencies(FACADE_MANIFEST)
        counts["facade_normal_deps"] = len(facade_deps)
        counts["facade_exact_dep"] = int(exact_facade_dependencies(facade_deps))
        if not counts["facade_exact_dep"]:
            violations.append(
                "facade must have exactly the unconditional pipeline and execution-contract path dependencies, got %s"
                % facade_deps
            )

        source_text = FACADE_SOURCE.read_text()
        globs = GLOB_RE.findall(source_text)
        modules = MODULE_RE.findall(source_text)
        counts["globs"] = len(globs)
        counts["pub_mods"] = len(modules)
        if globs:
            violations.append("facade source keeps %d crate-wide glob re-export(s)" % len(globs))
        if modules:
            violations.append("facade source declares %d public module(s)" % len(modules))

        observed_allowlist = facade_allowlist(source_text)
        counts["allowlist_observed"] = len(observed_allowlist)
        if sorted(observed_allowlist) != sorted(PINNED_ALLOWLIST):
            extra = sorted(set(observed_allowlist) - set(PINNED_ALLOWLIST))
            missing = sorted(set(PINNED_ALLOWLIST) - set(observed_allowlist))
            violations.append(
                "facade source allowlist drifted from the pinned surface: extra=%s missing=%s"
                % (extra, missing)
            )
        for mismatch in facade_symbol_owner_mismatches(source_text):
            violations.append("facade symbol has wrong owner: %s" % mismatch)
        owner_crates = facade_owner_crates(source_text)
        if owner_crates != list(FACADE_OWNER_CRATES):
            violations.append("facade source re-exports owner crates %s" % owner_crates)

        if violations:
            for violation in violations:
                say("contract violation: %s" % violation)
        say(
            "stage 0: fixture_deps=%d facade_normal_deps=%d globs=%d pub_mods=%d allowlist=%d violations=%d"
            % (
                counts["fixture_deps"],
                counts["facade_normal_deps"],
                counts["globs"],
                counts["pub_mods"],
                counts["allowlist_observed"],
                len(violations),
            )
        )

        # ---- stage 1/2: isolated fixture at a stable, owned path ----------
        run_id = os.environ.get("QGLANG_CI_RUN_ID")
        if run_id:
            consume_preflight_stamp(run_id)
        elif offline_dependency_preflight() != EXIT_OK:
            raise InfrastructureError("locked fixture dependencies are not available offline")
        channel = repo_toolchain_channel()
        cache_lock = lock_cache(CACHE_ROOT, REPOSITORY_ROOT)
        fixture = materialize_fixture(CACHE_ROOT)
        env = cargo_env(CACHE_ROOT / "build", channel)
        env["QGLANG_V3_VECTOR_PATH"] = str(VECTOR_PATH)
        # cargo-public-api needs nightly rustdoc. A moving `nightly` alias can
        # change the public surface independently of this source checkout.
        try:
            toolchain_lock = read_lock()
            public_api_nightly = toolchain_lock["public_api_nightly"]
        except (DoctorError, OSError) as error:
            raise InfrastructureError("invalid public API toolchain lock: %s" % error) from error
        public_api_env = cargo_env(
            REPOSITORY_ROOT / "target" / ("public-api-" + public_api_nightly),
            public_api_nightly,
        )
        if not run_id:
            # Integrated CI already verifies both versions in the doctor group.
            for program, lock_key in (("cargo-public-api", "public_api"), ("rustc", "public_api_rustc")):
                actual = program + " " + tool_version(program, REPOSITORY_ROOT, public_api_env)
                if actual != toolchain_lock[lock_key]:
                    raise InfrastructureError(
                        "public API tool version mismatch: expected %r, observed %r"
                        % (toolchain_lock[lock_key], actual)
                    )
        cargo_version = tool_version("cargo", fixture, env)
        rustc_version = tool_version("rustc", fixture, env)
        trace("locked fixture cache: %s" % CACHE_ROOT)
        trace("toolchain: %s / %s" % (cargo_version, rustc_version))

        positive_main = (fixture / "src" / "main.rs").read_bytes()

        build = run(
            [
                "cargo", "build", "--locked", "--offline", "--message-format=json",
                "--bin", FIXTURE_PACKAGE,
            ],
            cwd=fixture,
            env=env,
        )
        execution = None
        if build.returncode == 0:
            # The JSON artifact path follows Cargo's selected target/config;
            # a fixed build/debug path can run a stale binary instead.
            executable = positive_executable(build, fixture, CACHE_ROOT / "build")
            execution = run([str(executable)], cwd=fixture, env=env)
            counts["positive_executed"] = 1
        outcome, message = positive_outcome(build, execution, fixture)
        if outcome == "infrastructure":
            raise InfrastructureError(message)
        if outcome == "violation":
            violations.append(message)
            say(build.stderr.strip() if execution is None else execution.stderr.strip())
        else:
            counts["positive_marker"] = 1
        say(
            "stage 1: build_exit=%d consumer_program_executed=%d marker=%d"
            % (
                build.returncode,
                counts["positive_executed"],
                counts["positive_marker"],
            )
        )

        unregistered = sorted(
            path.stem for path in NEGATIVES_DIR.glob("*.rs") if path.stem not in NEGATIVE_CASES
        )
        absent = sorted(name for name in NEGATIVE_CASES if not (NEGATIVES_DIR / (name + ".rs")).is_file())
        if unregistered:
            violations.append("negative fixtures missing from the expected-code map: %s" % unregistered)
        if absent:
            violations.append("expected-code map names without a fixture: %s" % absent)

        if not absent and not unregistered:
            bin_dir = materialize_negative_bins(fixture)
            names = sorted(NEGATIVE_CASES)
            bins = [argument for name in names for argument in ("--bin", name)]
            result = run(
                [
                    "cargo", "check", "--locked", "--offline", "--keep-going",
                    "--message-format=json", "--color", "never", *bins,
                ],
                cwd=fixture,
                env=env,
            )
            observations = negative_observations(result, fixture, names)
            counts["negative_executed"] = len(observations)
            for name, observation in observations.items():
                if observation.compiled:
                    violations.append("negative %s compiled: the leak is reachable" % name)
                    continue
                case = NEGATIVE_CASES[name]
                code_ok, needle_ok, detail = negative_matches(
                    case, bin_dir / (name + ".rs"), observation.errors,
                )
                counts["code_matched"] += int(code_ok)
                counts["needle_matched"] += int(needle_ok)
                if not code_ok or not needle_ok:
                    mismatches.append(
                        "%s: expected %s %r at %r with label %r, observed %s"
                        % (name, case.code, case.message, case.anchor, case.label, detail)
                    )
                trace("privacy probe %-27s %s" % (name, detail))

        if counts["negative_executed"] != counts["negative_selected"]:
            violations.append(
                "negative probe coverage drifted: selected=%d executed=%d"
                % (counts["negative_selected"], counts["negative_executed"])
            )
        say(
            "stage 2: negative selected=%d executed=%d code_matched=%d needle_matched=%d mismatches=%d"
            % (
                counts["negative_selected"],
                counts["negative_executed"],
                counts["code_matched"],
                counts["needle_matched"],
                len(mismatches),
            )
        )

        # ---- stage 3: public-API allowlist diff ----------------------------
        result = run(
            ["cargo", "public-api", "-p", FACADE_PACKAGE, "--simplified"],
            cwd=REPOSITORY_ROOT,
            env=public_api_env,
        )
        if result.returncode != 0:
            raise InfrastructureError(
                "cargo public-api failed (exit %d):\n%s" % (result.returncode, result.stderr.strip())
            )
        observed_public, direct_public = public_api_roots(result.stdout)
        counts["public_api_observed"] = len(observed_public)
        counts["public_api_direct"] = len(direct_public)
        public_extra, public_missing, public_duplicates = public_api_inventory(
            observed_public, PINNED_ALLOWLIST
        )
        counts["public_api_extra"] = len(public_extra)
        counts["public_api_missing"] = len(public_missing)
        counts["public_api_duplicates"] = len(public_duplicates)
        if public_extra:
            violations.append("public API over-claims names outside the allowlist: %s" % public_extra)
        if public_duplicates:
            violations.append("public API exposes duplicate roots: %s" % public_duplicates)
        if public_missing:
            violations.append("public API is missing allowlisted names: %s" % public_missing)
        if direct_public:
            violations.append(
                "public API exposes direct items outside the re-export allowlist: %s"
                % direct_public
            )
        say(
            "stage 3: public_api observed=%d pinned=%d extra=%d missing=%d duplicates=%d direct=%d"
            % (
                counts["public_api_observed"],
                counts["allowlist_pinned"],
                len(public_extra),
                len(public_missing),
                len(public_duplicates),
                len(direct_public),
            )
        )
    except InfrastructureError as error:
        infrastructure.append(str(error))
        say("infrastructure failure: %s" % error)
    except OSError as error:
        infrastructure.append("external-consumer filesystem failure: %s" % error)
        say("infrastructure failure: %s" % infrastructure[-1])
    finally:
        if fixture is not None and positive_main is not None:
            try:
                write_bytes_if_changed(fixture / "src" / "main.rs", positive_main)
            except OSError as error:
                infrastructure.append("could not restore the cached positive fixture: %s" % error)
        if cache_lock is not None:
            cache_lock.close()

    # ---- stage 4: the checkout is untouched --------------------------------
    lock_unchanged = "unknown"
    vector_unchanged = "unknown"
    status_unchanged = "unknown"
    gate_files_unchanged = "unknown"
    concurrent_paths: List[str] = []
    try:
        lock_unchanged = "unchanged" if sha256_of(LOCKFILE) == before_lock else "CHANGED"
        vector_unchanged = "unchanged" if sha256_of(VECTOR_PATH) == before_vector else "CHANGED"
        gate_files_unchanged = (
            "unchanged" if gate_writable_fingerprint() == before_fingerprint else "CHANGED"
        )
        after_status = git_status_bytes()
        if after_status == before_status:
            status_unchanged = "unchanged"
        else:
            delta = status_delta(before_status, after_status)
            concurrent_paths = [
                line
                for line in delta
                if not delta_path(line).startswith(GATE_WRITABLE_PREFIXES)
            ]
            status_unchanged = "CHANGED(concurrent)" if concurrent_paths else "CHANGED"
    except (InfrastructureError, OSError) as error:
        infrastructure.append("repository immutability check failed: %s" % error)
    if lock_unchanged == "CHANGED":
        violations.append("Cargo.lock changed during the gate run")
    if vector_unchanged == "CHANGED":
        infrastructure.append("the shared V3 vector input changed during the gate run")
    if gate_files_unchanged == "CHANGED":
        violations.append("the gate modified its own fixture or script during the run")
    if status_unchanged == "CHANGED":
        violations.append("git status --porcelain changed under a path the gate owns")
    elif concurrent_paths:
        infrastructure.append(
            "a concurrent writer changed the shared checkout while the gate ran; "
            "immutability of the run cannot be judged: %s" % concurrent_paths
        )

    # ---- count block -------------------------------------------------------
    say("")
    say("external-consumer gate count block (W4-C contract, lane W4-H)")
    say(
        "positive        selected=%d executed=%d marker=%d"
        % (counts["positive_selected"], counts["positive_executed"], counts["positive_marker"])
    )
    say(
        "negative        selected=%d executed=%d"
        % (counts["negative_selected"], counts["negative_executed"])
    )
    say(
        "compile_fail    selected=%d executed=%d code_matched=%d needle_matched=%d"
        % (
            counts["negative_selected"],
            counts["negative_executed"],
            counts["code_matched"],
            counts["needle_matched"],
        )
    )
    say(
        "facade_source   globs=%d pub_mods=%d allowlist_observed=%d allowlist_pinned=%d"
        % (counts["globs"], counts["pub_mods"], counts["allowlist_observed"], counts["allowlist_pinned"])
    )
    say(
        "facade_manifest fixture_deps=%d fixture_exact=%d facade_deps=%d facade_exact=%d"
        % (
            counts["fixture_deps"],
            counts["fixture_exact_dep"],
            counts["facade_normal_deps"],
            counts["facade_exact_dep"],
        )
    )
    say(
            "public_api      observed=%d pinned=%d extra=%d missing=%d duplicates=%d direct=%d"
        % (
            counts["public_api_observed"],
            counts["allowlist_pinned"],
            counts["public_api_extra"],
            counts["public_api_missing"],
            counts["public_api_duplicates"],
            counts["public_api_direct"],
        )
    )
    say(
        "consumer_api   curated_roots=%d positive_programs=%d compiler=external_fixture"
        % (counts["allowlist_pinned"], counts["positive_executed"])
    )
    say(
        "repo_immutability cargo_lock=%s vector_input=%s gate_files=%s git_status=%s"
        % (lock_unchanged, vector_unchanged, gate_files_unchanged, status_unchanged)
    )
    if concurrent_paths:
        say("concurrent writer delta: %s" % concurrent_paths)
    say("toolchain       cargo=%s rustc=%s channel=%s" % (cargo_version, rustc_version, repo_toolchain_channel()))

    for mismatch in mismatches:
        say("case mismatch: %s" % mismatch)
    for violation in violations:
        say("contract violation: %s" % violation)
    for failure in infrastructure:
        say("infrastructure failure: %s" % failure)

    if infrastructure:
        say(
            "verdict=INFRASTRUCTURE exit=%d contract_violations=%d case_mismatches=%d"
            % (EXIT_INFRASTRUCTURE, len(violations), len(mismatches))
        )
        return EXIT_INFRASTRUCTURE
    if violations or mismatches:
        say(
            "verdict=FAIL exit=%d contract_violations=%d case_mismatches=%d"
            % (EXIT_GATE_FAILED, len(violations), len(mismatches))
        )
        return EXIT_GATE_FAILED
    say("verdict=PASS exit=%d contract_violations=0 case_mismatches=0" % EXIT_OK)
    return EXIT_OK


if __name__ == "__main__":
    sys.exit(main())
