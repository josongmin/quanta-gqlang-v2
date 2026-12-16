# Examples Index

This index lists the current read-only v3 frontend example sources. Inclusion
proves syntax/format and documented open-analysis behavior, not runtime support.

Query roots:

1. `examples/select/basic.qglang`
2. `examples/find/taint.qglang`
3. `examples/check/hybrid_rule.qglang`
4. `examples/explain/why_no_result.qglang`

Interactive roots:

1. `examples/show/capabilities.qglang`
2. `examples/describe/rule_detail.qglang`
3. `examples/sample/retrieval.qglang`
4. `examples/export/sarif.qglang`
5. `examples/compare/semantic_delta.qglang`

Declaration roots:

1. `examples/view/catalog_users.qglang`
2. `examples/rule/shell_exec.qglang`
3. `examples/model/embeddings_code.qglang`
4. `examples/pack/security_default.qglang`
5. `examples/profile/strict_review.qglang`
6. `examples/gate/release_gate.qglang`

Meta roots:

1. `examples/use_pack/secure_pack.qglang`
2. `examples/require_certified/strict_only.qglang`

Composition family (the clause-level `LET`/`WITH` family; distinct from a
standalone declaration root):

1. `examples/composition/let_with_find.qglang`

Notes:

1. all examples are read-only
2. no runtime truth is implied by example inclusion
3. experimental catalog/detail surfaces remain typed frontend examples only
4. conformance checks bounded formatting and open analysis for all 18 shipped
   files. Open analysis retains one blocked item and reports `incomplete`.
   The CLI checks `fmt --file` and `query --file` on the composition example,
   including stdout, empty stderr and exit codes 0 and 1 respectively.
5. conformance also checks all 18 shipped files under test-owned closed authority:
   10 produce frontend plans, seven declarations or activations retain typed
   non-plan outcomes, and `export/sarif` rejects its unbound `strict` profile at
   the authored span. These are frontend results, not runtime results
