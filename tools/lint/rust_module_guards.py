"""Read root Rust module attributes from syntax, excluding comments and strings."""

from __future__ import annotations

import re
from pathlib import Path

from tools.lint.semantic_honesty import node_text, parser


TEST_SUPPORT = "crates/quanta-gqlang-v2-sema/src/test_support.rs"
TEST_SUPPORT_OWNER = "crates/quanta-gqlang-v2-sema/src/lib.rs"
TEST_SUPPORT_ATTRIBUTES = {'#[cfg(any(test,feature="test"))]', '#[doc(hidden)]'}
FEATURE_TEST_MODULES = {
    "crates/quanta-gqlang-v2-sema/src/test_support/families.rs": "families",
}
ATTRIBUTE_TOKEN = re.compile(r'"(?:\\.|[^"\\])*"|\s+')

TEST_MODULES = {
    "crates/quanta-gqlang-v2-logic/src/recursion/partition_tests.rs":
        ("crates/quanta-gqlang-v2-logic/src/recursion.rs", "recursion/partition_tests.rs", "partition_tests"),
    "crates/quanta-gqlang-v2-modules/src/graph/indexed_walk/tests.rs":
        ("crates/quanta-gqlang-v2-modules/src/graph/indexed_walk.rs", "indexed_walk/tests.rs", "tests"),
    "crates/quanta-gqlang-v2-modules/src/graph/indexed_scc/tests.rs":
        ("crates/quanta-gqlang-v2-modules/src/graph/indexed_scc.rs", "indexed_scc/tests.rs", "tests"),
    "crates/quanta-gqlang-v2-binder/src/resolve/request_tests.rs":
        ("crates/quanta-gqlang-v2-binder/src/resolve/request_owner.rs", "request_tests.rs", "request_tests"),
    "crates/quanta-gqlang-v2-surface/src/parser/request_owner_tests.rs":
        ("crates/quanta-gqlang-v2-surface/src/parser.rs", "parser/request_owner_tests.rs", "request_owner_tests"),
    "crates/quanta-gqlang-v2-algebra/src/normalize/tests.rs":
        ("crates/quanta-gqlang-v2-algebra/src/normalize.rs", "normalize/tests.rs", "tests"),
    "crates/quanta-gqlang-v2-modules/src/graph/cycle_tests.rs":
        ("crates/quanta-gqlang-v2-modules/src/graph.rs", "graph/cycle_tests.rs", "cycle_tests"),
    "crates/quanta-gqlang-v2-pipeline/src/compile/tests.rs":
        ("crates/quanta-gqlang-v2-pipeline/src/compile.rs", "compile/tests.rs", "tests"),
    "crates/quanta-gqlang-v2-pipeline/src/compile/request_owner/source_body/session_tests.rs":
        ("crates/quanta-gqlang-v2-pipeline/src/compile/request_owner/source_body.rs", "source_body/session_tests.rs", "session_tests"),
    "crates/quanta-gqlang-v2-execution-contract/src/digest_oracle.rs":
        ("crates/quanta-gqlang-v2-execution-contract/src/lib.rs", "digest_oracle.rs", "digest_oracle"),
    "crates/quanta-gqlang-v2-execution-contract/src/tests.rs":
        ("crates/quanta-gqlang-v2-execution-contract/src/lib.rs", "tests.rs", "tests"),
    "crates/quanta-gqlang-v2-planning/src/plan/tests.rs":
        ("crates/quanta-gqlang-v2-planning/src/plan.rs", "plan/tests.rs", "tests"),
    "crates/quanta-gqlang-v2-sema/src/document/tests.rs":
        ("crates/quanta-gqlang-v2-sema/src/document.rs", "document/tests.rs", "tests"),
    "crates/quanta-gqlang-v2-sema/src/item/tests.rs":
        ("crates/quanta-gqlang-v2-sema/src/item.rs", "item/tests.rs", "tests"),
    "crates/quanta-gqlang-v2-sema/src/relation/tests.rs":
        ("crates/quanta-gqlang-v2-sema/src/relation.rs", "relation/tests.rs", "tests"),
    "crates/quanta-gqlang-v2-sema/src/test_support/tests.rs":
        ("crates/quanta-gqlang-v2-sema/src/test_support.rs", "test_support/tests.rs", "tests"),
    "crates/quanta-gqlang-v2-sema/src/test_support/w4d_tests.rs":
        ("crates/quanta-gqlang-v2-sema/src/test_support.rs", "test_support/w4d_tests.rs", "w4d_tests"),
}


def external_module_attributes(source: bytes, rust_parser) -> dict[str, set[str]]:
    root = rust_parser.parse(source).root_node
    if root.has_error:
        return {}
    modules: dict[str, set[str]] = {}
    seen: set[str] = set()
    pending: set[str] = set()
    for node in root.named_children:
        if node.type == "attribute_item":
            pending.add(ATTRIBUTE_TOKEN.sub(
                lambda match: "" if match.group().isspace() else match.group(),
                node_text(source, node),
            ))
            continue
        if node.type in {"line_comment", "block_comment"}:
            continue
        if node.type == "mod_item":
            identifier = node.child_by_field_name("name")
            if identifier is not None:
                name = node_text(source, identifier)
                if name in seen:
                    modules.pop(name, None)
                elif any(child.type == ";" for child in node.children):
                    modules[name] = pending
                seen.add(name)
        pending = set()
    return modules


def has_exact_module_guard(
    modules: dict[str, set[str]], name: str, required: set[str], path: str | None = None,
) -> bool:
    attributes = modules.get(name)
    if attributes is None or not required <= attributes:
        return False
    path_attributes = {attr for attr in attributes if attr.startswith("#[path")}
    # A cfg_attr can install an alternate path. Only accept direct declarations
    # whose file identity is fixed in every admitted test configuration.
    return (
        path_attributes == ({f'#[path="{path}"]'} if path is not None else set())
        and not any(attr.startswith("#[cfg_attr") for attr in attributes)
    )


def validate_feature_test_support(root: Path) -> None:
    support = root / TEST_SUPPORT
    if not support.is_file():
        raise ValueError("test support source is missing")
    rust_parser = parser()
    owner = external_module_attributes((root / TEST_SUPPORT_OWNER).read_bytes(), rust_parser)
    if not has_exact_module_guard(owner, "test_support", TEST_SUPPORT_ATTRIBUTES):
        raise ValueError('test support is not guarded by cfg(any(test, feature = "test"))')
    modules = external_module_attributes(support.read_bytes(), rust_parser)
    for name, module in FEATURE_TEST_MODULES.items():
        if not (root / name).is_file() or not has_exact_module_guard(modules, module, set()):
            raise ValueError("feature-test module is missing from test support: " + name)


def guarded_test_module_paths(root: Path) -> set[str]:
    """Admit only exact external modules whose owner has real cfg(test) syntax."""
    paths: set[str] = set()
    rust_parser = parser()
    owners: dict[str, dict[str, set[str]]] = {}
    for name, (owner_name, relative, module_name) in TEST_MODULES.items():
        if not (root / name).is_file():
            continue
        if owner_name not in owners:
            owner = root / owner_name
            owners[owner_name] = (
                external_module_attributes(owner.read_bytes(), rust_parser) if owner.is_file() else {}
            )
        if not has_exact_module_guard(owners[owner_name], module_name, {'#[cfg(test)]'}, relative):
            raise ValueError("test module is not cfg(test) guarded: " + name)
        paths.add(name)
    return paths
